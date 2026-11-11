#![cfg(feature = "db-tests")]
use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use dr_api::{AppState, router};
use serde_json::{Value, json};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

fn app(pool: &PgPool) -> axum::Router {
    router(AppState::for_tests(pool.clone()))
}

async fn call(
    app: &axum::Router,
    method: &str,
    uri: &str,
    token: Option<&str>,
    body: &str,
) -> (StatusCode, Value) {
    let mut request = Request::builder().method(method).uri(uri);
    if let Some(t) = token {
        request = request.header("authorization", format!("Bearer {t}"));
    }
    let response = app
        .clone()
        .oneshot(
            request
                .header("content-type", "application/json")
                .body(Body::from(body.to_owned()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 1 << 20)
        .await
        .unwrap();
    (status, serde_json::from_slice(&bytes).unwrap_or(json!({})))
}

async fn login(app: &axum::Router, mobile: &str) -> Value {
    let (status, challenge) = call(
        app,
        "POST",
        "/api/v1/auth/otp/request",
        None,
        &json!({"mobile": mobile}).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, tokens) = call(
        app,
        "POST",
        "/api/v1/auth/otp/verify",
        None,
        &json!({"challenge_id": challenge["challenge_id"], "code": "123456"}).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(!tokens["access_token"].as_str().unwrap().is_empty());
    tokens
}

#[sqlx::test(migrations = "../../db/migrations")]
async fn p1_otp_atomic(pool: PgPool) {
    let app = app(&pool);
    let (_, challenge) = call(
        &app,
        "POST",
        "/api/v1/auth/otp/request",
        None,
        r#"{"mobile":"+919898000001"}"#,
    )
    .await;
    let verify = || {
        let app = app.clone();
        let id = challenge["challenge_id"].clone();
        async move {
            call(
                &app,
                "POST",
                "/api/v1/auth/otp/verify",
                None,
                &json!({"challenge_id": id, "code": "123456"}).to_string(),
            )
            .await
            .0
        }
    };
    let (a, b) = tokio::join!(verify(), verify());
    let statuses = [a, b];
    assert!(statuses.contains(&StatusCode::OK));
    // Exactly one wins; the loser sees the challenge consumed.
    assert_eq!(statuses.iter().filter(|s| **s == StatusCode::OK).count(), 1);
    // Wrong code is rejected and counts an attempt.
    let (_, c2) = call(
        &app,
        "POST",
        "/api/v1/auth/otp/request",
        None,
        r#"{"mobile":"+919898000002"}"#,
    )
    .await;
    let (status, _) = call(
        &app,
        "POST",
        "/api/v1/auth/otp/verify",
        None,
        &json!({"challenge_id": c2["challenge_id"], "code": "000000"}).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[sqlx::test(migrations = "../../db/migrations")]
async fn p1_refresh_reuse(pool: PgPool) {
    let app = app(&pool);
    let tokens = login(&app, "+919898000003").await;
    let refresh = tokens["refresh_token"].as_str().unwrap().to_owned();
    let (status, rotated) = call(
        &app,
        "POST",
        "/api/v1/auth/refresh",
        None,
        &json!({"refresh_token": refresh}).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    // Reusing the rotated token triggers family revocation.
    let (status, _) = call(
        &app,
        "POST",
        "/api/v1/auth/refresh",
        None,
        &json!({"refresh_token": refresh}).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    // Even the freshly rotated token is revoked by the reuse event.
    let (status, _) = call(
        &app,
        "POST",
        "/api/v1/auth/refresh",
        None,
        &json!({"refresh_token": rotated["refresh_token"]}).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[sqlx::test(migrations = "../../db/migrations")]
async fn p1_admin_second_factor(pool: PgPool) {
    // Provision an admin with a PIN matching the test signing key.
    let pin_hash = dr_persistence::crypto::hmac_sha256(
        b"test-signing-key-32-bytes-padded!!",
        b"admin-pin:4321",
    );
    sqlx::query(
        "INSERT INTO users (mobile,is_admin,admin_pin_hash) VALUES ('+919898000004',true,$1)",
    )
    .bind(&pin_hash[..])
    .execute(&pool)
    .await
    .unwrap();
    let app = app(&pool);
    let (_, challenge) = call(
        &app,
        "POST",
        "/api/v1/auth/otp/request",
        None,
        r#"{"mobile":"+919898000004"}"#,
    )
    .await;
    let (status, body) = call(
        &app,
        "POST",
        "/api/v1/auth/otp/verify",
        None,
        &json!({"challenge_id": challenge["challenge_id"], "code": "123456"}).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["admin_factor_required"], true);
    assert!(body["access_token"].as_str().unwrap().is_empty());
    let factor = body["factor_token"].as_str().unwrap();
    let (status, _) = call(
        &app,
        "POST",
        "/api/v1/auth/admin-factor",
        None,
        &json!({"factor_token": factor, "pin": "9999"}).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, tokens) = call(
        &app,
        "POST",
        "/api/v1/auth/admin-factor",
        None,
        &json!({"factor_token": factor, "pin": "4321"}).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(!tokens["access_token"].as_str().unwrap().is_empty());
}

struct Fixture {
    staff_a: Uuid,
    staff_b: Uuid,
    outsider: Uuid,
    verifier: Uuid,
    boutique_a: Uuid,
    boutique_b: Uuid,
}

async fn fixture(pool: &PgPool) -> Fixture {
    let mk = |mobile: String| async move {
        sqlx::query_scalar::<_, Uuid>("INSERT INTO users (mobile) VALUES ($1) RETURNING id")
            .bind(mobile)
            .fetch_one(pool)
            .await
            .unwrap()
    };
    let owner = mk("+919900000001".into()).await;
    let staff_a = mk("+919900000002".into()).await;
    let staff_b = mk("+919900000003".into()).await;
    let outsider = mk("+919900000004".into()).await;
    let verifier = mk("+919900000005".into()).await;
    async fn boutique(pool: &PgPool, name: &str, owner: Uuid) -> Uuid {
        let profile: Uuid = sqlx::query_scalar(
            "INSERT INTO partner_profiles (type,owner_user_id,display_name) VALUES ('BOUTIQUE',$1,$2) RETURNING id",
        )
        .bind(owner)
        .bind(name)
        .fetch_one(pool)
        .await
        .unwrap();
        sqlx::query_scalar::<_, Uuid>(
            "INSERT INTO boutiques (partner_profile_id,status) VALUES ($1,'APPROVED') RETURNING id",
        )
        .bind(profile)
        .fetch_one(pool)
        .await
        .unwrap()
    }
    let boutique_a = boutique(pool, "A", owner).await;
    let boutique_b = boutique(pool, "B", owner).await;
    dr_persistence::access::assign_membership(
        pool,
        boutique_a,
        staff_a,
        &["listing.draft".to_string()],
        owner,
    )
    .await
    .unwrap();
    sqlx::query("INSERT INTO role_bindings (user_id,role_key) VALUES ($1,'ADMIN')")
        .bind(verifier)
        .execute(pool)
        .await
        .unwrap();
    Fixture {
        staff_a,
        staff_b,
        outsider,
        verifier,
        boutique_a,
        boutique_b,
    }
}

async fn user_token(app: &axum::Router, mobile: &str) -> String {
    login(app, mobile).await["access_token"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// Table-driven permission matrix: role/city/boutique scope and membership
/// scope checks for the P1 matrix rows.
#[sqlx::test(migrations = "../../db/migrations")]
async fn p1_scope_matrix(pool: PgPool) {
    let f = fixture(&pool).await;
    // Membership grants listing.draft only inside boutique A.
    assert!(
        dr_persistence::access::membership_scopes(&pool, f.staff_a, f.boutique_a)
            .await
            .unwrap()
            .contains(&"listing.draft".to_string())
    );
    assert!(
        dr_persistence::access::membership_scopes(&pool, f.staff_a, f.boutique_b)
            .await
            .unwrap()
            .is_empty()
    );
    // Role permission: verifier has identity.review globally, staff do not.
    for (user, expected) in [(f.verifier, true), (f.staff_a, false), (f.outsider, false)] {
        assert_eq!(
            dr_persistence::access::has_permission(&pool, user, "identity.review", None, None)
                .await
                .unwrap(),
            expected
        );
    }
    // City-scoped binding only matches its city.
    let raipur: Uuid = sqlx::query_scalar("SELECT id FROM cities WHERE name='Raipur'")
        .fetch_one(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO role_bindings (user_id,role_key,city_id) VALUES ($1,'FIELD_STAFF',$2)",
    )
    .bind(f.staff_b)
    .bind(raipur)
    .execute(&pool)
    .await
    .unwrap();
    assert!(
        dr_persistence::access::has_permission(
            &pool,
            f.staff_b,
            "task.perform",
            Some(raipur),
            None
        )
        .await
        .unwrap()
    );
    assert!(
        !dr_persistence::access::has_permission(
            &pool,
            f.staff_b,
            "task.perform",
            Some(Uuid::new_v4()),
            None
        )
        .await
        .unwrap()
    );
}

/// AT-23 scope primitive: a worker cannot act on an unassigned task scope.
#[sqlx::test(migrations = "../../db/migrations")]
async fn at_23_scope_unassigned_denied(pool: PgPool) {
    let f = fixture(&pool).await;
    // staff_a has membership but no task.perform permission anywhere.
    assert!(
        !dr_persistence::access::has_permission(&pool, f.staff_a, "task.perform", None, None)
            .await
            .unwrap()
    );
    // staff_b bound to boutique B only cannot act in boutique A.
    sqlx::query(
        "INSERT INTO role_bindings (user_id,role_key,boutique_id) VALUES ($1,'FIELD_STAFF',$2)",
    )
    .bind(f.staff_b)
    .bind(f.boutique_b)
    .execute(&pool)
    .await
    .unwrap();
    assert!(
        !dr_persistence::access::has_permission(
            &pool,
            f.staff_b,
            "task.perform",
            None,
            Some(f.boutique_a)
        )
        .await
        .unwrap()
    );
}

/// AT-03 scope part: boutique staff member denied on another boutique's
/// member management; the boutique owner is allowed.
#[sqlx::test(migrations = "../../db/migrations")]
async fn at_03_scope_boutique_members(pool: PgPool) {
    let f = fixture(&pool).await;
    let app = app(&pool);
    let staff_token = user_token(&app, "+919900000002").await;
    let owner_token = user_token(&app, "+919900000001").await;
    // Staff of boutique A cannot grant members on boutique A or B.
    for boutique in [f.boutique_a, f.boutique_b] {
        let (status, _) = call(
            &app,
            "POST",
            &format!("/api/v1/boutiques/{boutique}/members"),
            Some(&staff_token),
            &json!({"user_id": f.outsider, "scopes": ["listing.draft"]}).to_string(),
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
    }
    // The owner grants membership on their own boutique.
    let (status, body) = call(
        &app,
        "POST",
        &format!("/api/v1/boutiques/{}/members", f.boutique_a),
        Some(&owner_token),
        &json!({"user_id": f.staff_b, "scopes": ["listing.draft"]}).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(body["membership_id"].is_string());
}

/// AT-48: revoked membership loses access; the grant/revoke remain attributed
/// in audit events.
#[sqlx::test(migrations = "../../db/migrations")]
async fn at_48_membership_revocation(pool: PgPool) {
    let f = fixture(&pool).await;
    let app = app(&pool);
    let owner_token = user_token(&app, "+919900000001").await;
    // Grant then revoke staff_b on boutique A.
    let grant = json!({"user_id": f.staff_b, "scopes": ["listing.draft"]}).to_string();
    let (status, _) = call(
        &app,
        "POST",
        &format!("/api/v1/boutiques/{}/members", f.boutique_a),
        Some(&owner_token),
        &grant,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        !dr_persistence::access::membership_scopes(&pool, f.staff_b, f.boutique_a)
            .await
            .unwrap()
            .is_empty()
    );
    let (status, body) = call(
        &app,
        "POST",
        &format!("/api/v1/boutiques/{}/members", f.boutique_a),
        Some(&owner_token),
        &json!({"user_id": f.staff_b, "scopes": []}).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["revoked"], true);
    assert!(
        dr_persistence::access::membership_scopes(&pool, f.staff_b, f.boutique_a)
            .await
            .unwrap()
            .is_empty()
    );
    let audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE event_type='access.membership'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(audits >= 2);
}

/// Private identity media: owner and verification scope can read, others get
/// 403; the download URL is signed and short-lived.
#[sqlx::test(migrations = "../../db/migrations")]
async fn p1_media_private(pool: PgPool) {
    fixture(&pool).await;
    let app = app(&pool);
    let owner_token = user_token(&app, "+919900000001").await;
    let outsider_token = user_token(&app, "+919900000004").await;
    let verifier_token = user_token(&app, "+919900000005").await;

    // Upload a PNG as IDENTITY media.
    let (status, intent) = call(
        &app,
        "POST",
        "/api/v1/media/upload-intents",
        Some(&owner_token),
        &json!({"purpose":"IDENTITY_DOCUMENT","declared_mime":"image/png","size_bytes":16})
            .to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let media_id = intent["media_id"].as_str().unwrap();
    let png: &[u8] = b"\x89PNG\r\n\x1a\nfakepngdata";
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri(intent["url"].as_str().unwrap())
                .body(Body::from(png.to_vec()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let (status, _) = call(
        &app,
        "POST",
        &format!("/api/v1/media/{media_id}/finalize"),
        Some(&owner_token),
        "{}",
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // Owner can issue a download URL; outsider cannot.
    let (status, _) = call(
        &app,
        "POST",
        &format!("/api/v1/media/{media_id}/download-intent"),
        Some(&outsider_token),
        "{}",
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, url) = call(
        &app,
        "POST",
        &format!("/api/v1/media/{media_id}/download-intent"),
        Some(&verifier_token),
        "{}",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(url["url"].as_str().unwrap())
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    // A tampered signature is rejected.
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!(
                    "/api/v1/media/{media_id}/content?exp=9999999999&sig=AAAA"
                ))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    // Upload intent rejects undeclared mime/size.
    let (status, _) = call(
        &app,
        "POST",
        "/api/v1/media/upload-intents",
        Some(&owner_token),
        &json!({"purpose":"IDENTITY_DOCUMENT","declared_mime":"image/svg+xml","size_bytes":16})
            .to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}

async fn admin_factor_token(pool: &PgPool, app: &axum::Router, mobile: &str) -> String {
    let pin_hash = dr_persistence::crypto::hmac_sha256(
        b"test-signing-key-32-bytes-padded!!",
        b"admin-pin:4321",
    );
    sqlx::query("INSERT INTO users (mobile,is_admin,admin_pin_hash) VALUES ($1,true,$2) ON CONFLICT (mobile) DO NOTHING")
        .bind(mobile)
        .bind(&pin_hash[..])
        .execute(pool)
        .await
        .unwrap();
    let (_, challenge) = call(
        app,
        "POST",
        "/api/v1/auth/otp/request",
        None,
        &json!({"mobile":mobile}).to_string(),
    )
    .await;
    let (_, body) = call(
        app,
        "POST",
        "/api/v1/auth/otp/verify",
        None,
        &json!({"challenge_id": challenge["challenge_id"], "code": "123456"}).to_string(),
    )
    .await;
    body["factor_token"].as_str().unwrap().to_owned()
}

#[sqlx::test(migrations = "../../db/migrations")]
async fn p0_03_pin_locks_after_five_wrong_even_if_then_correct(pool: PgPool) {
    let app = app(&pool);
    let factor = admin_factor_token(&pool, &app, "+919898000011").await;
    for _ in 0..5 {
        let (s, _) = call(
            &app,
            "POST",
            "/api/v1/auth/admin-factor",
            None,
            &json!({"factor_token": factor, "pin": "0000"}).to_string(),
        )
        .await;
        assert_eq!(s, StatusCode::UNAUTHORIZED);
    }
    let (s, b) = call(
        &app,
        "POST",
        "/api/v1/auth/admin-factor",
        None,
        &json!({"factor_token": factor, "pin": "4321"}).to_string(),
    )
    .await;
    assert_eq!(s, StatusCode::TOO_MANY_REQUESTS, "{b}");
    let locked: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE event_type='auth.admin_factor_locked'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(locked >= 1, "lockout is audited");
}

#[sqlx::test(migrations = "../../db/migrations")]
async fn p0_03_factor_is_one_time_replay_rejected(pool: PgPool) {
    let app = app(&pool);
    let factor = admin_factor_token(&pool, &app, "+919898000012").await;
    let body = json!({"factor_token": factor, "pin": "4321"}).to_string();
    let (s1, _) = call(&app, "POST", "/api/v1/auth/admin-factor", None, &body).await;
    assert_eq!(s1, StatusCode::OK);
    let (s2, _) = call(&app, "POST", "/api/v1/auth/admin-factor", None, &body).await;
    assert!(
        matches!(s2, StatusCode::UNAUTHORIZED | StatusCode::TOO_MANY_REQUESTS),
        "replay must not mint a 2nd session: {s2}"
    );
    let sessions: i64 = sqlx::query_scalar("SELECT count(*) FROM sessions WHERE user_id=(SELECT id FROM users WHERE mobile='+919898000012')")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(sessions, 1);
}

#[sqlx::test(migrations = "../../db/migrations")]
async fn p0_03_concurrent_correct_pin_single_session(pool: PgPool) {
    let app = app(&pool);
    let factor = admin_factor_token(&pool, &app, "+919898000013").await;
    let body = json!({"factor_token": factor, "pin": "4321"}).to_string();
    let mut set = tokio::task::JoinSet::new();
    for _ in 0..6 {
        let (a, b) = (app.clone(), body.clone());
        set.spawn(async move {
            call(&a, "POST", "/api/v1/auth/admin-factor", None, &b)
                .await
                .0
        });
    }
    let mut ok = 0;
    while let Some(r) = set.join_next().await {
        if r.unwrap() == StatusCode::OK {
            ok += 1;
        }
    }
    assert_eq!(
        ok, 1,
        "exactly one concurrent PIN verification may issue a session"
    );
}

async fn full_login(app: &axum::Router, mobile: &str) -> (String, String) {
    let (_, c) = call(
        app,
        "POST",
        "/api/v1/auth/otp/request",
        None,
        &json!({"mobile":mobile}).to_string(),
    )
    .await;
    let (s, t) = call(
        app,
        "POST",
        "/api/v1/auth/otp/verify",
        None,
        &json!({"challenge_id": c["challenge_id"], "code": "123456"}).to_string(),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    (
        t["access_token"].as_str().unwrap().to_owned(),
        t["refresh_token"].as_str().unwrap().to_owned(),
    )
}

#[sqlx::test(migrations = "../../db/migrations")]
async fn p0_04_suspended_user_loses_access_and_refresh_immediately(pool: PgPool) {
    let app = app(&pool);
    let (access, refresh) = full_login(&app, "+919898000021").await;
    let (s, _) = call(&app, "GET", "/api/v1/me", Some(&access), "").await;
    assert_eq!(s, StatusCode::OK);
    sqlx::query("UPDATE users SET status='SUSPENDED' WHERE mobile='+919898000021'")
        .execute(&pool)
        .await
        .unwrap();
    // Already-issued access token is dead at once (no 15-minute window).
    let (s, _) = call(&app, "GET", "/api/v1/me", Some(&access), "").await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    // Refresh cannot extend the session, and the family is revoked.
    let (s, _) = call(
        &app,
        "POST",
        "/api/v1/auth/refresh",
        None,
        &json!({"refresh_token": refresh}).to_string(),
    )
    .await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    let live: i64 = sqlx::query_scalar("SELECT count(*) FROM sessions WHERE revoked_at IS NULL AND user_id=(SELECT id FROM users WHERE mobile='+919898000021')")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(
        live, 0,
        "all sessions of a suspended user are revoked on refresh attempt"
    );
    // New login for a suspended user is refused.
    let (_, c) = call(
        &app,
        "POST",
        "/api/v1/auth/otp/request",
        None,
        r#"{"mobile":"+919898000021"}"#,
    )
    .await;
    let (s, _) = call(
        &app,
        "POST",
        "/api/v1/auth/otp/verify",
        None,
        &json!({"challenge_id": c["challenge_id"], "code": "123456"}).to_string(),
    )
    .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
}

#[sqlx::test(migrations = "../../db/migrations")]
async fn p0_04_logout_invalidates_refresh_and_account_switch_is_isolated(pool: PgPool) {
    let app = app(&pool);
    let (a1, r1) = full_login(&app, "+919898000022").await;
    let (a2, _) = full_login(&app, "+919898000023").await;
    let (_, me1) = call(&app, "GET", "/api/v1/me", Some(&a1), "").await;
    let (_, me2) = call(&app, "GET", "/api/v1/me", Some(&a2), "").await;
    assert_ne!(
        me1["mobile"], me2["mobile"],
        "each token resolves only to its own account"
    );
    let (s, _) = call(
        &app,
        "POST",
        "/api/v1/auth/logout",
        None,
        &json!({"refresh_token": r1}).to_string(),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    let (s, _) = call(
        &app,
        "POST",
        "/api/v1/auth/refresh",
        None,
        &json!({"refresh_token": r1}).to_string(),
    )
    .await;
    assert_eq!(
        s,
        StatusCode::UNAUTHORIZED,
        "refresh after logout must fail"
    );
}

#[sqlx::test(migrations = "../../db/migrations")]
async fn p0_04_forged_and_modified_tokens_rejected(pool: PgPool) {
    let app = app(&pool);
    let (access, _) = full_login(&app, "+919898000024").await;
    let (payload, sig) = access.split_once('.').unwrap();
    let (s, _) = call(
        &app,
        "GET",
        "/api/v1/me",
        Some(&format!("{payload}.{sig}x")),
        "",
    )
    .await;
    assert_eq!(s, StatusCode::UNAUTHORIZED, "modified signature");
    let other = payload.replacen(&payload[..4], "AAAA", 1);
    let (s, _) = call(
        &app,
        "GET",
        "/api/v1/me",
        Some(&format!("{other}.{sig}")),
        "",
    )
    .await;
    assert_eq!(s, StatusCode::UNAUTHORIZED, "modified payload");
    let (s, _) = call(&app, "GET", "/api/v1/me", Some("not.a.token"), "").await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
}
