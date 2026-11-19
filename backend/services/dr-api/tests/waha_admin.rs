#![cfg(feature = "db-tests")]
mod common;
use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode, header},
    response::Response,
    routing::{get, post},
};
use common::admin_token;
use dr_api::{AppState, router};
use dr_integrations::drivers::waha::WahaClient;
use serde_json::{Value, json};
use sqlx::PgPool;
use std::sync::{
    Arc,
    atomic::{AtomicU8, Ordering},
};
use tower::ServiceExt;

/// 0 = SCAN_QR_CODE, 1 = WORKING
static MOCK_STATUS: AtomicU8 = AtomicU8::new(0);

const PNG_STUB: &[u8] = &[0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];

fn app_with_waha(pool: &PgPool) -> axum::Router {
    let mut state = AppState::for_tests(pool.clone());
    state.waha = WahaClient::from_env().map(Arc::new);
    router(state)
}

async fn mock_session() -> Response {
    let status = if MOCK_STATUS.load(Ordering::SeqCst) == 1 {
        "WORKING"
    } else {
        "SCAN_QR_CODE"
    };
    Response::builder()
        .status(200)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(json!({"status": status}).to_string()))
        .unwrap()
}

async fn mock_qr() -> Response {
    Response::builder()
        .status(200)
        .header(header::CONTENT_TYPE, "image/png")
        .body(Body::from(PNG_STUB))
        .unwrap()
}

async fn mock_ok() -> StatusCode {
    StatusCode::OK
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn waha_admin_qr_and_start(pool: PgPool) {
    MOCK_STATUS.store(0, Ordering::SeqCst);

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let mock = Router::new()
        .route("/api/sessions", post(mock_ok))
        .route("/api/sessions/outfixx-main", get(mock_session))
        .route("/api/sessions/outfixx-main/start", post(mock_ok))
        .route("/api/outfixx-main/auth/qr", get(mock_qr));
    tokio::spawn(async move {
        axum::serve(listener, mock).await.ok();
    });
    unsafe {
        std::env::set_var("WAHA_BASE_URL", format!("http://{addr}"));
        std::env::set_var("WAHA_API_KEY", "integration-test-key");
        std::env::set_var("WAHA_SESSION_NAME", "outfixx-main");
    }

    let app = app_with_waha(&pool);
    let token = admin_token(&pool, &app, "+919912349902").await;

    let status = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/admin/waha/status")
                .header("authorization", format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(status.status(), StatusCode::OK);

    let qr = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/admin/waha/qr")
                .header("authorization", format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(qr.status(), StatusCode::OK);
    assert_eq!(
        qr.headers()
            .get(header::CACHE_CONTROL)
            .and_then(|v| v.to_str().ok()),
        Some("private, no-store")
    );

    MOCK_STATUS.store(1, Ordering::SeqCst);
    let conflict = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/admin/waha/qr")
                .header("authorization", format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(conflict.status(), StatusCode::CONFLICT);

    let start = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/admin/waha/start")
                .header("authorization", format!("Bearer {token}"))
                .header("content-type", "application/json")
                .body(Body::from("{}"))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(start.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(start.into_body(), 1 << 20)
        .await
        .unwrap();
    let body: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(body["status"], "WORKING");
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn waha_admin_forbidden_without_admin(pool: PgPool) {
    let app = app_with_waha(&pool);
    let resp = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/admin/waha/status")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
}
