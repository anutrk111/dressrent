#![cfg(feature = "db-tests")]
//! PAYMENT_ADAPTER=razorpay must fail closed on every missing/disabled/
//! mismatched/undecryptable state — never fall back to a mock order —
//! and concurrent order creation must yield exactly one provider order.
//! Uses a local TCP stub via AppState.razorpay_base_url (test-only;
//! rejected by dr-config in staging/prod).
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
use std::time::Duration;
use tokio::{io::AsyncReadExt, io::AsyncWriteExt, net::TcpListener};
use tower::ServiceExt;
use uuid::Uuid;

mod common;
use common::{admin_token, checkout_for, dt, item, login_token, slot, unit};

fn state(pool: &PgPool, adapter: &str, base_url: Option<String>) -> AppState {
    let mut s = AppState::for_tests(pool.clone());
    s.payment_adapter = adapter.to_owned();
    s.razorpay_base_url = base_url;
    s
}

fn app(pool: &PgPool, adapter: &str, base_url: Option<String>) -> axum::Router {
    router(state(pool, adapter, base_url))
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

/// What the stub returns for GET /v1/payments/{id}.
#[derive(Clone)]
struct StubControl {
    payment_status: String,
    http_status: u16,
}

/// Minimal Razorpay API stub: counts hits; POST /v1/orders returns a canned
/// order id, GET /v1/payments/{id} returns the controllable payment status.
/// `delay` widens the race window for the concurrency test.
async fn fake_razorpay(
    delay: Duration,
) -> (String, Arc<AtomicUsize>, Arc<std::sync::Mutex<StubControl>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let hits = Arc::new(AtomicUsize::new(0));
    let hits2 = hits.clone();
    let control = Arc::new(std::sync::Mutex::new(StubControl {
        payment_status: "authorized".into(),
        http_status: 200,
    }));
    let control2 = control.clone();
    tokio::spawn(async move {
        while let Ok((mut sock, _)) = listener.accept().await {
            hits2.fetch_add(1, Ordering::SeqCst);
            let control = control2.clone();
            tokio::spawn(async move {
                let mut buf = vec![0u8; 16384];
                let n = sock.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                tokio::time::sleep(delay).await;
                let line = req.lines().next().unwrap_or("");
                let (code, body): (u16, Vec<u8>) = if line.contains("GET /v1/payments/") {
                    let c = control.lock().unwrap().clone();
                    (
                        c.http_status,
                        format!(
                            r#"{{"id":"pay_test_1","entity":"payment","status":"{}"}}"#,
                            c.payment_status
                        )
                        .into_bytes(),
                    )
                } else {
                    (
                        200,
                        br#"{"id":"order_rzp_test_123","entity":"order","amount":100,"currency":"INR"}"#
                            .to_vec(),
                    )
                };
                let reason = if code == 200 { "OK" } else { "ERR" };
                let resp = format!(
                    "HTTP/1.1 {code} {reason}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                    body.len()
                );
                let _ = sock.write_all(resp.as_bytes()).await;
                let _ = sock.write_all(&body).await;
            });
        }
    });
    (format!("http://{addr}"), hits, control)
}

/// Razorpay checkout signature: hex(HMAC-SHA256(key_secret, order_id|payment_id)).
fn pay_sig(key_secret: &str, order_id: &str, payment_id: &str) -> String {
    use hmac::{Hmac, Mac};
    let mut mac = <Hmac<sha2::Sha256> as Mac>::new_from_slice(key_secret.as_bytes()).unwrap();
    mac.update(format!("{order_id}|{payment_id}").as_bytes());
    mac.finalize()
        .into_bytes()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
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

async fn seed_session(pool: &PgPool, app: &axum::Router) -> (Uuid, String) {
    // Customer with a known mobile so OTP login works.
    let who: Uuid =
        sqlx::query_scalar("INSERT INTO users (mobile) VALUES ('+919900000002') RETURNING id")
            .fetch_one(pool)
            .await
            .unwrap();
    let token = login_token(app, pool, "+919900000002").await;
    let (u, d) = (unit(pool).await, slot(pool, "DELIVERY", 5).await);
    let session = checkout_for(
        pool,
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
    (session, token)
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn razorpay_adapter_matrix_fails_closed(pool: PgPool) {
    let admin_app = app(&pool, "mock", None);
    let admin = admin_token(&pool, &admin_app, "+919900000001").await;
    let (session, token) = seed_session(&pool, &admin_app).await;

    // 1. Explicit mock adapter -> existing mock behaviour.
    let mock_app = app(&pool, "mock", None);
    let (status, body) = payment_order(&mock_app, &token, session).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let po = body["provider_order_id"].as_str().unwrap_or("");
    assert!(
        po.is_empty() || po == body["payment_id"].as_str().unwrap(),
        "{body}"
    );

    // 2. razorpay selected, no config row -> hard failure, never mock.
    let rzp = app(&pool, "razorpay", None);
    let (status, body) = payment_order(&rzp, &token, session).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{body}");
    assert_eq!(body["code"], "PAYMENT_NOT_CONFIGURED", "{body}");

    // 3. razorpay selected, config present but DISABLED -> failure.
    let (status, _) = call(
        &admin_app,
        "PUT",
        "/api/v1/admin/integrations/payment",
        Some(&admin),
        RAZORPAY,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = call(
        &admin_app,
        "POST",
        "/api/v1/admin/integrations/payment/enablement",
        Some(&admin),
        r#"{"enabled":false}"#,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, body) = payment_order(&rzp, &token, session).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{body}");
    assert_eq!(body["code"], "INTEGRATION_DISABLED", "{body}");

    // 4. razorpay selected, wrong provider -> failure.
    call(
        &admin_app,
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
    let (status, body) = payment_order(&rzp, &token, session).await;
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
    let (status, body) = payment_order(&rzp, &token, session).await;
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
        &admin_app,
        "PUT",
        "/api/v1/admin/integrations/payment",
        Some(&admin),
        RAZORPAY,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    call(
        &admin_app,
        "POST",
        "/api/v1/admin/integrations/payment/enablement",
        Some(&admin),
        r#"{"enabled":true}"#,
    )
    .await;
    let (base, hits, _ctl) = fake_razorpay(Duration::ZERO).await;
    let rzp_stub = app(&pool, "razorpay", Some(base));
    let (status, body) = payment_order(&rzp_stub, &token, session).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["provider_order_id"], "order_rzp_test_123", "{body}");
    assert_eq!(hits.load(Ordering::SeqCst), 1);

    // 7. Sequential retry reuses the stored provider order.
    let (status, body) = payment_order(&rzp_stub, &token, session).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["provider_order_id"], "order_rzp_test_123", "{body}");
    assert_eq!(hits.load(Ordering::SeqCst), 1);
}

/// Two simultaneous payment-order requests for one session must produce
/// exactly one provider order; both callers get the same stored id.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn razorpay_concurrent_orders_single_provider_call(pool: PgPool) {
    let admin_app = app(&pool, "mock", None);
    let admin = admin_token(&pool, &admin_app, "+919900000011").await;
    let (session, token) = seed_session(&pool, &admin_app).await;
    // Warm the payment row via mock so both racers hit the reuse path.
    let mock_app = app(&pool, "mock", None);
    let (status, _) = payment_order(&mock_app, &token, session).await;
    assert_eq!(status, StatusCode::OK);
    // Valid enabled razorpay config.
    let (status, _) = call(
        &admin_app,
        "PUT",
        "/api/v1/admin/integrations/payment",
        Some(&admin),
        RAZORPAY,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    call(
        &admin_app,
        "POST",
        "/api/v1/admin/integrations/payment/enablement",
        Some(&admin),
        r#"{"enabled":true}"#,
    )
    .await;
    // Stub with a delay so both requests overlap inside the row lock.
    let (base, hits, _ctl) = fake_razorpay(Duration::from_millis(150)).await;
    let rzp = app(&pool, "razorpay", Some(base));
    let (r1, r2) = tokio::join!(
        payment_order(&rzp, &token, session),
        payment_order(&rzp, &token, session),
    );
    assert_eq!(r1.0, StatusCode::OK, "{:?}", r1.1);
    assert_eq!(r2.0, StatusCode::OK, "{:?}", r2.1);
    assert_eq!(r1.1["provider_order_id"], "order_rzp_test_123");
    assert_eq!(r2.1["provider_order_id"], "order_rzp_test_123");
    assert_eq!(
        hits.load(Ordering::SeqCst),
        1,
        "concurrent requests must create exactly one provider order"
    );
    // Stored value agrees.
    let stored: Option<String> = sqlx::query_scalar(
        "SELECT provider_order_id FROM payments p JOIN checkout_sessions cs ON cs.id=p.checkout_session_id WHERE cs.id=$1",
    )
    .bind(session)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(stored.as_deref(), Some("order_rzp_test_123"));
}

/// If the existing-order lookup/claim fails, the request must fail before
/// any provider call is made — never treated as "no existing order".
#[sqlx::test(migrations = "../../../db/migrations")]
async fn razorpay_claim_failure_never_calls_provider(pool: PgPool) {
    let admin_app = app(&pool, "mock", None);
    let admin = admin_token(&pool, &admin_app, "+919900000012").await;
    let (session, token) = seed_session(&pool, &admin_app).await;
    // Payment row exists (mock placeholder) so create_payment_order takes
    // the existing-row path — no payments UPDATE before our claim.
    let mock_app = app(&pool, "mock", None);
    let (status, _) = payment_order(&mock_app, &token, session).await;
    assert_eq!(status, StatusCode::OK);
    // Valid enabled razorpay config + stub.
    let (status, _) = call(
        &admin_app,
        "PUT",
        "/api/v1/admin/integrations/payment",
        Some(&admin),
        RAZORPAY,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    call(
        &admin_app,
        "POST",
        "/api/v1/admin/integrations/payment/enablement",
        Some(&admin),
        r#"{"enabled":true}"#,
    )
    .await;
    let (base, hits, _ctl) = fake_razorpay(Duration::ZERO).await;
    let rzp = app(&pool, "razorpay", Some(base));
    // Break the claim SELECT: provider_order_id column missing.
    sqlx::query("ALTER TABLE payments RENAME COLUMN provider_order_id TO provider_order_id_bak")
        .execute(&pool)
        .await
        .unwrap();
    let (status, body) = payment_order(&rzp, &token, session).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{body}");
    assert_eq!(
        hits.load(Ordering::SeqCst),
        0,
        "claim failure must precede provider call"
    );
    sqlx::query("ALTER TABLE payments RENAME COLUMN provider_order_id_bak TO provider_order_id")
        .execute(&pool)
        .await
        .unwrap();
}

/// payment-verify contract: signature_valid / payment_status / captured are
/// separate signals — authorized is signature-valid but NOT captured, and
/// the callback never marks the payment paid.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn razorpay_verify_response_contract(pool: PgPool) {
    let admin_app = app(&pool, "mock", None);
    let admin = admin_token(&pool, &admin_app, "+919900000013").await;
    let (session, token) = seed_session(&pool, &admin_app).await;
    // Valid enabled razorpay config + stub; create a real provider order.
    let (status, _) = call(
        &admin_app,
        "PUT",
        "/api/v1/admin/integrations/payment",
        Some(&admin),
        RAZORPAY,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    call(
        &admin_app,
        "POST",
        "/api/v1/admin/integrations/payment/enablement",
        Some(&admin),
        r#"{"enabled":true}"#,
    )
    .await;
    let (base, _hits, ctl) = fake_razorpay(Duration::ZERO).await;
    let rzp = app(&pool, "razorpay", Some(base));
    let (status, body) = payment_order(&rzp, &token, session).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["provider_order_id"], "order_rzp_test_123");

    let verify = |sig: &str| {
        let app = rzp.clone();
        let token = token.clone();
        let sig = sig.to_owned();
        async move {
            call(
                &app,
                "POST",
                &format!("/api/v1/checkout-sessions/{session}/payment-verify"),
                Some(&token),
                &json!({"payment_id":"pay_test_1","signature":sig}).to_string(),
            )
            .await
        }
    };
    let good_sig = pay_sig("fake-key-secret-value", "order_rzp_test_123", "pay_test_1");

    // 1. authorized -> signature valid, NOT captured.
    ctl.lock().unwrap().payment_status = "authorized".into();
    let (status, body) = verify(&good_sig).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["signature_valid"], true, "{body}");
    assert_eq!(body["payment_status"], "authorized", "{body}");
    assert_eq!(body["captured"], false, "{body}");

    // 2. captured -> captured=true.
    ctl.lock().unwrap().payment_status = "captured".into();
    let (status, body) = verify(&good_sig).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["signature_valid"], true, "{body}");
    assert_eq!(body["captured"], true, "{body}");

    // 3. failed -> signature valid, captured=false.
    ctl.lock().unwrap().payment_status = "failed".into();
    let (status, body) = verify(&good_sig).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["signature_valid"], true, "{body}");
    assert_eq!(body["payment_status"], "failed", "{body}");
    assert_eq!(body["captured"], false, "{body}");

    // 4. invalid signature -> not signature-valid.
    ctl.lock().unwrap().payment_status = "captured".into();
    let (status, body) = verify("deadbeef").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["signature_valid"], false, "{body}");
    assert_eq!(body["payment_status"], "bad_signature", "{body}");
    assert_eq!(body["captured"], false, "{body}");

    // 5. provider lookup failure -> non-success error, never a result.
    ctl.lock().unwrap().http_status = 500;
    let (status, _) = verify(&good_sig).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    ctl.lock().unwrap().http_status = 200;

    // 6. No callback path marks the payment paid: provider_payment_id and
    // state must be untouched by every verify call above.
    let (provider_payment_id, state_col): (Option<String>, String) = sqlx::query_as(
        "SELECT provider_payment_id, p.state FROM payments p JOIN checkout_sessions cs ON cs.id=p.checkout_session_id WHERE cs.id=$1",
    )
    .bind(session)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(provider_payment_id.is_none() || provider_payment_id.as_deref() == Some(""));
    assert_ne!(state_col, "CAPTURED");
    assert_ne!(state_col, "PAID");
}
