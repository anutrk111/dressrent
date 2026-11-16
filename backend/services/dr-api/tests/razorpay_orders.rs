#![cfg(feature = "db-tests")]
//! PAYMENT_ADAPTER=razorpay must fail closed on every missing/disabled/
//! mismatched/undecryptable state — never fall back to a mock order.
//! Uses a local TCP stub for the Razorpay API (RAZORPAY_BASE_URL is a
//! test-only override rejected by dr-config in staging/prod).
use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use dr_api::{AppState, router};
use serde_json::{Value, json};
use sqlx::PgPool;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use tokio::{io::AsyncReadExt, io::AsyncWriteExt, net::TcpListener};
use tower::ServiceExt;
use uuid::Uuid;

mod common;
use common::{admin_token, checkout_for, dt, item, login_token, slot, unit, user};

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

const RAZORPAY: &str = r#"{"provider":"razorpay","environment":"SANDBOX","settings":{},"secrets":{"key_id":"rzp_test_abcdefghij","key_secret":"fake-key-secret-value","webhook_secret":"fake-webhook-secret"}}"#;

/// Minimal Razorpay API stub: counts hits, returns a canned order id.
async fn fake_razorpay() -> (String, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let hits = Arc::new(AtomicUsize::new(0));
    let hits2 = hits.clone();
    tokio::spawn(async move {
        while let Ok((mut sock, _)) = listener.accept().await {
            hits2.fetch_add(1, Ordering::SeqCst);
            tokio::spawn(async move {
                let mut buf = vec![0u8; 8192];
                let _ = sock.read(&mut buf).await;
                let body = br#"{"id":"order_rzp_test_123","entity":"order","amount":100,"currency":"INR"}"#;
                let resp = format!(
                    "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                    body.len()
                );
                let _ = sock.write_all(resp.as_bytes()).await;
                let _ = sock.write_all(body).await;
            });
        }
    });
    (format!("http://{addr}"), hits)
}

async fn payment_order(app: &axum::Router, tok: &str, session: Uuid) -> (StatusCode, Value) {
    call(
        app,
        "POST",
        &format!("/api/v1/checkout-sessions/{session}/payment-orders"),
        Some(tok),
        "{}",
    )
    .await
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn razorpay_adapter_matrix_fails_closed(pool: PgPool) {
    // Env is process-global: walk the whole matrix in this one test.
    unsafe {
        std::env::set_var("PAYMENT_ADAPTER", "mock");
    }
    let app = app(&pool);
    let admin = admin_token(&pool, &app, "+919900000001").await;
    // Customer with a known mobile so OTP login works.
    let who: Uuid =
        sqlx::query_scalar("INSERT INTO users (mobile) VALUES ('+919900000002') RETURNING id")
            .fetch_one(&pool)
            .await
            .unwrap();
    let token = login_token(&app, &pool, "+919900000002").await;
    let (u, d) = (unit(&pool).await, slot(&pool, "DELIVERY", 5).await);
    let session = checkout_for(
        &pool,
        who,
        &[item(
            u,
            &dt("2026-11-10"),
            &dt("2026-11-12"),
            Some((d, "h")),
            None,
        )],
    )
    .await
    .unwrap();

    // 1. Explicit mock adapter -> existing mock behaviour.
    let (status, body) = payment_order(&app, &token, session).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    // Mock flow: no real provider order — id is absent/null or the
    // internal payment placeholder, never a provider order id.
    let po = body["provider_order_id"].as_str().unwrap_or("");
    assert!(
        po.is_empty() || po == body["payment_id"].as_str().unwrap(),
        "{body}"
    );

    // 2. razorpay selected, no config row -> hard failure, never mock.
    unsafe { std::env::set_var("PAYMENT_ADAPTER", "razorpay") };
    let (status, body) = payment_order(&app, &token, session).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{body}");
    assert_eq!(body["code"], "PAYMENT_NOT_CONFIGURED", "{body}");

    // 3. razorpay selected, config present but DISABLED -> failure.
    let (status, _) = call(
        &app,
        "PUT",
        "/api/v1/admin/integrations/payment",
        Some(&admin),
        RAZORPAY,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = call(
        &app,
        "POST",
        "/api/v1/admin/integrations/payment/enablement",
        Some(&admin),
        r#"{"enabled":false}"#,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, body) = payment_order(&app, &token, session).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{body}");
    assert_eq!(body["code"], "INTEGRATION_DISABLED", "{body}");

    // 4. razorpay selected, wrong provider -> failure.
    call(
        &app,
        "POST",
        "/api/v1/admin/integrations/payment/enablement",
        Some(&admin),
        r#"{"enabled":true}"#,
    )
    .await;
    sqlx::query("UPDATE integration_configs SET provider='other' WHERE category='PAYMENT'")
        .execute(&pool)
        .await
        .unwrap();
    let (status, body) = payment_order(&app, &token, session).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{body}");
    assert_eq!(body["code"], "PAYMENT_PROVIDER_MISMATCH", "{body}");
    sqlx::query("UPDATE integration_configs SET provider='razorpay' WHERE category='PAYMENT'")
        .execute(&pool)
        .await
        .unwrap();

    // 5. Undecryptable secrets -> failure, never mock.
    sqlx::query("UPDATE integration_configs SET secret_nonce='AAAA' WHERE category='PAYMENT'")
        .execute(&pool)
        .await
        .unwrap();
    let (status, body) = payment_order(&app, &token, session).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{body}");
    assert_eq!(body["code"], "INTEGRATION_SECRET_UNREADABLE", "{body}");

    // 6. Fresh valid config + stub transport -> real provider order path.
    // (DELETE first: PUT merges secrets and cannot decrypt the corrupted
    // nonce from step 5.)
    sqlx::query("DELETE FROM integration_configs WHERE category='PAYMENT'")
        .execute(&pool)
        .await
        .unwrap();
    let (status, _) = call(
        &app,
        "PUT",
        "/api/v1/admin/integrations/payment",
        Some(&admin),
        RAZORPAY,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    call(
        &app,
        "POST",
        "/api/v1/admin/integrations/payment/enablement",
        Some(&admin),
        r#"{"enabled":true}"#,
    )
    .await;
    let (base, hits) = fake_razorpay().await;
    unsafe { std::env::set_var("RAZORPAY_BASE_URL", &base) };
    let (status, body) = payment_order(&app, &token, session).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["provider_order_id"], "order_rzp_test_123", "{body}");
    assert_eq!(hits.load(Ordering::SeqCst), 1);

    // 7. Retry reuses the stored provider order — no second provider call.
    let (status, body) = payment_order(&app, &token, session).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["provider_order_id"], "order_rzp_test_123", "{body}");
    assert_eq!(
        hits.load(Ordering::SeqCst),
        1,
        "retry must not create a second provider order"
    );
}
