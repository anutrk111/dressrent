//! WhatsApp delivery-status webhook: signature gate + durable inbox.
#![cfg(feature = "db-tests")]
mod common;
use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use common::admin_token;
use dr_api::{AppState, router};
use serde_json::json;
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

fn app(pool: &PgPool) -> axum::Router {
    router(AppState::for_tests(pool.clone()))
}

async fn put_whatsapp(app: &axum::Router, tok: &str) -> StatusCode {
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri("/api/v1/admin/integrations/whatsapp")
                .header("authorization", format!("Bearer {tok}"))
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "provider": "meta_whatsapp",
                        "environment": "SANDBOX",
                        "settings": {
                            "template_name": "order_confirmed",
                            "template_language": "en"
                        },
                        "secrets": {
                            "phone_number_id": "1234567890",
                            "access_token": "fake-access-token",
                            "app_secret": "fake-app-secret-32-bytes-padding!"
                        }
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let st = resp.status();
    if st != StatusCode::OK {
        let b = axum::body::to_bytes(resp.into_body(), 1 << 20)
            .await
            .unwrap();
        panic!("PUT {}: {}", st, String::from_utf8_lossy(&b));
    }
    st
}

async fn post_hook(app: &axum::Router, sig: Option<&str>, body: &str) -> StatusCode {
    let mut r = Request::builder()
        .method("POST")
        .uri("/api/v1/integrations/whatsapp/webhook")
        .header("content-type", "application/json");
    if let Some(s) = sig {
        r = r.header("x-hub-signature-256", s);
    }
    app.clone()
        .oneshot(r.body(Body::from(body.to_owned())).unwrap())
        .await
        .unwrap()
        .status()
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn whatsapp_webhook_signature_gate(pool: PgPool) {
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
    // No config -> 503
    assert_eq!(
        post_hook(&app, None, "{}").await,
        StatusCode::SERVICE_UNAVAILABLE
    );
    // Configure meta_whatsapp
    let st = put_whatsapp(&app, &tok).await;
    assert_eq!(st, StatusCode::OK, "config PUT failed: {st}");
    // Bad + missing signature -> 401
    assert_eq!(
        post_hook(&app, Some("sha256=deadbeef"), "{}").await,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(post_hook(&app, None, "{}").await, StatusCode::UNAUTHORIZED);
    // Valid signature over exact raw body -> accepted; duplicate safe
    let body = r#"{"object":"whatsapp_business_account","entry":[{"changes":[{"value":{"statuses":[{"id":"wamid.1","status":"delivered"}]}}]}]}"#;
    let sig = format!(
        "sha256={}",
        dr_persistence::crypto::to_hex(&dr_persistence::crypto::hmac_sha256(
            b"fake-app-secret-32-bytes-padding!",
            body.as_bytes()
        ))
    );
    assert_eq!(post_hook(&app, Some(&sig), body).await, StatusCode::OK);
    assert_eq!(post_hook(&app, Some(&sig), body).await, StatusCode::OK);
}
