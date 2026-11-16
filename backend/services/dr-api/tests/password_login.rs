#![cfg(feature = "db-tests")]
//! ID + password login for operations accounts (admin / staff).
mod common;
use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use dr_api::{AppState, router};
use dr_persistence::identity;
use serde_json::{Value, json};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

fn app(pool: &PgPool) -> axum::Router {
    router(AppState::for_tests(pool.clone()))
}

async fn post(
    app: &axum::Router,
    uri: &str,
    token: Option<&str>,
    body: Value,
) -> (StatusCode, Value) {
    let mut r = Request::builder()
        .method("POST")
        .uri(uri)
        .header("content-type", "application/json");
    if let Some(t) = token {
        r = r.header("authorization", format!("Bearer {t}"));
    }
    let resp = app
        .clone()
        .oneshot(r.body(Body::from(body.to_string())).unwrap())
        .await
        .unwrap();
    let s = resp.status();
    let b = axum::body::to_bytes(resp.into_body(), 1 << 20)
        .await
        .unwrap();
    (s, serde_json::from_slice(&b).unwrap_or(json!({})))
}

async fn admin_user(pool: &PgPool, mobile: &str, login: &str, password: &str) -> Uuid {
    let id: Uuid =
        sqlx::query_scalar("INSERT INTO users (mobile,is_admin) VALUES ($1,true) RETURNING id")
            .bind(mobile)
            .fetch_one(pool)
            .await
            .unwrap();
    identity::set_credentials(pool, id, login, password)
        .await
        .unwrap();
    id
}

const PW: &str = "Correct-Horse-9";

#[sqlx::test(migrations = "../../../db/migrations")]
async fn admin_logs_in_with_id_and_password(pool: PgPool) {
    admin_user(&pool, "+919100000001", "Ops.Admin", PW).await;
    let app = app(&pool);
    // login id is case-insensitive
    let (s, b) = post(
        &app,
        "/api/v1/auth/password-login",
        None,
        json!({"login_id":"ops.admin","password":PW}),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(b["password_change_required"], json!(false));
    let token = b["access_token"].as_str().unwrap();
    assert_eq!(token.split('.').count(), 2, "real backend token shape");
    let (s, _) = {
        let r = Request::builder()
            .method("GET")
            .uri("/api/v1/me")
            .header("authorization", format!("Bearer {token}"))
            .body(Body::empty())
            .unwrap();
        let resp = app.clone().oneshot(r).await.unwrap();
        (resp.status(), ())
    };
    assert_eq!(s, StatusCode::OK);
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn wrong_password_and_unknown_id_are_indistinguishable(pool: PgPool) {
    admin_user(&pool, "+919100000002", "real.admin", PW).await;
    let app = app(&pool);
    let (s1, b1) = post(
        &app,
        "/api/v1/auth/password-login",
        None,
        json!({"login_id":"real.admin","password":"wrong-password-1"}),
    )
    .await;
    let (s2, b2) = post(
        &app,
        "/api/v1/auth/password-login",
        None,
        json!({"login_id":"ghost.admin","password":"wrong-password-1"}),
    )
    .await;
    assert_eq!(
        (s1, &b1["code"]),
        (StatusCode::UNAUTHORIZED, &json!("INVALID_CREDENTIALS"))
    );
    assert_eq!((s2, &b2["code"]), (s1, &b1["code"]));
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn five_failures_lock_even_the_correct_password(pool: PgPool) {
    admin_user(&pool, "+919100000003", "lock.admin", PW).await;
    let app = app(&pool);
    for _ in 0..5 {
        let (s, _) = post(
            &app,
            "/api/v1/auth/password-login",
            None,
            json!({"login_id":"lock.admin","password":"nope-nope-nope"}),
        )
        .await;
        assert_eq!(s, StatusCode::UNAUTHORIZED);
    }
    let (s, b) = post(
        &app,
        "/api/v1/auth/password-login",
        None,
        json!({"login_id":"lock.admin","password":PW}),
    )
    .await;
    assert_eq!(s, StatusCode::TOO_MANY_REQUESTS, "{b}");
    assert_eq!(b["code"], "LOGIN_LOCKED");
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn concurrent_guesses_cannot_dodge_the_lock(pool: PgPool) {
    admin_user(&pool, "+919100000004", "race.admin", PW).await;
    let app = app(&pool);
    let mut set = tokio::task::JoinSet::new();
    for _ in 0..12 {
        let a = app.clone();
        set.spawn(async move {
            post(
                &a,
                "/api/v1/auth/password-login",
                None,
                json!({"login_id":"race.admin","password":"guess-guess-1"}),
            )
            .await
            .0
        });
    }
    while set.join_next().await.is_some() {}
    let (s, _) = post(
        &app,
        "/api/v1/auth/password-login",
        None,
        json!({"login_id":"race.admin","password":PW}),
    )
    .await;
    assert_eq!(s, StatusCode::TOO_MANY_REQUESTS);
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn customers_and_suspended_accounts_cannot_use_password_login(pool: PgPool) {
    // Customer with credentials but no ops role / not admin.
    let c: Uuid =
        sqlx::query_scalar("INSERT INTO users (mobile) VALUES ('+919100000005') RETURNING id")
            .fetch_one(&pool)
            .await
            .unwrap();
    identity::set_credentials(&pool, c, "customer.one", PW)
        .await
        .unwrap();
    // Suspended admin.
    let a = admin_user(&pool, "+919100000006", "susp.admin", PW).await;
    sqlx::query("UPDATE users SET status='SUSPENDED' WHERE id=$1")
        .bind(a)
        .execute(&pool)
        .await
        .unwrap();
    let app = app(&pool);
    for login in ["customer.one", "susp.admin"] {
        let (s, b) = post(
            &app,
            "/api/v1/auth/password-login",
            None,
            json!({"login_id":login,"password":PW}),
        )
        .await;
        assert_eq!(s, StatusCode::UNAUTHORIZED, "{login}: {b}");
    }
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn staff_with_role_binding_can_log_in_and_weak_passwords_are_refused(pool: PgPool) {
    let u: Uuid =
        sqlx::query_scalar("INSERT INTO users (mobile) VALUES ('+919100000007') RETURNING id")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(matches!(
        identity::set_credentials(&pool, u, "field.one", "short").await,
        Err(identity::IdentityError::WeakPassword)
    ));
    identity::set_credentials(&pool, u, "field.one", PW)
        .await
        .unwrap();
    sqlx::query("INSERT INTO role_bindings (user_id,role_key) VALUES ($1,'FIELD_STAFF')")
        .bind(u)
        .execute(&pool)
        .await
        .unwrap();
    let app = app(&pool);
    let (s, b) = post(
        &app,
        "/api/v1/auth/password-login",
        None,
        json!({"login_id":"field.one","password":PW}),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{b}");
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn password_is_stored_as_argon2_hash_never_plaintext(pool: PgPool) {
    let id = admin_user(&pool, "+919100000008", "hash.admin", PW).await;
    let h: String = sqlx::query_scalar("SELECT password_hash FROM users WHERE id=$1")
        .bind(id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(h.starts_with("$argon2id$"), "{h}");
    assert!(!h.contains(PW));
}
