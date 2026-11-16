#![cfg(feature = "db-tests")]
//! Staff account lifecycle: create/promote/edit, reset, suspend, role
//! grants — escalation guards, forced first-login password change.
mod common;
use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use dr_api::{AppState, router};
use dr_persistence::{identity, user_admin};
use serde_json::{Value, json};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

fn app(pool: &PgPool) -> axum::Router {
    router(AppState::for_tests(pool.clone()))
}

const PW: &str = "Correct-Horse-9";
const PW2: &str = "New-Staple-42";

async fn req(
    app: &axum::Router,
    method: &str,
    uri: &str,
    token: Option<&str>,
    idem: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut r = Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json");
    if let Some(t) = token {
        r = r.header("authorization", format!("Bearer {t}"));
    }
    if let Some(k) = idem {
        r = r.header("idempotency-key", k);
    }
    let resp = app
        .clone()
        .oneshot(
            r.body(Body::from(body.unwrap_or(json!({})).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let s = resp.status();
    let b = axum::body::to_bytes(resp.into_body(), 1 << 20)
        .await
        .unwrap();
    (s, serde_json::from_slice(&b).unwrap_or(json!({})))
}

async fn post(
    app: &axum::Router,
    uri: &str,
    token: Option<&str>,
    body: Value,
) -> (StatusCode, Value) {
    req(app, "POST", uri, token, None, Some(body)).await
}

async fn patch(
    app: &axum::Router,
    uri: &str,
    token: Option<&str>,
    body: Value,
) -> (StatusCode, Value) {
    req(app, "PATCH", uri, token, None, Some(body)).await
}

async fn del(app: &axum::Router, uri: &str, token: Option<&str>) -> (StatusCode, Value) {
    req(app, "DELETE", uri, token, None, None).await
}

async fn get(app: &axum::Router, uri: &str, token: Option<&str>) -> (StatusCode, Value) {
    req(app, "GET", uri, token, None, None).await
}

async fn new_user(pool: &PgPool, mobile: &str) -> Uuid {
    sqlx::query_scalar("INSERT INTO users (mobile) VALUES ($1) RETURNING id")
        .bind(mobile)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// Ad-hoc role for tests: fixed permission list.
async fn mkrole(pool: &PgPool, key: &str, perms: &[&str]) {
    sqlx::query("INSERT INTO roles (key,description) VALUES ($1,$1)")
        .bind(key)
        .execute(pool)
        .await
        .unwrap();
    for p in perms {
        sqlx::query("INSERT INTO role_permissions (role_key,permission_key) VALUES ($1,$2)")
            .bind(key)
            .bind(p)
            .execute(pool)
            .await
            .unwrap();
    }
}

/// Password-login and return (user_id, access_token).
async fn pw_login(app: &axum::Router, login: &str, password: &str) -> (StatusCode, Value) {
    post(
        app,
        "/api/v1/auth/password-login",
        None,
        json!({"login_id":login,"password":password}),
    )
    .await
}

/// is_admin super-user with an ADMIN binding and a working access token.
async fn admin_actor(
    pool: &PgPool,
    app: &axum::Router,
    mobile: &str,
    login: &str,
) -> (Uuid, String) {
    let id = new_user(pool, mobile).await;
    sqlx::query("UPDATE users SET is_admin=true WHERE id=$1")
        .bind(id)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO role_bindings (user_id,role_key) VALUES ($1,'ADMIN')")
        .bind(id)
        .execute(pool)
        .await
        .unwrap();
    identity::set_credentials(pool, id, login, PW)
        .await
        .unwrap();
    let (s, b) = pw_login(app, login, PW).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    (id, b["access_token"].as_str().unwrap().to_owned())
}

fn create_body(mobile: &str, login: &str, role: &str) -> Value {
    json!({
        "mobile": mobile,
        "display_name": "Staff One",
        "login_id": login,
        "temp_password": PW,
        "grants": [{"role_key": role}],
    })
}

/// Create a staff user through the endpoint (asserts 201) and return its id.
async fn create_staff(
    app: &axum::Router,
    token: &str,
    mobile: &str,
    login: &str,
    role: &str,
) -> Uuid {
    let (s, b) = post(
        app,
        "/api/v1/admin/users",
        Some(token),
        create_body(mobile, login, role),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED, "{b}");
    b["user_id"].as_str().unwrap().parse().unwrap()
}

// 1. ADMIN creates a FIELD_STAFF user; row + audit prove secure handling.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn admin_creates_user_with_credentials_and_audit(pool: PgPool) {
    let app = app(&pool);
    let (actor, tok) = admin_actor(&pool, &app, "+919200000001", "root.a1").await;
    let uid = create_staff(&app, &tok, "+919200000002", "field.a1", "FIELD_STAFF").await;

    let row = sqlx::query(
        "SELECT login_id,password_hash,password_must_change,is_admin FROM users WHERE id=$1",
    )
    .bind(uid)
    .fetch_one(&pool)
    .await
    .unwrap();
    use sqlx::Row;
    assert_eq!(row.get::<String, _>("login_id"), "field.a1");
    assert!(
        row.get::<String, _>("password_hash")
            .starts_with("$argon2id$")
    );
    assert!(row.get::<bool, _>("password_must_change"));
    assert!(!row.get::<bool, _>("is_admin"));

    let granted_by: Uuid =
        sqlx::query_scalar("SELECT granted_by FROM role_bindings WHERE user_id=$1")
            .bind(uid)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(granted_by, actor);

    let audit: Value = sqlx::query_scalar(
        "SELECT payload FROM audit_events WHERE event_type='user.created' AND aggregate_id=$1",
    )
    .bind(uid)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(audit["roles"], json!(["FIELD_STAFF"]));
    assert!(!audit.to_string().contains(PW), "audit leaks password");
}

// 2+3. Forced first-login change: single-use token, policy errors, then a
// normal session afterwards.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn forced_password_change_then_normal_login(pool: PgPool) {
    let app = app(&pool);
    let (_a, tok) = admin_actor(&pool, &app, "+919210000001", "root.a2").await;
    let uid = create_staff(&app, &tok, "+919210000002", "field.a2", "FIELD_STAFF").await;

    // Login returns the change gate, not a session.
    let (s, b) = pw_login(&app, "field.a2", PW).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(b["password_change_required"], json!(true));
    assert!(b["access_token"].as_str().unwrap().is_empty());
    let change_token = b["change_token"].as_str().unwrap().to_owned();

    // Weak and reused passwords are rejected but the token stays usable.
    for (new, code) in [("short", "WEAK_PASSWORD"), (PW, "PASSWORD_REUSED")] {
        let (s, b) = post(
            &app,
            "/api/v1/auth/password-change",
            None,
            json!({"change_token":change_token,"new_password":new}),
        )
        .await;
        assert_eq!(
            (s, &b["code"]),
            (StatusCode::UNPROCESSABLE_ENTITY, &json!(code)),
            "{b}"
        );
    }

    let (s, b) = post(
        &app,
        "/api/v1/auth/password-change",
        None,
        json!({"change_token":change_token,"new_password":PW2}),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert!(!b["access_token"].as_str().unwrap().is_empty());

    // Single use: the same change token is dead now.
    let (s, b) = post(
        &app,
        "/api/v1/auth/password-change",
        None,
        json!({"change_token":change_token,"new_password":"Another-Good-1"}),
    )
    .await;
    assert_eq!(
        (s, &b["code"]),
        (StatusCode::UNAUTHORIZED, &json!("CHANGE_TOKEN_INVALID"))
    );

    // Fresh login now yields a real session.
    let (s, b) = pw_login(&app, "field.a2", PW2).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(b["password_change_required"], json!(false));
    let token = b["access_token"].as_str().unwrap();
    let (s, _) = get(&app, "/api/v1/me", Some(token)).await;
    assert_eq!(s, StatusCode::OK);

    let must: bool = sqlx::query_scalar("SELECT password_must_change FROM users WHERE id=$1")
        .bind(uid)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(!must);
}

// 4. Customers and anonymous callers cannot reach any mutation.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn mutations_require_users_manage(pool: PgPool) {
    let app = app(&pool);
    let ct = common::login_token(&app, &pool, "+917701234567").await;

    let calls: &[(&str, &str, Option<Value>)] = &[
        (
            "POST",
            "/api/v1/admin/users",
            Some(create_body("+919220000001", "x.one", "FIELD_STAFF")),
        ),
        (
            "PATCH",
            "/api/v1/admin/users/00000000-0000-0000-0000-000000000001",
            Some(json!({"display_name":"x"})),
        ),
        (
            "POST",
            "/api/v1/admin/users/00000000-0000-0000-0000-000000000001/password-reset",
            Some(json!({"temp_password":PW})),
        ),
        (
            "POST",
            "/api/v1/admin/users/00000000-0000-0000-0000-000000000001/suspend",
            Some(json!({})),
        ),
        (
            "POST",
            "/api/v1/admin/users/00000000-0000-0000-0000-000000000001/reactivate",
            None,
        ),
        (
            "POST",
            "/api/v1/admin/users/00000000-0000-0000-0000-000000000001/roles",
            Some(json!({"role_key":"FIELD_STAFF"})),
        ),
        (
            "DELETE",
            "/api/v1/admin/role-bindings/00000000-0000-0000-0000-000000000001",
            None,
        ),
    ];
    for (m, uri, body) in calls {
        let (s, _) = req(&app, m, uri, None, None, body.clone()).await;
        assert_eq!(s, StatusCode::UNAUTHORIZED, "{m} {uri} anonymous");
        let (s, _) = req(&app, m, uri, Some(&ct), None, body.clone()).await;
        assert_eq!(s, StatusCode::FORBIDDEN, "{m} {uri} customer");
    }
}

// 5. A manager holding only DISPATCHER's permission set cannot grant wider
// roles; granting DISPATCHER itself is allowed.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn escalation_cannot_grant_beyond_actor_permissions(pool: PgPool) {
    let app = app(&pool);
    mkrole(
        &pool,
        "T_DISPATCH",
        &[
            "users.manage",
            "admin.access",
            "order.view",
            "dispatch.manage",
            "ops.assign",
        ],
    )
    .await;
    let actor = new_user(&pool, "+919230000001").await;
    sqlx::query("INSERT INTO role_bindings (user_id,role_key) VALUES ($1,'T_DISPATCH')")
        .bind(actor)
        .execute(&pool)
        .await
        .unwrap();
    identity::set_credentials(&pool, actor, "mgr.d1", PW)
        .await
        .unwrap();
    let (_s, b) = pw_login(&app, "mgr.d1", PW).await;
    let tok = b["access_token"].as_str().unwrap().to_owned();

    // FINANCE and ADMIN contain permissions the actor lacks.
    for role in ["FINANCE", "ADMIN"] {
        let (s, b) = post(
            &app,
            "/api/v1/admin/users",
            Some(&tok),
            create_body("+919230000002", "esc.target", role),
        )
        .await;
        assert_eq!(
            (s, &b["code"]),
            (StatusCode::FORBIDDEN, &json!("ROLE_ESCALATION")),
            "{role}: {b}"
        );
    }
    let (s, b) = post(
        &app,
        "/api/v1/admin/users",
        Some(&tok),
        create_body("+919230000003", "ok.target", "DISPATCHER"),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED, "{b}");
}

// 6. Grants in a scope the actor does not hold are rejected.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn city_scope_limits_what_actor_can_grant(pool: PgPool) {
    let app = app(&pool);
    mkrole(&pool, "T_UM", &["users.manage"]).await;
    mkrole(
        &pool,
        "T_OPS",
        &[
            "admin.access",
            "order.view",
            "dispatch.manage",
            "ops.assign",
        ],
    )
    .await;
    let city_a: Uuid = sqlx::query_scalar("SELECT id FROM cities LIMIT 1")
        .fetch_one(&pool)
        .await
        .unwrap();
    let city_b: Uuid =
        sqlx::query_scalar("INSERT INTO cities (name,timezone,active) VALUES ('Testburg','Asia/Kolkata',true) RETURNING id")
            .fetch_one(&pool)
            .await
            .unwrap();
    let actor = new_user(&pool, "+919240000001").await;
    // Global users.manage passes the gate; operational perms only in city A.
    sqlx::query("INSERT INTO role_bindings (user_id,role_key) VALUES ($1,'T_UM')")
        .bind(actor)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO role_bindings (user_id,role_key,city_id) VALUES ($1,'T_OPS',$2)")
        .bind(actor)
        .bind(city_a)
        .execute(&pool)
        .await
        .unwrap();
    identity::set_credentials(&pool, actor, "scoped.d1", PW)
        .await
        .unwrap();
    let (_s, b) = pw_login(&app, "scoped.d1", PW).await;
    let tok = b["access_token"].as_str().unwrap().to_owned();

    // Global grant and other-city grant both escalate past the actor's scope.
    for grant in [
        json!({"role_key":"DISPATCHER"}),
        json!({"role_key":"DISPATCHER","city_id":city_b}),
    ] {
        let mut body = create_body("+919240000002", "scope.target", "DISPATCHER");
        body["grants"] = json!([grant]);
        let (s, b) = post(&app, "/api/v1/admin/users", Some(&tok), body).await;
        assert_eq!(
            (s, &b["code"]),
            (StatusCode::FORBIDDEN, &json!("ROLE_ESCALATION")),
            "{b}"
        );
    }
    let mut body = create_body("+919240000003", "scope.ok", "DISPATCHER");
    body["grants"] = json!([{"role_key":"DISPATCHER","city_id":city_a}]);
    let (s, b) = post(&app, "/api/v1/admin/users", Some(&tok), body).await;
    assert_eq!(s, StatusCode::CREATED, "{b}");
}

