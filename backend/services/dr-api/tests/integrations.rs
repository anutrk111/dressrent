//! Integrations admin surface: permission gating, secret handling, validation,
//! probes, enablement and audit — against a real PostgreSQL database.
#![cfg(feature = "db-tests")]
mod common;
use async_trait::async_trait;
use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use common::{admin_token, login_token, user};
use dr_api::{AppState, integrations::IntegrationsRuntime, router};
use dr_integrations::probe::{ProbeRequest, ProbeResponse, Transport, TransportError};
use serde_json::{Value, json};
use sqlx::PgPool;
use std::sync::Mutex;
use tower::ServiceExt;
use uuid::Uuid;

fn app(pool: &PgPool) -> axum::Router {
    router(AppState::for_tests(pool.clone()))
}
fn app_with(
    pool: &PgPool,
    transport: std::sync::Arc<dyn Transport>,
    release_env: bool,
) -> axum::Router {
    router(AppState::for_tests_with(
        pool.clone(),
        transport,
        release_env,
    ))
}
fn app_no_keyring(pool: &PgPool) -> axum::Router {
    let mut state = AppState::for_tests(pool.clone());
    state.integrations = IntegrationsRuntime::for_tests_no_keyring();
    router(state)
}

async fn call(
    app: &axum::Router,
    method: &str,
    uri: &str,
    token: Option<&str>,
    body: &str,
) -> (StatusCode, Value, String) {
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
    let raw = String::from_utf8_lossy(&bytes).to_string();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(json!({})),
        raw,
    )
}

async fn admin(app: &axum::Router, pool: &PgPool) -> String {
    admin_token(
        pool,
        app,
        &format!(
            "+9198{:08}",
            (Uuid::new_v4().as_u128() % 100_000_000) as u64
        ),
    )
    .await
}

const RAZORPAY: &str = r#"{"provider":"razorpay","environment":"SANDBOX","settings":{},"secrets":{"key_id":"rzp_test_abcdefghij","key_secret":"fake-key-secret-value","webhook_secret":"fake-webhook-secret"}}"#;

async fn create_razorpay(app: &axum::Router, tok: &str) -> (StatusCode, Value, String) {
    call(
        app,
        "PUT",
        "/api/v1/admin/integrations/payment",
        Some(tok),
        RAZORPAY,
    )
    .await
}

#[derive(Default)]
struct RecordingTransport {
    requests: Mutex<Vec<ProbeRequest>>,
    statuses: Mutex<Vec<Result<u16, TransportError>>>,
}
impl RecordingTransport {
    fn statuses(codes: &[u16]) -> std::sync::Arc<Self> {
        std::sync::Arc::new(Self {
            requests: Mutex::new(vec![]),
            statuses: Mutex::new(codes.iter().map(|c| Ok(*c)).collect()),
        })
    }
    fn sent(&self) -> Vec<ProbeRequest> {
        self.requests.lock().unwrap().clone()
    }
}
#[async_trait]
impl Transport for RecordingTransport {
    async fn send(&self, req: ProbeRequest) -> Result<ProbeResponse, TransportError> {
        self.requests.lock().unwrap().push(req);
        match self.statuses.lock().unwrap().pop() {
            Some(Ok(status)) => Ok(ProbeResponse { status }),
            Some(Err(e)) => Err(e),
            None => Ok(ProbeResponse { status: 500 }),
        }
    }
}

