//! Isolated staging: TRANSFER OTP via WAHA queue (mock WAHA HTTP, real Postgres).
#![cfg(feature = "db-tests")]
mod common;
use axum::{
    Json, Router,
    body::Body,
    http::{Request, StatusCode},
    routing::{get, post},
};
use common::{admin_token, login_token, user};
use dr_api::{AppState, router};
use dr_integrations::drivers::waha::WahaClient;
use serde_json::{Value, json};
use sqlx::PgPool;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use tower::ServiceExt;
use uuid::Uuid;

static MOCK_WAHA_SENDS: AtomicUsize = AtomicUsize::new(0);

async fn mock_waha_send() -> Json<serde_json::Value> {
    MOCK_WAHA_SENDS.fetch_add(1, Ordering::SeqCst);
    Json(json!({"id": "mock-provider-id"}))
}

async fn mock_waha_session() -> Json<serde_json::Value> {
    Json(json!({"status": "WORKING"}))
}

fn app_waha(pool: &PgPool) -> axum::Router {
    let mut state = AppState::for_tests(pool.clone());
    state.waha_transfer_otp = true;
    state.waha = WahaClient::from_env().map(Arc::new);
    router(state)
}

async fn call(
    app: &axum::Router,
    method: &str,
    uri: &str,
    token: Option<&str>,
    body: &str,
) -> (StatusCode, Value) {
    let mut r = Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json");
    if let Some(t) = token {
        r = r.header("authorization", format!("Bearer {t}"));
    }
    let resp = app
        .clone()
        .oneshot(r.body(Body::from(body.to_owned())).unwrap())
        .await
        .unwrap();
    let status = resp.status();
    let bytes = axum::body::to_bytes(resp.into_body(), 1 << 20)
        .await
        .unwrap();
    (status, serde_json::from_slice(&bytes).unwrap_or(json!({})))
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn cr2_transfer_whatsapp_enqueue_delivery_and_handover(pool: PgPool) {
    MOCK_WAHA_SENDS.store(0, Ordering::SeqCst);

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let mock = Router::new()
        .route("/api/sendText", post(mock_waha_send))
        .route("/api/sessions/outfixx-main", get(mock_waha_session));
    tokio::spawn(async move {
        axum::serve(listener, mock).await.ok();
    });
    // Test-only WAHA endpoint; not production.
    unsafe {
        std::env::set_var("WAHA_BASE_URL", format!("http://{addr}"));
        std::env::set_var("WAHA_API_KEY", "integration-test-key");
        std::env::set_var("WAHA_SESSION_NAME", "outfixx-main");
    }

    let app = app_waha(&pool);
    let waha = WahaClient::from_env().expect("waha test client");
    let admin = admin_token(&pool, &app, "+919912349901").await;
    let (unit, item) = common::custody_fixture(&pool, "STAFF_IN_TRANSIT").await;
    let staff = user(&pool).await;
    let mobile: String = sqlx::query_scalar("SELECT mobile FROM users WHERE id=$1")
        .bind(staff)
        .fetch_one(&pool)
        .await
        .unwrap();
    let tok = login_token(&app, &pool, &mobile).await;
    let (_, t) = call(
        &app,
        "POST",
        "/api/v1/staff-tasks",
        Some(&admin),
        &json!({"kind":"DELIVERY","unit_id":unit,"order_item_id":item,"assigned_to":staff})
            .to_string(),
    )
    .await;
    let task: Uuid = t["task_id"].as_str().unwrap().parse().unwrap();

    let (s, ch) = call(
        &app,
        "POST",
        &format!("/api/v1/staff-tasks/{task}/transfer-otp"),
        Some(&tok),
        &json!({"to_custody":"CUSTOMER"}).to_string(),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "transfer-otp request: {ch}");
    let challenge = Uuid::parse_str(ch["challenge_id"].as_str().unwrap()).unwrap();

    let delivery: String =
        sqlx::query_scalar("SELECT delivery_state FROM otp_challenges WHERE id=$1")
            .bind(challenge)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(delivery, "QUEUED");

    let queued: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM whatsapp_outbound_messages WHERE purpose='TRANSFER_OTP' AND state IN ('QUEUED','PAUSED')",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(queued, 1);

    // Simulate API queue runner.
    assert!(
        dr_persistence::whatsapp_outbound::run_once(&pool, &waha)
            .await
            .unwrap()
    );
    assert_eq!(MOCK_WAHA_SENDS.load(Ordering::SeqCst), 1);

    let sent: String = sqlx::query_scalar(
        "SELECT state FROM whatsapp_outbound_messages WHERE purpose='TRANSFER_OTP' LIMIT 1",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(sent, "SENT");

    let delivery: String =
        sqlx::query_scalar("SELECT delivery_state FROM otp_challenges WHERE id=$1")
            .bind(challenge)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(delivery, "SENT");

    let (s, _) = call(
        &app,
        "POST",
        &format!("/api/v1/staff-tasks/{task}/complete"),
        Some(&tok),
        &json!({
            "to_custody":"CUSTOMER",
            "otp_challenge_id": challenge,
            "otp_code":"123456"
        })
        .to_string(),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "handover with fixed test OTP");

    let custody: String = sqlx::query_scalar("SELECT custody FROM garment_units WHERE id=$1")
        .bind(unit)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(custody, "CUSTOMER");

    // Wrong code on a fresh task (manifest-bound).
    let (unit2, item2) = common::custody_fixture(&pool, "STAFF_IN_TRANSIT").await;
    let (_, t2) = call(
        &app,
        "POST",
        "/api/v1/staff-tasks",
        Some(&admin),
        &json!({"kind":"DELIVERY","unit_id":unit2,"order_item_id":item2,"assigned_to":staff})
            .to_string(),
    )
    .await;
    let task2: Uuid = t2["task_id"].as_str().unwrap().parse().unwrap();
    let (_, ch2) = call(
        &app,
        "POST",
        &format!("/api/v1/staff-tasks/{task2}/transfer-otp"),
        Some(&tok),
        &json!({"to_custody":"CUSTOMER"}).to_string(),
    )
    .await;
    let ch2_id = ch2["challenge_id"].as_str().unwrap();
    let (s, _) = call(
        &app,
        "POST",
        &format!("/api/v1/staff-tasks/{task2}/complete"),
        Some(&tok),
        &json!({"to_custody":"CUSTOMER","otp_challenge_id":ch2_id,"otp_code":"000000"}).to_string(),
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
}