// 7. Existing customer mobile needs explicit confirm to be promoted; an
// already-staff mobile is rejected outright.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn existing_customer_promoted_only_with_confirm(pool: PgPool) {
    let app = app(&pool);
    let (_a, tok) = admin_actor(&pool, &app, "+919250000001", "root.a7").await;
    let customer = new_user(&pool, "+919250000002").await;
    sqlx::query("UPDATE users SET display_name='Cust Omer' WHERE id=$1")
        .bind(customer)
        .execute(&pool)
        .await
        .unwrap();

    let (s, b) = post(
        &app,
        "/api/v1/admin/users",
        Some(&tok),
        create_body("+919250000002", "promo.one", "SUPPORT"),
    )
    .await;
    assert_eq!(
        (s, &b["code"]),
        (
            StatusCode::CONFLICT,
            &json!("MOBILE_EXISTS_CONFIRM_REQUIRED")
        ),
        "{b}"
    );
    assert_eq!(b["fields"]["existing_display_name"], json!("Cust Omer"));

    let mut body = create_body("+919250000002", "promo.one", "SUPPORT");
    body["confirm_existing"] = json!(true);
    let (s, b) = post(&app, "/api/v1/admin/users", Some(&tok), body).await;
    assert_eq!(s, StatusCode::CREATED, "{b}");
    assert_eq!(b["promoted"], json!(true));
    assert_eq!(b["user_id"], json!(customer.to_string()));

    // Same account: promotion preserved the id, and staff-iness is sticky.
    let mut again = create_body("+919250000002", "promo.two", "SUPPORT");
    again["confirm_existing"] = json!(true);
    let (s, b) = post(&app, "/api/v1/admin/users", Some(&tok), again).await;
    assert_eq!(
        (s, &b["code"]),
        (StatusCode::CONFLICT, &json!("USER_ALREADY_STAFF")),
        "{b}"
    );
}

