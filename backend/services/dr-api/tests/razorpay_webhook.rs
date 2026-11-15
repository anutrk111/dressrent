//! Razorpay webhook endpoint: raw-body signature verification + inbox.
#![cfg(feature = "db-tests")]
mod common;
use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use common::admin_token;
use dr_api::{AppState, router};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

fn app(pool: &PgPool) -> axum::Router {
    router(AppState::for_tests(pool.clone()))
}

async fn post_raw(app: &axum::Router, uri: &str, sig: Option<&str>, body: &str) -> StatusCode {
    let mut r = Request::builder().method("POST").uri(uri);
    if let Some(s) = sig {
        r = r.header("x-razorpay-signature", s);
    }
    app.clone()
        .oneshot(
            r.header("content-type", "application/json")
                .body(Body::from(body.to_owned()))
                .unwrap(),
        )
        .await
        .unwrap()
        .status()
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn razorpay_webhook_signature_gate(pool: PgPool) {
    let app = app(&pool);
    let tok = admin_token(
        &pool,
        &app,
        &format!(
            "+9197{:08}",
            (Uuid::new_v4().as_u128() % 100_000_000) as u64
        ),
    )
    .await;
    // No config -> 503 WEBHOOK_NOT_CONFIGURED
    assert_eq!(
        post_raw(
            &app,
            "/api/v1/integrations/payments/razorpay/webhook",
            Some("aa"),
            "{}"
        )
        .await,
        StatusCode::SERVICE_UNAVAILABLE
    );
    // Configure razorpay payment integration with a webhook secret.
    let put = Request::builder().method("PUT")
        .uri("/api/v1/admin/integrations/payment")
        .header("authorization", format!("Bearer {tok}"))
        .header("content-type", "application/json")
        .body(Body::from(r#"{"provider":"razorpay","environment":"SANDBOX","settings":{},"secrets":{"key_id":"rzp_test_abcdefghij","key_secret":"fake-key-secret-value","webhook_secret":"fake-webhook-secret"}}"#)).unwrap();
    let resp = app.clone().oneshot(put).await.unwrap();
    let st = resp.status();
    let bytes = axum::body::to_bytes(resp.into_body(), 1 << 20)
        .await
        .unwrap();
    assert_eq!(st, StatusCode::OK, "{}", String::from_utf8_lossy(&bytes));
    // Bad signature -> 401
    assert_eq!(
        post_raw(
            &app,
            "/api/v1/integrations/payments/razorpay/webhook",
            Some("deadbeef"),
            "{}"
        )
        .await,
        StatusCode::UNAUTHORIZED
    );
    // Missing signature -> 401
    assert_eq!(
        post_raw(
            &app,
            "/api/v1/integrations/payments/razorpay/webhook",
            None,
            "{}"
        )
        .await,
        StatusCode::UNAUTHORIZED
    );
    // Valid signature over exact raw body -> accepted into inbox
    let body = r#"{"event":"payment.captured","payload":{"payment":{"entity":{"id":"pay_1"}}}}"#;
    let sig = dr_persistence::crypto::to_hex(&dr_persistence::crypto::hmac_sha256(
        b"fake-webhook-secret",
        body.as_bytes(),
    ));
    assert_eq!(
        post_raw(
            &app,
            "/api/v1/integrations/payments/razorpay/webhook",
            Some(&sig),
            body
        )
        .await,
        StatusCode::OK
    );
    // Same event again -> duplicate-safe 200
    assert_eq!(
        post_raw(
            &app,
            "/api/v1/integrations/payments/razorpay/webhook",
            Some(&sig),
            body
        )
        .await,
        StatusCode::OK
    );
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn payment_verify_callback_scoped(pool: PgPool) {
    let app = app(&pool);
    let tok = admin_token(
        &pool,
        &app,
        &format!(
            "+9196{:08}",
            (Uuid::new_v4().as_u128() % 100_000_000) as u64
        ),
    )
    .await;
    // Random session (no payment row) -> verified=false, not_applicable.
    // Uses admin token; owner check yields no row -> safe default.
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!(
                    "/api/v1/checkout-sessions/{}/payment-verify",
                    Uuid::new_v4()
                ))
                .header("authorization", format!("Bearer {tok}"))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"payment_id":"pay_x","signature":"aa"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(resp.into_body(), 1 << 20)
        .await
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(v["verified"], false);
}