async fn audit_for(pool: &PgPool, aggregate: Uuid, event: &str) -> Vec<Value> {
    sqlx::query_scalar("SELECT payload FROM audit_events WHERE aggregate_id=$1 AND event_type=$2")
        .bind(aggregate)
        .bind(event)
        .fetch_all(pool)
        .await
        .unwrap()
}
async fn config_row(pool: &PgPool, category: &str) -> Option<(Uuid, Vec<u8>, Vec<u8>, String)> {
    sqlx::query_as(
        "SELECT id,secret_ciphertext,secret_nonce,key_id FROM integration_configs WHERE category=$1",
    )
    .bind(category)
    .fetch_optional(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn it_permissions_on_all_endpoints(pool: PgPool) {
    let app = app(&pool);
    let tok = admin(&app, &pool).await;
    let non_admin = user(&pool).await;
    let non_admin_tok = {
        let mobile = format!(
            "+9177{:08}",
            (Uuid::new_v4().as_u128() % 100_000_000) as u64
        );
        sqlx::query("UPDATE users SET mobile=$1 WHERE id=$2")
            .bind(&mobile)
            .bind(non_admin)
            .execute(&pool)
            .await
            .unwrap();
        login_token(&app, &pool, &mobile).await
    };
    // A FIELD_STAFF-bound user must still be denied.
    let staff = user(&pool).await;
    let staff_mobile = format!(
        "+9176{:08}",
        (Uuid::new_v4().as_u128() % 100_000_000) as u64
    );
    sqlx::query("UPDATE users SET mobile=$1 WHERE id=$2")
        .bind(&staff_mobile)
        .bind(staff)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO role_bindings (user_id,role_key) VALUES ($1,'FIELD_STAFF')")
        .bind(staff)
        .execute(&pool)
        .await
        .unwrap();
    let staff_tok = login_token(&app, &pool, &staff_mobile).await;

    let endpoints = [
        ("GET", "/api/v1/admin/integrations", "{}"),
        ("GET", "/api/v1/admin/integrations/payment", "{}"),
        ("PUT", "/api/v1/admin/integrations/payment", RAZORPAY),
        ("DELETE", "/api/v1/admin/integrations/payment", "{}"),
        ("POST", "/api/v1/admin/integrations/payment/test", "{}"),
        (
            "POST",
            "/api/v1/admin/integrations/payment/enablement",
            r#"{"enabled":false}"#,
        ),
    ];
    for (method, uri, body) in endpoints {
        let (s, _, _) = call(&app, method, uri, None, body).await;
        assert_eq!(
            s,
            StatusCode::UNAUTHORIZED,
            "{method} {uri} unauthenticated"
        );
        for denied in [&non_admin_tok, &staff_tok] {
            let (s, _, _) = call(&app, method, uri, Some(denied), body).await;
            assert_eq!(s, StatusCode::FORBIDDEN, "{method} {uri} non-admin");
        }
        let (s, _, _) = call(&app, method, uri, Some(&tok), body).await;
        assert_ne!(s, StatusCode::FORBIDDEN, "{method} {uri} admin");
        assert_ne!(s, StatusCode::UNAUTHORIZED, "{method} {uri} admin");
    }
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn it_create_masks_and_encrypts_secrets(pool: PgPool) {
    let app = app(&pool);
    let tok = admin(&app, &pool).await;
    let (s, body, raw) = create_razorpay(&app, &tok).await;
    assert_eq!(s, StatusCode::OK, "{raw}");
    // The response contains no submitted secret or identifier value.
    for secret in [
        "fake-key-secret-value",
        "fake-webhook-secret",
        "rzp_test_abcdefghij",
    ] {
        assert!(!raw.contains(secret), "leaked {secret}");
    }
    let secrets = body["integration"]["secrets"].as_array().unwrap();
    let key_id = secrets.iter().find(|s| s["key"] == "key_id").unwrap();
    assert_eq!(key_id["present"], true);
    assert!(key_id["masked"].as_str().unwrap().starts_with("rzp_test_…"));
    let key_secret = secrets.iter().find(|s| s["key"] == "key_secret").unwrap();
    assert_eq!(key_secret["masked"], "••••••••");
    // Stored ciphertext does not contain plaintext.
    let (id, ct, nonce, key) = config_row(&pool, "PAYMENT").await.unwrap();
    let haystack = String::from_utf8_lossy(&ct).to_string();
    for secret in [
        "fake-key-secret-value",
        "rzp_test_abcdefghij",
        "fake-webhook-secret",
    ] {
        assert!(!haystack.contains(secret));
    }
    // But it decrypts under the test keyring.
    let keyring = dr_api::integrations::test_keyring();
    let plain = keyring
        .open_map(
            Some(&key),
            Some(&nonce),
            Some(&ct),
            &dr_integrations::secret_box::aad("PAYMENT", "razorpay", "SANDBOX"),
        )
        .unwrap();
    assert_eq!(plain["key_id"], "rzp_test_abcdefghij");
    assert_eq!(plain["key_secret"], "fake-key-secret-value");
    let _ = id;
    // GET list and detail also leak nothing.
    for uri in [
        "/api/v1/admin/integrations",
        "/api/v1/admin/integrations/payment",
    ] {
        let (s, body, raw) = call(&app, "GET", uri, Some(&tok), "{}").await;
        assert_eq!(s, StatusCode::OK);
        for secret in [
            "fake-key-secret-value",
            "fake-webhook-secret",
            "rzp_test_abcdefghij",
        ] {
            assert!(!raw.contains(secret), "{uri} leaked");
        }
        let _ = body;
    }
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn it_update_merges_secrets_and_bumps_revision(pool: PgPool) {
    let app = app(&pool);
    let tok = admin(&app, &pool).await;
    let (s, body, _) = create_razorpay(&app, &tok).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(body["integration"]["revision"], 1);
    let keyring = dr_api::integrations::test_keyring();
    async fn decrypt(
        pool: &PgPool,
        keyring: &dr_integrations::secret_box::Keyring,
    ) -> std::collections::BTreeMap<String, String> {
        let (_, ct, nonce, key) = config_row(pool, "PAYMENT").await.unwrap();
        keyring
            .open_map(
                Some(&key),
                Some(&nonce),
                Some(&ct),
                &dr_integrations::secret_box::aad("PAYMENT", "razorpay", "SANDBOX"),
            )
            .unwrap()
    }
    // Settings-only update keeps secrets.
    let (s, body, _) = call(
        &app,
        "PUT",
        "/api/v1/admin/integrations/payment",
        Some(&tok),
        r#"{"provider":"razorpay","environment":"SANDBOX","settings":{},"secrets":{}}"#,
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(body["integration"]["revision"], 2);
    let secrets = decrypt(&pool, &keyring).await;
    assert_eq!(secrets["key_id"], "rzp_test_abcdefghij");
    // Replace one secret; remove optional webhook_secret with null.
    let (s, _, _) = call(
        &app,
        "PUT",
        "/api/v1/admin/integrations/payment",
        Some(&tok),
        r#"{"provider":"razorpay","environment":"SANDBOX","secrets":{"key_secret":"fake-new-secret","webhook_secret":null}}"#,
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    let secrets = decrypt(&pool, &keyring).await;
    assert_eq!(secrets["key_secret"], "fake-new-secret");
    assert!(!secrets.contains_key("webhook_secret"));
    // Removing a required secret fails validation.
    let (s, body, _) = call(
        &app,
        "PUT",
        "/api/v1/admin/integrations/payment",
        Some(&tok),
        r#"{"provider":"razorpay","environment":"SANDBOX","secrets":{"key_secret":null}}"#,
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["fields"]["secrets.key_secret"], "REQUIRED");
    // Switching environment drops stored secrets: resubmit nothing → REQUIRED.
    let (s, body, _) = call(
        &app,
        "PUT",
        "/api/v1/admin/integrations/payment",
        Some(&tok),
        r#"{"provider":"razorpay","environment":"LIVE"}"#,
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["fields"]["secrets.key_id"], "REQUIRED");
    // A SANDBOX key in LIVE fails the prefix check.
    let (s, body, _) = call(
        &app,
        "PUT",
        "/api/v1/admin/integrations/payment",
        Some(&tok),
        r#"{"provider":"razorpay","environment":"LIVE","secrets":{"key_id":"rzp_test_abcdefghij","key_secret":"x"}}"#,
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["fields"]["secrets.key_id"], "PREFIX_MISMATCH");
    // Provider change works (other category provider for the same category is
    // validated against the catalog).
    let (s, body, raw) = call(
        &app,
        "PUT",
        "/api/v1/admin/integrations/payment",
        Some(&tok),
        r#"{"provider":"mock","environment":"DEVELOPMENT"}"#,
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{raw}");
    assert_eq!(body["integration"]["mode"], "MOCK");
    // Stale expected_revision conflicts.
    let (s, _, _) = call(
        &app,
        "PUT",
        "/api/v1/admin/integrations/payment",
        Some(&tok),
        r#"{"provider":"mock","environment":"DEVELOPMENT","expected_revision":1}"#,
    )
    .await;
    assert_eq!(s, StatusCode::CONFLICT);
    let (s, _, _) = call(
        &app,
        "PUT",
        "/api/v1/admin/integrations/payment",
        Some(&tok),
        r#"{"provider":"mock","environment":"DEVELOPMENT","expected_revision":5}"#,
    )
    .await;
    assert_eq!(s, StatusCode::CONFLICT);
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn it_delete_returns_not_configured_view(pool: PgPool) {
    let app = app(&pool);
    let tok = admin(&app, &pool).await;
    assert_eq!(create_razorpay(&app, &tok).await.0, StatusCode::OK);
    let (s, body, _) = call(
        &app,
        "DELETE",
        "/api/v1/admin/integrations/payment",
        Some(&tok),
        "{}",
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(body["integration"]["status"], "NOT_CONFIGURED");
    assert_eq!(body["integration"]["mode"], "NONE");
    assert!(config_row(&pool, "PAYMENT").await.is_none());
    let (s, body, _) = call(
        &app,
        "DELETE",
        "/api/v1/admin/integrations/payment",
        Some(&tok),
        "{}",
    )
    .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    assert_eq!(body["code"], "NOT_CONFIGURED");
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn it_validation_and_error_bodies(pool: PgPool) {
    let app = app(&pool);
    let tok = admin(&app, &pool).await;
    // Unknown category.
    let (s, body, _) = call(
        &app,
        "GET",
        "/api/v1/admin/integrations/bogus",
        Some(&tok),
        "{}",
    )
    .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    assert_eq!(body["code"], "UNKNOWN_CATEGORY");
    // Unsupported provider and environment.
    let (s, body, _) = call(
        &app,
        "PUT",
        "/api/v1/admin/integrations/payment",
        Some(&tok),
        r#"{"provider":"stripe","environment":"SANDBOX"}"#,
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["fields"]["provider"], "UNSUPPORTED_PROVIDER");
    let (s, body, _) = call(
        &app,
        "PUT",
        "/api/v1/admin/integrations/payment",
        Some(&tok),
        r#"{"provider":"razorpay","environment":"DEVELOPMENT","secrets":{"key_id":"rzp_test_abcdefghij","key_secret":"x"}}"#,
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["fields"]["environment"], "UNSUPPORTED_ENVIRONMENT");
    // http endpoint in SANDBOX storage → HTTPS_REQUIRED.
    let (s, body, _) = call(
        &app,
        "PUT",
        "/api/v1/admin/integrations/storage",
        Some(&tok),
        r#"{"provider":"s3_compatible","environment":"SANDBOX","settings":{"endpoint":"http://127.0.0.1:59000","region":"us-east-1","private_bucket":"private","catalog_bucket":"catalog"},"secrets":{"access_key_id":"dev_minio","secret_access_key":"fake"}}"#,
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["fields"]["settings.endpoint"], "HTTPS_REQUIRED");
    // Unknown field.
    let (s, body, _) = call(
        &app,
        "PUT",
        "/api/v1/admin/integrations/payment",
        Some(&tok),
        r#"{"provider":"razorpay","environment":"SANDBOX","settings":{"extra":"x"},"secrets":{"key_id":"rzp_test_abcdefghij","key_secret":"x"}}"#,
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["fields"]["settings.extra"], "UNKNOWN_FIELD");
    // Error bodies never contain submitted secret values.
    let (s, _, raw) = call(
        &app,
        "PUT",
        "/api/v1/admin/integrations/payment",
        Some(&tok),
        r#"{"provider":"razorpay","environment":"LIVE","secrets":{"key_id":"rzp_test_UNIQUE9","key_secret":"UNIQUE9SECRET"}}"#,
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(!raw.contains("rzp_test_UNIQUE9") && !raw.contains("UNIQUE9SECRET"));
    // Malformed JSON → 400 without echoing input.
    let (s, body, raw) = call(
        &app,
        "PUT",
        "/api/v1/admin/integrations/payment",
        Some(&tok),
        r#"{"provider":"razorpay","environment":"SANDBOX","secrets":{"key_secret":"LEAKME""#,
    )
    .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], "INVALID_JSON");
    assert!(!raw.contains("LEAKME"));
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn it_audit_rows_and_atomicity(pool: PgPool) {
    let app = app(&pool);
    let tok = admin(&app, &pool).await;
    let (s, _, _) = create_razorpay(&app, &tok).await;
    assert_eq!(s, StatusCode::OK);
    let (id, _, _, _) = config_row(&pool, "PAYMENT").await.unwrap();
    let creates = audit_for(&pool, id, "integrations.create").await;
    assert_eq!(creates.len(), 1);
    let payload = creates[0].to_string();
    for secret in [
        "fake-key-secret-value",
        "fake-webhook-secret",
        "rzp_test_abcdefghij",
    ] {
        assert!(!payload.contains(secret));
    }
    assert_eq!(creates[0]["category"], "PAYMENT");
    assert_eq!(creates[0]["revision"], 1);
    // Update audit.
    call(
        &app,
        "PUT",
        "/api/v1/admin/integrations/payment",
        Some(&tok),
        r#"{"provider":"razorpay","environment":"SANDBOX","secrets":{"key_secret":"fake-newer-secret"}}"#,
    )
    .await;
    let updates = audit_for(&pool, id, "integrations.update").await;
    assert_eq!(updates.len(), 1);
    assert_eq!(updates[0]["secrets_replaced"], json!(["key_secret"]));
    assert!(!updates[0].to_string().contains("fake-newer-secret"));
    // Atomicity: a failing audit insert rolls back the whole write.
    common::inject_fault(
        &pool,
        "audit_int",
        "audit_events",
        "INSERT",
        "WHEN (NEW.event_type LIKE 'integrations.%')",
    )
    .await;
    let (s, _, _) = call(
        &app,
        "PUT",
        "/api/v1/admin/integrations/payment",
        Some(&tok),
        r#"{"provider":"razorpay","environment":"SANDBOX","secrets":{"key_secret":"another"}}"#,
    )
    .await;
    assert_eq!(s, StatusCode::SERVICE_UNAVAILABLE);
    let rev: i64 =
        sqlx::query_scalar("SELECT revision FROM integration_configs WHERE category='PAYMENT'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(rev, 2, "failed write must not bump revision");
    common::clear_fault(&pool, "audit_int", "audit_events").await;
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn it_test_endpoint_records_outcome_without_side_effects(pool: PgPool) {
    let transport = RecordingTransport::statuses(&[200]);
    let recorder = transport.clone();
    let app = app_with(&pool, transport, false);
    let tok = admin(&app, &pool).await;
    assert_eq!(create_razorpay(&app, &tok).await.0, StatusCode::OK);
    let count = |table: &str| {
        let pool = pool.clone();
        let table = table.to_owned();
        async move { common::count(&pool, &format!("SELECT count(*) FROM {table}")).await }
    };
    let before = [
        count("payments").await,
        count("refund_requests").await,
        count("payouts").await,
        count("notification_queue").await,
        count("outbox_events").await,
    ];
    let (s, body, raw) = call(
        &app,
        "POST",
        "/api/v1/admin/integrations/payment/test",
        Some(&tok),
        "{}",
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{raw}");
    // Probe success = CONNECTION_VERIFIED only — never VERIFIED, and it
    // must NOT set verified_revision (real flow verification required).
    assert_eq!(body["test"]["code"], "VERIFIED");
    assert_eq!(body["test"]["verified"], true);
    assert_eq!(body["integration"]["status"], "CONNECTION_VERIFIED");
    // Probe-only verification must NOT set verified_revision.
    assert!(body["integration"]["verified_revision"].is_null());
    let sent = recorder.sent();
    assert_eq!(sent.len(), 1);
    assert!(matches!(
        sent[0].method,
        dr_integrations::probe::ProbeMethod::Get | dr_integrations::probe::ProbeMethod::Head
    ));
    assert!(sent[0].url.starts_with("https://api.razorpay.com/"));
    assert!(!raw.contains("fake-key-secret-value") && !raw.contains("rzp_test_abcdefghij"));
    let after = [
        count("payments").await,
        count("refund_requests").await,
        count("payouts").await,
        count("notification_queue").await,
        count("outbox_events").await,
    ];
    assert_eq!(
        before, after,
        "probe must not write financial/notification rows"
    );
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn it_test_401_maps_auth_rejected_sanitized(pool: PgPool) {
    let app = app_with(&pool, RecordingTransport::statuses(&[401]), false);
    let tok = admin(&app, &pool).await;
    assert_eq!(create_razorpay(&app, &tok).await.0, StatusCode::OK);
    let (s, body, raw) = call(
        &app,
        "POST",
        "/api/v1/admin/integrations/payment/test",
        Some(&tok),
        "{}",
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(body["test"]["code"], "AUTH_REJECTED");
    assert_eq!(body["integration"]["status"], "ERROR");
    assert!(!raw.contains("fake-key-secret-value") && !raw.contains("rzp_test_abcdefghij"));
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn it_mock_and_other_never_verify(pool: PgPool) {
    let transport = RecordingTransport::statuses(&[200]);
    let recorder = transport.clone();
    let app = app_with(&pool, transport, false);
    let tok = admin(&app, &pool).await;
    let (s, _, raw) = call(
        &app,
        "PUT",
        "/api/v1/admin/integrations/payment",
        Some(&tok),
        r#"{"provider":"mock","environment":"DEVELOPMENT"}"#,
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{raw}");
    let (s, body, _) = call(
        &app,
        "POST",
        "/api/v1/admin/integrations/payment/test",
        Some(&tok),
        "{}",
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(body["test"]["code"], "MOCK_NO_EXTERNAL_CHECK");
    assert_eq!(body["test"]["status"], "CONFIGURED_UNTESTED");
    assert_eq!(body["test"]["verified"], false);
    assert!(recorder.sent().is_empty());

    let (s, _, raw) = call(
        &app,
        "PUT",
        "/api/v1/admin/integrations/whatsapp",
        Some(&tok),
        r#"{"provider":"other","environment":"SANDBOX","settings":{"provider_name":"fakeco","api_base_url":"https://api.fakeco.example"},"secrets":{"api_token":"fake-token-value"}}"#,
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{raw}");
    let (s, body, _) = call(
        &app,
        "POST",
        "/api/v1/admin/integrations/whatsapp/test",
        Some(&tok),
        "{}",
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(body["test"]["code"], "VERIFICATION_UNAVAILABLE");
    assert_eq!(body["integration"]["status"], "CONFIGURED_UNTESTED");
    assert!(recorder.sent().is_empty());
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn it_concurrent_test_conflict(pool: PgPool) {
    let app = app(&pool);
    let tok = admin(&app, &pool).await;
    assert_eq!(create_razorpay(&app, &tok).await.0, StatusCode::OK);
    sqlx::query(
        "UPDATE integration_configs SET status='TESTING',testing_started_at=now() WHERE category='PAYMENT'",
    )
    .execute(&pool)
    .await
    .unwrap();
    let (s, body, _) = call(
        &app,
        "POST",
        "/api/v1/admin/integrations/payment/test",
        Some(&tok),
        "{}",
    )
    .await;
    assert_eq!(s, StatusCode::CONFLICT);
    assert_eq!(body["code"], "TEST_IN_PROGRESS");
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn it_enablement_rules(pool: PgPool) {
    let app = app_with(&pool, RecordingTransport::statuses(&[200]), false);
    let tok = admin(&app, &pool).await;
    // SANDBOX untested can be enabled.
    assert_eq!(create_razorpay(&app, &tok).await.0, StatusCode::OK);
    let (s, body, _) = call(
        &app,
        "POST",
        "/api/v1/admin/integrations/payment/enablement",
        Some(&tok),
        r#"{"enabled":true}"#,
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(body["integration"]["enabled"], true);
    // LIVE without confirmation → 422.
    let (s, _, _) = call(
        &app,
        "PUT",
        "/api/v1/admin/integrations/payment",
        Some(&tok),
        r#"{"provider":"razorpay","environment":"LIVE","secrets":{"key_id":"rzp_live_abcdefghij","key_secret":"fake-live-secret"}}"#,
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    let (s, body, _) = call(
        &app,
        "POST",
        "/api/v1/admin/integrations/payment/enablement",
        Some(&tok),
        r#"{"enabled":true}"#,
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["code"], "LIVE_CONFIRMATION_REQUIRED");
    // Confirmed but unverified → 409 NOT_VERIFIED.
    let (s, body, _) = call(
        &app,
        "POST",
        "/api/v1/admin/integrations/payment/enablement",
        Some(&tok),
        r#"{"enabled":true,"confirm_live":true}"#,
    )
    .await;
    assert_eq!(s, StatusCode::CONFLICT);
    assert_eq!(body["code"], "NOT_VERIFIED");
    // Verify, then enable.
    let (s, _, _) = call(
        &app,
        "POST",
        "/api/v1/admin/integrations/payment/test",
        Some(&tok),
        "{}",
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    let (s, body, _) = call(
        &app,
        "POST",
        "/api/v1/admin/integrations/payment/enablement",
        Some(&tok),
        r#"{"enabled":true,"confirm_live":true}"#,
    )
    .await;
    // Probe-only verification cannot enable LIVE — still 409 NOT_VERIFIED.
    assert_eq!(s, StatusCode::CONFLICT);
    assert_eq!(body["code"], "NOT_VERIFIED");
    // Any subsequent PUT disables and resets verification state.
    let (s, body, _) = call(
        &app,
        "PUT",
        "/api/v1/admin/integrations/payment",
        Some(&tok),
        r#"{"provider":"razorpay","environment":"LIVE","secrets":{"key_secret":"fake-rotated-secret"}}"#,
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(body["integration"]["enabled"], false);
    assert_eq!(body["integration"]["status"], "CONFIGURED_UNTESTED");
    assert!(body["integration"]["verified_revision"].is_null());
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn it_release_env_rejects_mock(pool: PgPool) {
    let app = app_with(&pool, RecordingTransport::statuses(&[]), true);
    let tok = admin(&app, &pool).await;
    let (s, body, _) = call(
        &app,
        "PUT",
        "/api/v1/admin/integrations/payment",
        Some(&tok),
        r#"{"provider":"mock","environment":"DEVELOPMENT"}"#,
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["fields"]["provider"], "MOCK_NOT_ALLOWED");
    // Seed a mock row directly to exercise set_enabled's release guard.
    sqlx::query(
        "INSERT INTO integration_configs (category,provider,environment,status) VALUES ('PAYOUT','mock','DEVELOPMENT','CONFIGURED_UNTESTED')",
    )
    .execute(&pool)
    .await
    .unwrap();
    let (s, body, _) = call(
        &app,
        "POST",
        "/api/v1/admin/integrations/payout/enablement",
        Some(&tok),
        r#"{"enabled":true}"#,
    )
    .await;
    assert_eq!(s, StatusCode::CONFLICT);
    assert_eq!(body["code"], "MOCK_NOT_ALLOWED");
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn it_no_keyring_degrades_writes_and_tests(pool: PgPool) {
    let app = app_no_keyring(&pool);
    let tok = admin(&app, &pool).await;
    // Reads still work.
    let (s, body, _) = call(&app, "GET", "/api/v1/admin/integrations", Some(&tok), "{}").await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(body["integrations"].as_array().unwrap().len(), 8);
    let (s, body, _) = call(
        &app,
        "PUT",
        "/api/v1/admin/integrations/payment",
        Some(&tok),
        RAZORPAY,
    )
    .await;
    assert_eq!(s, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["code"], "ENCRYPTION_KEY_UNAVAILABLE");
    // Seed a row, then the test endpoint also fails closed.
    sqlx::query(
        "INSERT INTO integration_configs (category,provider,environment,status) VALUES ('PAYMENT','mock','DEVELOPMENT','CONFIGURED_UNTESTED')",
    )
    .execute(&pool)
    .await
    .unwrap();
    let (s, body, _) = call(
        &app,
        "POST",
        "/api/v1/admin/integrations/payment/test",
        Some(&tok),
        "{}",
    )
    .await;
    assert_eq!(s, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["code"], "ENCRYPTION_KEY_UNAVAILABLE");
}

/// Analytics test-event: 503 when unconfigured (for_tests has no GA4),
/// permission-gated otherwise.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn analytics_test_event_unconfigured(pool: PgPool) {
    let app = app(&pool);
    let tok = admin(&app, &pool).await;
    let (st, v, _) = call(
        &app,
        "POST",
        "/api/v1/admin/integrations/analytics/test-event",
        Some(&tok),
        "{}",
    )
    .await;
    assert_eq!(st, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(v["code"], "ANALYTICS_NOT_CONFIGURED");
    // Non-admin rejected
    let user_tok = login_token(
        &app,
        &pool,
        &format!(
            "+9195{:08}",
            (Uuid::new_v4().as_u128() % 100_000_000) as u64
        ),
    )
    .await;
    let (st2, _, _) = call(
        &app,
        "POST",
        "/api/v1/admin/integrations/analytics/test-event",
        Some(&user_tok),
        "{}",
    )
    .await;
    assert!(st2 == StatusCode::FORBIDDEN || st2 == StatusCode::UNAUTHORIZED);
}