// 8. Duplicate login ids and malformed inputs are rejected.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn duplicate_login_and_invalid_inputs_rejected(pool: PgPool) {
    let app = app(&pool);
    let (_a, tok) = admin_actor(&pool, &app, "+919260000001", "root.a8").await;
    create_staff(&app, &tok, "+919260000002", "taken.id", "FIELD_STAFF").await;

    let (s, b) = post(
        &app,
        "/api/v1/admin/users",
        Some(&tok),
        create_body("+919260000003", "Taken.Id", "FIELD_STAFF"),
    )
    .await;
    assert_eq!(
        (s, &b["code"]),
        (StatusCode::CONFLICT, &json!("LOGIN_ID_TAKEN")),
        "{b}"
    );

    for (mut body, code) in [
        (
            create_body("912345", "ok.id1", "FIELD_STAFF"),
            "INVALID_MOBILE",
        ),
        (
            create_body("notaphone", "ok.id1", "FIELD_STAFF"),
            "INVALID_MOBILE",
        ),
        (
            create_body("+919260000004", "!!", "FIELD_STAFF"),
            "INVALID_LOGIN_ID",
        ),
        (
            create_body("+919260000004", &"x".repeat(200), "FIELD_STAFF"),
            "INVALID_LOGIN_ID",
        ),
        (
            create_body("+919260000004", "ok.id1", "NO_SUCH_ROLE"),
            "UNKNOWN_ROLE",
        ),
        (
            create_body("+919260000004", "ok.id1", "FIELD_STAFF"),
            "WEAK_PASSWORD",
        ),
    ] {
        if code == "WEAK_PASSWORD" {
            body["temp_password"] = json!("short");
        }
        let (s, b) = post(&app, "/api/v1/admin/users", Some(&tok), body).await;
        assert_eq!(
            (s, &b["code"]),
            (StatusCode::UNPROCESSABLE_ENTITY, &json!(code)),
            "{b}"
        );
    }
    // Empty grants are a validation error, never a silent no-op.
    let mut body = create_body("+919260000005", "ok.id2", "FIELD_STAFF");
    body["grants"] = json!([]);
    let (s, b) = post(&app, "/api/v1/admin/users", Some(&tok), body).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{b}");
}

