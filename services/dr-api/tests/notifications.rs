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
    let mut r = Request::builder().method(method).uri(uri);
    if let Some(t) = token {
        r = r.header("authorization", format!("Bearer {t}"));
    }
    let resp = app
        .clone()
        .oneshot(
            r.header("content-type", "application/json")
                .body(Body::from(body.to_owned()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = resp.status();
    let bytes = axum::body::to_bytes(resp.into_body(), 1 << 20)
        .await
        .unwrap();
    (status, serde_json::from_slice(&bytes).unwrap_or(json!({})))
}

async fn login(app: &axum::Router, mobile: &str) -> String {
    let (_, ch) = call(
        app,
        "POST",
        "/api/v1/auth/otp/request",
        None,
        &json!({"mobile": mobile}).to_string(),
    )
    .await;
    let (_, t) = call(
        app,
        "POST",
        "/api/v1/auth/otp/verify",
        None,
        &json!({"challenge_id": ch["challenge_id"], "code": "123456"}).to_string(),
    )
    .await;
    t["access_token"].as_str().unwrap().to_owned()
}

async fn admin(pool: &PgPool, app: &axum::Router, mobile: &str) -> String {
    let pin = dr_persistence::crypto::hmac_sha256(
        b"test-signing-key-32-bytes-padded!!",
        b"admin-pin:4321",
    );
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO users (mobile,is_admin,admin_pin_hash) VALUES ($1,true,$2) RETURNING id",
    )
    .bind(mobile)
    .bind(&pin[..])
    .fetch_one(pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO role_bindings (user_id,role_key) VALUES ($1,'ADMIN')")
        .bind(id)
        .execute(pool)
        .await
        .unwrap();
    let (_, ch) = call(
        app,
        "POST",
        "/api/v1/auth/otp/request",
        None,
        &json!({"mobile": mobile}).to_string(),
    )
    .await;
    let (_, body) = call(
        app,
        "POST",
        "/api/v1/auth/otp/verify",
        None,
        &json!({"challenge_id": ch["challenge_id"], "code": "123456"}).to_string(),
    )
    .await;
    let (_, t) = call(
        app,
        "POST",
        "/api/v1/auth/admin-factor",
        None,
        &json!({"factor_token": body["factor_token"], "pin": "4321"}).to_string(),
    )
    .await;
    t["access_token"].as_str().unwrap().to_owned()
}

/// Notifications ride the outbox; non-staff are denied.
#[sqlx::test(migrations = "../../db/migrations")]
async fn p8_notification_queue(pool: PgPool) {
    let app = app(&pool);
    let admin_tok = admin(&pool, &app, "+919990000101").await;
    let user: Uuid = sqlx::query_scalar("SELECT id FROM users LIMIT 1")
        .fetch_one(&pool)
        .await
        .unwrap();
    let (status, _) = call(
        &app,
        "POST",
        "/api/v1/notifications",
        Some(&admin_tok),
        &json!({"template_key":"booking.confirmed","recipient_user_id":user,"payload":{"ref":"DR-1"}}).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let queued: i64 =
        sqlx::query_scalar("SELECT count(*) FROM notification_queue WHERE state='QUEUED'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(queued, 1);
    // Outbox got the dispatch event.
    let outbox: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM outbox_events WHERE event_type='notification.send'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(outbox, 1);
    // Customer can't queue templates.
    let customer = login(&app, "+919990000102").await;
    let (status, _) = call(
        &app,
        "POST",
        "/api/v1/notifications",
        Some(&customer),
        &json!({"template_key":"booking.confirmed","recipient_user_id":user,"payload":{}})
            .to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

/// Try-on: disabled by default (403); enabled path enforces quota + retention.
#[sqlx::test(migrations = "../../db/migrations")]
async fn p8_tryon_quota(pool: PgPool) {
    let app = app(&pool);
    let token = login(&app, "+919990000103").await;
    // Feature flag off → TRYON_DISABLED.
    unsafe { std::env::set_var("FEATURE_TRYON", "false") };
    let (status, body) = call(
        &app,
        "POST",
        "/api/v1/tryon",
        Some(&token),
        &json!({"source_media_id":Uuid::new_v4()}).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["code"], "TRYON_DISABLED");
    // Enabled: upload a finalized selfie, request try-on.
    unsafe { std::env::set_var("FEATURE_TRYON", "true") };
    let (_, intent) = call(
        &app,
        "POST",
        "/api/v1/media/upload-intents",
        Some(&token),
        &json!({"purpose":"TRYON_INPUT","declared_mime":"image/png","size_bytes":16}).to_string(),
    )
    .await;
    let media = intent["media_id"].as_str().unwrap().to_owned();
    app.clone()
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri(intent["url"].as_str().unwrap())
                .body(Body::from(b"\x89PNG\r\n\x1a\nfakepngdata".to_vec()))
                .unwrap(),
        )
        .await
        .unwrap();
    call(
        &app,
        "POST",
        &format!("/api/v1/media/{media}/finalize"),
        Some(&token),
        "{}",
    )
    .await;
    // Quota = 3 → first 3 succeed, 4th is QUOTA_EXCEEDED.
    for i in 0..3 {
        let (status, _) = call(
            &app,
            "POST",
            "/api/v1/tryon",
            Some(&token),
            &json!({"source_media_id":media}).to_string(),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "request {i}");
    }
    let (status, body) = call(
        &app,
        "POST",
        "/api/v1/tryon",
        Some(&token),
        &json!({"source_media_id":media}).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], "QUOTA_EXCEEDED");
    // Retention: force expiry, run expire → DELETED.
    sqlx::query("UPDATE tryon_sessions SET retention_until=now()-interval '1s'")
        .execute(&pool)
        .await
        .unwrap();
    let deleted = dr_persistence::notifications::expire_tryons(&pool)
        .await
        .unwrap();
    assert_eq!(deleted, 3);
    unsafe { std::env::remove_var("FEATURE_TRYON") };
}