// 9. Concurrent identical creates converge on exactly one user and one grant.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn concurrent_creates_collapse_to_one_user(pool: PgPool) {
    let app = app(&pool);
    let (_a, tok) = admin_actor(&pool, &app, "+919270000001", "root.a9").await;
    let mut set = tokio::task::JoinSet::new();
    for i in 0..5 {
        let a = app.clone();
        let t = tok.clone();
        set.spawn(async move {
            post(
                &a,
                "/api/v1/admin/users",
                Some(&t),
                create_body("+919270000002", &format!("race.u{i}"), "FIELD_STAFF"),
            )
            .await
            .0
        });
    }
    let mut created = 0;
    while let Some(s) = set.join_next().await {
        if s.unwrap() == StatusCode::CREATED {
            created += 1;
        }
    }
    assert_eq!(created, 1, "exactly one create may win");
    let users: i64 = sqlx::query_scalar("SELECT count(*) FROM users WHERE mobile='+919270000002'")
        .fetch_one(&pool)
        .await
        .unwrap();
    let bindings: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM role_bindings rb JOIN users u ON u.id=rb.user_id WHERE u.mobile='+919270000002'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!((users, bindings), (1, 1));
}

// 10. Idempotency: same key+body replays, same key+different body conflicts.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn create_replays_under_idempotency_key(pool: PgPool) {
    let app = app(&pool);
    let (_a, tok) = admin_actor(&pool, &app, "+919280000001", "root.a10").await;
    let body = create_body("+919280000002", "idem.one", "FIELD_STAFF");

    let (s, b1) = req(
        &app,
        "POST",
        "/api/v1/admin/users",
        Some(&tok),
        Some("K-1"),
        Some(body.clone()),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED, "{b1}");
    let (s, b2) = req(
        &app,
        "POST",
        "/api/v1/admin/users",
        Some(&tok),
        Some("K-1"),
        Some(body),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED, "{b2}");
    assert_eq!(b1["user_id"], b2["user_id"]);

    let (s, b) = req(
        &app,
        "POST",
        "/api/v1/admin/users",
        Some(&tok),
        Some("K-1"),
        Some(create_body("+919280000003", "idem.two", "FIELD_STAFF")),
    )
    .await;
    assert_eq!(s, StatusCode::CONFLICT, "{b}");
}

// 11. Reset forces a change, revokes sessions and clears the lockout;
// self-reset is refused.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn reset_password_revokes_sessions_and_clears_lockout(pool: PgPool) {
    let app = app(&pool);
    let (actor, tok) = admin_actor(&pool, &app, "+919290000001", "root.a11").await;
    let uid = create_staff(&app, &tok, "+919290000002", "reset.me", "FIELD_STAFF").await;

    // User completes the forced change → holds a live refresh session.
    let (_s, b) = pw_login(&app, "reset.me", PW).await;
    let change = b["change_token"].as_str().unwrap().to_owned();
    let (s, b) = post(
        &app,
        "/api/v1/auth/password-change",
        None,
        json!({"change_token":change,"new_password":PW2}),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{b}");
    let refresh = b["refresh_token"].as_str().unwrap().to_owned();

    // Lock the login out.
    for _ in 0..5 {
        let _ = pw_login(&app, "reset.me", "wrong-wrong-wrong").await;
    }
    let (s, _) = pw_login(&app, "reset.me", PW2).await;
    assert_eq!(s, StatusCode::TOO_MANY_REQUESTS);

    // Self-reset is refused before anything else.
    let (s, b) = post(
        &app,
        &format!("/api/v1/admin/users/{actor}/password-reset"),
        Some(&tok),
        json!({"temp_password":"Temp-Pass-123"}),
    )
    .await;
    assert_eq!(
        (s, &b["code"]),
        (StatusCode::CONFLICT, &json!("SELF_ACTION")),
        "{b}"
    );

    let (s, b) = post(
        &app,
        &format!("/api/v1/admin/users/{uid}/password-reset"),
        Some(&tok),
        json!({"temp_password":"Temp-Pass-123"}),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{b}");

    // Old refresh is dead; lockout cleared; change required again.
    let (s, b) = post(
        &app,
        "/api/v1/auth/refresh",
        None,
        json!({"refresh_token":refresh}),
    )
    .await;
    // A revoked session presented again is reported as reuse (401 either way).
    assert_eq!(
        (s, &b["code"]),
        (StatusCode::UNAUTHORIZED, &json!("REFRESH_REUSED")),
        "{b}"
    );
    let (s, b) = pw_login(&app, "reset.me", "Temp-Pass-123").await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(b["password_change_required"], json!(true));
}

// 12. Suspension kills tokens immediately, self-suspend is refused, the last
// manager can never be removed, and reactivation restores access.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn suspend_reactivate_lifecycle(pool: PgPool) {
    let app = app(&pool);
    let (actor, tok) = admin_actor(&pool, &app, "+919300000001", "root.a12").await;
    let uid = create_staff(&app, &tok, "+919300000002", "life.one", "FIELD_STAFF").await;

    // Staff session.
    let (_s, b) = pw_login(&app, "life.one", PW).await;
    let change = b["change_token"].as_str().unwrap().to_owned();
    let (_s, b) = post(
        &app,
        "/api/v1/auth/password-change",
        None,
        json!({"change_token":change,"new_password":PW2}),
    )
    .await;
    let access = b["access_token"].as_str().unwrap().to_owned();
    let refresh = b["refresh_token"].as_str().unwrap().to_owned();
    let (s, _) = get(&app, "/api/v1/me", Some(&access)).await;
    assert_eq!(s, StatusCode::OK);

    // Self-suspend refused.
    let (s, b) = post(
        &app,
        &format!("/api/v1/admin/users/{actor}/suspend"),
        Some(&tok),
        json!({}),
    )
    .await;
    assert_eq!(
        (s, &b["code"]),
        (StatusCode::CONFLICT, &json!("SELF_ACTION")),
        "{b}"
    );

    let (s, b) = post(
        &app,
        &format!("/api/v1/admin/users/{uid}/suspend"),
        Some(&tok),
        json!({"reason":"leaving"}),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{b}");

    // Already-issued tokens are dead now, not at access-token expiry.
    let (s, _) = get(&app, "/api/v1/me", Some(&access)).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    let (s, _) = post(
        &app,
        "/api/v1/auth/refresh",
        None,
        json!({"refresh_token":refresh}),
    )
    .await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    let (s, _) = pw_login(&app, "life.one", PW2).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);

    // Reactivate restores login.
    let (s, b) = post(
        &app,
        &format!("/api/v1/admin/users/{uid}/reactivate"),
        Some(&tok),
        json!({}),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{b}");
    let (s, _) = pw_login(&app, "life.one", PW2).await;
    assert_eq!(s, StatusCode::OK);
    let (s, b) = post(
        &app,
        &format!("/api/v1/admin/users/{}/suspend", Uuid::new_v4()),
        Some(&tok),
        json!({}),
    )
    .await;
    assert_eq!(
        (s, &b["code"]),
        (StatusCode::NOT_FOUND, &json!("NOT_FOUND")),
        "{b}"
    );

    // Last-manager guard: the HTTP gate guarantees the actor always holds
    // users.manage, so the guard is exercised at the persistence boundary —
    // a holder whose account is suspended still dominates (can_grant ignores
    // status) but no longer counts as an ACTIVE manager.
    mkrole(&pool, "T_LAST", &["users.manage"]).await;
    let sole = new_user(&pool, "+919300000003").await;
    sqlx::query("INSERT INTO role_bindings (user_id,role_key) VALUES ($1,'T_LAST')")
        .bind(sole)
        .execute(&pool)
        .await
        .unwrap();
    let suspended_mgr = new_user(&pool, "+919300000004").await;
    sqlx::query("INSERT INTO role_bindings (user_id,role_key) VALUES ($1,'T_LAST')")
        .bind(suspended_mgr)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE users SET status='SUSPENDED' WHERE id=$1")
        .bind(suspended_mgr)
        .execute(&pool)
        .await
        .unwrap();
    // Root admin remains an ACTIVE holder → the guard passes.
    let err = user_admin::set_status(
        &pool,
        suspended_mgr,
        sole,
        user_admin::StatusAction::Suspend,
        None,
    )
    .await;
    assert!(err.is_ok(), "{err:?}");
    sqlx::query("UPDATE users SET status='ACTIVE' WHERE id=$1")
        .bind(sole)
        .execute(&pool)
        .await
        .unwrap();
    // Remove the admin's holding: `sole` is now the only ACTIVE manager.
    sqlx::query("DELETE FROM role_bindings WHERE user_id=$1 AND role_key='ADMIN'")
        .bind(actor)
        .execute(&pool)
        .await
        .unwrap();
    let err = user_admin::set_status(
        &pool,
        suspended_mgr,
        sole,
        user_admin::StatusAction::Suspend,
        None,
    )
    .await;
    assert!(
        matches!(err, Err(user_admin::UserAdminError::LastUserManager)),
        "{err:?}"
    );
}

// 13. Grant/revoke takes effect on the next request; self-revoke of a
// users.manage binding is refused; the last manager survives revocation.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn grant_and_revoke_role_bindings(pool: PgPool) {
    let app = app(&pool);
    let (actor, tok) = admin_actor(&pool, &app, "+919310000001", "root.a13").await;
    let uid = create_staff(&app, &tok, "+919310000002", "grant.me", "FIELD_STAFF").await;

    // Grant SUPPORT → admin.access effective immediately.
    let (s, b) = post(
        &app,
        &format!("/api/v1/admin/users/{uid}/roles"),
        Some(&tok),
        json!({"role_key":"SUPPORT"}),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED, "{b}");
    let binding: String = b["binding_id"].as_str().unwrap().to_owned();

    // Staff user logs in (change + session) and reaches an admin.read route.
    let (_s, lb) = pw_login(&app, "grant.me", PW).await;
    let change = lb["change_token"].as_str().unwrap().to_owned();
    let (_s, sb) = post(
        &app,
        "/api/v1/auth/password-change",
        None,
        json!({"change_token":change,"new_password":PW2}),
    )
    .await;
    let staff_tok = sb["access_token"].as_str().unwrap().to_owned();
    let (s, _) = get(&app, "/api/v1/admin/users", Some(&staff_tok)).await;
    assert_eq!(s, StatusCode::OK);

    let (s, b) = del(
        &app,
        &format!("/api/v1/admin/role-bindings/{binding}"),
        Some(&tok),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{b}");
    // FIELD_STAFF has no admin.access → next request is denied.
    let (s, _) = get(&app, "/api/v1/admin/users", Some(&staff_tok)).await;
    assert_eq!(s, StatusCode::FORBIDDEN);

    // An actor cannot strip their own users.manage binding.
    let own: Uuid =
        sqlx::query_scalar("SELECT id FROM role_bindings WHERE user_id=$1 AND role_key='ADMIN'")
            .bind(actor)
            .fetch_one(&pool)
            .await
            .unwrap();
    let (s, b) = del(
        &app,
        &format!("/api/v1/admin/role-bindings/{own}"),
        Some(&tok),
    )
    .await;
    assert_eq!(
        (s, &b["code"]),
        (StatusCode::CONFLICT, &json!("SELF_ACTION")),
        "{b}"
    );

    // Last-manager guard at the persistence boundary: a suspended holder
    // (bindings still satisfy dominance) revoking the sole ACTIVE manager's
    // binding leaves zero ACTIVE holders.
    mkrole(&pool, "T_LAST2", &["users.manage"]).await;
    let sole = new_user(&pool, "+919310000003").await;
    let sole_binding: Uuid = sqlx::query_scalar(
        "INSERT INTO role_bindings (user_id,role_key) VALUES ($1,'T_LAST2') RETURNING id",
    )
    .bind(sole)
    .fetch_one(&pool)
    .await
    .unwrap();
    let suspended = new_user(&pool, "+919310000004").await;
    sqlx::query("INSERT INTO role_bindings (user_id,role_key) VALUES ($1,'T_LAST2')")
        .bind(suspended)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE users SET status='SUSPENDED' WHERE id=$1")
        .bind(suspended)
        .execute(&pool)
        .await
        .unwrap();
    // Root admin is still an ACTIVE holder → the revoke is allowed.
    let err = user_admin::revoke_binding(&pool, actor, sole_binding, None).await;
    assert!(err.is_ok(), "{err:?}");
    // Re-grant, then remove the admin's holding so `sole` is the only ACTIVE
    // manager left; a suspended holder's revocation must hit the guard.
    sqlx::query(
        "INSERT INTO role_bindings (user_id,role_key) VALUES ($1,'T_LAST2') ON CONFLICT DO NOTHING",
    )
    .bind(sole)
    .execute(&pool)
    .await
    .unwrap();
    let b2: Uuid =
        sqlx::query_scalar("SELECT id FROM role_bindings WHERE user_id=$1 AND role_key='T_LAST2'")
            .bind(sole)
            .fetch_one(&pool)
            .await
            .unwrap();
    sqlx::query("DELETE FROM role_bindings WHERE user_id=$1 AND role_key='ADMIN'")
        .bind(actor)
        .execute(&pool)
        .await
        .unwrap();
    let err = user_admin::revoke_binding(&pool, suspended, b2, None).await;
    assert!(
        matches!(err, Err(user_admin::UserAdminError::LastUserManager)),
        "{err:?}"
    );
}

// 14. Edits apply, login conflicts are 409, and a non-admin actor cannot
// touch an is_admin account.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn edit_user_and_admin_dominance(pool: PgPool) {
    let app = app(&pool);
    let (_a, tok) = admin_actor(&pool, &app, "+919320000001", "root.a14").await;
    let uid = create_staff(&app, &tok, "+919320000002", "edit.me", "FIELD_STAFF").await;
    create_staff(&app, &tok, "+919320000003", "other.id", "FIELD_STAFF").await;

    let (s, b) = patch(
        &app,
        &format!("/api/v1/admin/users/{uid}"),
        Some(&tok),
        json!({"display_name":"Renamed","login_id":"edit.new"}),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{b}");
    let (name, login): (Option<String>, String) =
        sqlx::query_as("SELECT display_name,login_id FROM users WHERE id=$1")
            .bind(uid)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(
        (name.as_deref(), login.as_str()),
        (Some("Renamed"), "edit.new")
    );

    let (s, b) = patch(
        &app,
        &format!("/api/v1/admin/users/{uid}"),
        Some(&tok),
        json!({"login_id":"other.id"}),
    )
    .await;
    assert_eq!(
        (s, &b["code"]),
        (StatusCode::CONFLICT, &json!("LOGIN_ID_TAKEN")),
        "{b}"
    );

    // A users.manage actor who is NOT is_admin cannot edit an is_admin target.
    mkrole(&pool, "T_UM2", &["users.manage"]).await;
    let weak = new_user(&pool, "+919320000004").await;
    sqlx::query("INSERT INTO role_bindings (user_id,role_key) VALUES ($1,'T_UM2')")
        .bind(weak)
        .execute(&pool)
        .await
        .unwrap();
    identity::set_credentials(&pool, weak, "weak.mgr", PW)
        .await
        .unwrap();
    let (_s, b) = pw_login(&app, "weak.mgr", PW).await;
    let weak_tok = b["access_token"].as_str().unwrap().to_owned();
    let admin = new_user(&pool, "+919320000005").await;
    sqlx::query("UPDATE users SET is_admin=true WHERE id=$1")
        .bind(admin)
        .execute(&pool)
        .await
        .unwrap();
    let (s, b) = patch(
        &app,
        &format!("/api/v1/admin/users/{admin}"),
        Some(&weak_tok),
        json!({"display_name":"Nope"}),
    )
    .await;
    assert_eq!(s, StatusCode::FORBIDDEN, "{b}");
    let (s, _) = get(&app, "/api/v1/admin/users", Some(&weak_tok)).await;
    // The management reads still work for the weaker actor.
    assert_ne!(s, StatusCode::NOT_FOUND);
}

// 15. No endpoint can ever set is_admin.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn is_admin_never_settable_through_endpoints(pool: PgPool) {
    let app = app(&pool);
    let (_a, tok) = admin_actor(&pool, &app, "+919330000001", "root.a15").await;
    let mut body = create_body("+919330000002", "no.admin", "ADMIN");
    body["is_admin"] = json!(true);
    let (s, b) = post(&app, "/api/v1/admin/users", Some(&tok), body).await;
    assert_eq!(s, StatusCode::CREATED, "{b}");
    let uid: Uuid = b["user_id"].as_str().unwrap().parse().unwrap();
    let flag: bool = sqlx::query_scalar("SELECT is_admin FROM users WHERE id=$1")
        .bind(uid)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(!flag, "is_admin must stay false");

    let (s, _) = patch(
        &app,
        &format!("/api/v1/admin/users/{uid}"),
        Some(&tok),
        json!({"is_admin":true,"display_name":"Try"}),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    let flag: bool = sqlx::query_scalar("SELECT is_admin FROM users WHERE id=$1")
        .bind(uid)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(!flag);
}

// A. Non-is_admin ADMIN holder must not strip a super admin's binding;
// an is_admin actor can.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn revoke_binding_requires_dominance_over_target(pool: PgPool) {
    let app = app(&pool);
    // Actor with full ADMIN permissions but NOT is_admin.
    let delegate = new_user(&pool, "+919340000001").await;
    sqlx::query("INSERT INTO role_bindings (user_id,role_key) VALUES ($1,'ADMIN')")
        .bind(delegate)
        .execute(&pool)
        .await
        .unwrap();
    identity::set_credentials(&pool, delegate, "delegate.adm", PW)
        .await
        .unwrap();
    let (_s, b) = pw_login(&app, "delegate.adm", PW).await;
    let dtok = b["access_token"].as_str().unwrap().to_owned();

    // Super admin target.
    let superadmin = new_user(&pool, "+919340000002").await;
    sqlx::query("UPDATE users SET is_admin=true WHERE id=$1")
        .bind(superadmin)
        .execute(&pool)
        .await
        .unwrap();
    let binding: Uuid = sqlx::query_scalar(
        "INSERT INTO role_bindings (user_id,role_key) VALUES ($1,'ADMIN') RETURNING id",
    )
    .bind(superadmin)
    .fetch_one(&pool)
    .await
    .unwrap();

    let (s, b) = del(
        &app,
        &format!("/api/v1/admin/role-bindings/{binding}"),
        Some(&dtok),
    )
    .await;
    assert_eq!(
        (s, &b["code"]),
        (StatusCode::FORBIDDEN, &json!("FORBIDDEN")),
        "{b}"
    );
    assert!(
        sqlx::query_scalar::<_, bool>("SELECT EXISTS(SELECT 1 FROM role_bindings WHERE id=$1)")
            .bind(binding)
            .fetch_one(&pool)
            .await
            .unwrap()
    );

    // A genuine super admin can revoke it.
    let (_a, tok) = admin_actor(&pool, &app, "+919340000003", "root.a16").await;
    let (s, b) = del(
        &app,
        &format!("/api/v1/admin/role-bindings/{binding}"),
        Some(&tok),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{b}");
}

// B. A second reset invalidates an earlier change token — pwv is compared
// at microsecond precision so back-to-back resets cannot alias.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn second_reset_kills_earlier_change_token(pool: PgPool) {
    let app = app(&pool);
    let (_a, tok) = admin_actor(&pool, &app, "+919350000001", "root.a17").await;
    let uid = create_staff(&app, &tok, "+919350000002", "reset.pwv", "FIELD_STAFF").await;

    let (_s, b) = pw_login(&app, "reset.pwv", PW).await;
    let token_a = b["change_token"].as_str().unwrap().to_owned();

    // Two resets immediately: the first token must die with its password.
    for pw in ["Temp-One-123", "Temp-Two-123"] {
        let (s, b) = post(
            &app,
            &format!("/api/v1/admin/users/{uid}/password-reset"),
            Some(&tok),
            json!({"temp_password":pw}),
        )
        .await;
        assert_eq!(s, StatusCode::OK, "{b}");
    }
    let (s, b) = post(
        &app,
        "/api/v1/auth/password-change",
        None,
        json!({"change_token":token_a,"new_password":"Fresh-Pass-9"}),
    )
    .await;
    assert_eq!(
        (s, &b["code"]),
        (StatusCode::UNAUTHORIZED, &json!("CHANGE_TOKEN_INVALID")),
        "{b}"
    );

    // The token minted after the latest reset still works.
    let (_s, b) = pw_login(&app, "reset.pwv", "Temp-Two-123").await;
    let token_b = b["change_token"].as_str().unwrap().to_owned();
    let (s, b) = post(
        &app,
        "/api/v1/auth/password-change",
        None,
        json!({"change_token":token_b,"new_password":"Fresh-Pass-9"}),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{b}");
}
