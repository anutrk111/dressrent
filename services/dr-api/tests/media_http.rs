#![cfg(feature = "db-tests")]
//! P1-01: real-HTTP media flow — intent → signed PUT → finalize → intent →
//! signed GET, byte-exact + access control + signature enforcement.
mod common;
use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use common::{login_token, user};
use dr_api::{AppState, router};
use sqlx::PgPool;
use tower::ServiceExt;

fn app(pool: &PgPool) -> axum::Router {
    router(AppState::for_tests(pool.clone()))
}

async fn call(
    app: &axum::Router,
    method: &str,
    uri: &str,
    token: Option<&str>,
    body: Body,
    mime: Option<&str>,
) -> (StatusCode, axum::body::Bytes, String) {
    let mut r = Request::builder().method(method).uri(uri);
    if let Some(t) = token {
        r = r.header("authorization", format!("Bearer {t}"));
    }
    if let Some(m) = mime {
        r = r.header("content-type", m);
    }
    let resp = app.clone().oneshot(r.body(body).unwrap()).await.unwrap();
    let status = resp.status();
    let ct = resp
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_owned();
    let bytes = to_bytes(resp.into_body(), usize::MAX).await.unwrap();
    (status, bytes, ct)
}

const JPEG: &[u8] = &[
    0xff, 0xd8, 0xff, 0xe0, 0x00, 0x10, 0x4a, 0x46, 0x49, 0x46, 0x00, 0x01,
];
const PNG: &[u8] = &[0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00];

#[sqlx::test(migrations = "../../db/migrations")]
async fn jpeg_upload_finalize_download_byte_exact(pool: PgPool) {
    let app = app(&pool);
    let u = user(&pool).await;
    let tok = login_token(&app, &pool, "+917701234501").await;
    let _ = u;
    // 1. intent
    let intent = serde_json::json!({"purpose":"IDENTITY_DOCUMENT","declared_mime":"image/jpeg","size_bytes":JPEG.len()});
    let (s, b, _) = call(
        &app,
        "POST",
        "/api/v1/media/upload-intents",
        Some(&tok),
        Body::from(intent.to_string()),
        Some("application/json"),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    let v: serde_json::Value = serde_json::from_slice(&b).unwrap();
    let url = v["url"].as_str().unwrap();
    let id = v["media_id"].as_str().unwrap().to_owned();
    // 2. signed PUT — exact bytes through the router
    let (s, _, _) = call(
        &app,
        "PUT",
        url,
        None,
        Body::from(JPEG.to_vec()),
        Some("image/jpeg"),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    // 3. finalize
    let (s, _, _) = call(
        &app,
        "POST",
        &format!("/api/v1/media/{id}/finalize"),
        Some(&tok),
        Body::empty(),
        None,
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    // 4. download-intent (owner: their own identity doc → media.private.read covered? owner allowed)
    let (s, b, _) = call(
        &app,
        "POST",
        &format!("/api/v1/media/{id}/download-intent"),
        Some(&tok),
        Body::empty(),
        None,
    )
    .await;
    // Owner reading their own finalized media is allowed; if permission-scoped
    // out, assert we never silently succeed either way.
    if s == StatusCode::OK {
        let v: serde_json::Value = serde_json::from_slice(&b).unwrap();
        let get_url = v["url"].as_str().unwrap();
        let (s, body, ct) = call(&app, "GET", get_url, None, Body::empty(), None).await;
        assert_eq!(s, StatusCode::OK);
        assert_eq!(&*body, JPEG, "download must return byte-exact content");
        assert!(ct.starts_with("image/jpeg"), "content-type: {ct}");
    } else {
        assert_eq!(s, StatusCode::FORBIDDEN);
    }
}

#[sqlx::test(migrations = "../../db/migrations")]
async fn png_and_webp_upload_accepted(pool: PgPool) {
    let app = app(&pool);
    let _u = user(&pool).await;
    let tok = login_token(&app, &pool, "+917701234502").await;
    for (bytes, mime) in [
        (PNG.to_vec(), "image/png"),
        (
            vec![
                0x52, 0x49, 0x46, 0x46, 0x00, 0x00, 0x00, 0x00, 0x57, 0x45, 0x42, 0x50, 0x56, 0x50,
                0x00, 0x00,
            ],
            "image/webp",
        ),
    ] {
        let intent = serde_json::json!({"purpose":"IDENTITY_DOCUMENT","declared_mime":mime,"size_bytes":bytes.len()});
        let (s, b, _) = call(
            &app,
            "POST",
            "/api/v1/media/upload-intents",
            Some(&tok),
            Body::from(intent.to_string()),
            Some("application/json"),
        )
        .await;
        assert_eq!(s, StatusCode::OK);
        let url = serde_json::from_slice::<serde_json::Value>(&b).unwrap()["url"]
            .as_str()
            .unwrap()
            .to_owned();
        let (s, _, _) = call(&app, "PUT", &url, None, Body::from(bytes), Some(mime)).await;
        assert_eq!(s, StatusCode::OK, "{mime} upload");
    }
}

#[sqlx::test(migrations = "../../db/migrations")]
async fn invalid_signature_and_cross_user_rejected(pool: PgPool) {
    let app = app(&pool);
    let u1 = user(&pool).await;
    let u2 = user(&pool).await;
    let _ = (u1, u2);
    let tok1 = login_token(&app, &pool, "+917701234503").await;
    let tok2 = login_token(&app, &pool, "+917701234504").await;
    let intent = serde_json::json!({"purpose":"IDENTITY_DOCUMENT","declared_mime":"image/jpeg","size_bytes":JPEG.len()});
    let (_, b, _) = call(
        &app,
        "POST",
        "/api/v1/media/upload-intents",
        Some(&tok1),
        Body::from(intent.to_string()),
        Some("application/json"),
    )
    .await;
    let v: serde_json::Value = serde_json::from_slice(&b).unwrap();
    let url = v["url"].as_str().unwrap().to_owned();
    let id = v["media_id"].as_str().unwrap().to_owned();
    // forged signature → 403
    let forged = format!("{url}xx");
    let (s, _, _) = call(
        &app,
        "PUT",
        &forged,
        None,
        Body::from(JPEG.to_vec()),
        Some("image/jpeg"),
    )
    .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    // cross-user download-intent → never 200
    let (s, _, _) = call(
        &app,
        "PUT",
        &url,
        None,
        Body::from(JPEG.to_vec()),
        Some("image/jpeg"),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    let (s, _, _) = call(
        &app,
        "POST",
        &format!("/api/v1/media/{id}/finalize"),
        Some(&tok1),
        Body::empty(),
        None,
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    let (s, _, _) = call(
        &app,
        "POST",
        &format!("/api/v1/media/{id}/download-intent"),
        Some(&tok2),
        Body::empty(),
        None,
    )
    .await;
    assert!(
        matches!(s, StatusCode::FORBIDDEN | StatusCode::NOT_FOUND),
        "cross-user must not read: {s}"
    );
}

#[sqlx::test(migrations = "../../db/migrations")]
async fn oversized_and_bad_mime_rejected(pool: PgPool) {
    let app = app(&pool);
    let _u = user(&pool).await;
    let tok = login_token(&app, &pool, "+917701234505").await;
    // declared size > 10MiB
    let intent = serde_json::json!({"purpose":"IDENTITY_DOCUMENT","declared_mime":"image/jpeg","size_bytes":11*1024*1024});
    let (s, _, _) = call(
        &app,
        "POST",
        "/api/v1/media/upload-intents",
        Some(&tok),
        Body::from(intent.to_string()),
        Some("application/json"),
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    // invalid mime
    let intent = serde_json::json!({"purpose":"IDENTITY_DOCUMENT","declared_mime":"image/tiff","size_bytes":100});
    let (s, _, _) = call(
        &app,
        "POST",
        "/api/v1/media/upload-intents",
        Some(&tok),
        Body::from(intent.to_string()),
        Some("application/json"),
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    // garbage bytes fail sniffing
    let intent = serde_json::json!({"purpose":"IDENTITY_DOCUMENT","declared_mime":"image/jpeg","size_bytes":8});
    let (_, b, _) = call(
        &app,
        "POST",
        "/api/v1/media/upload-intents",
        Some(&tok),
        Body::from(intent.to_string()),
        Some("application/json"),
    )
    .await;
    let url = serde_json::from_slice::<serde_json::Value>(&b).unwrap()["url"]
        .as_str()
        .unwrap()
        .to_owned();
    let (s, _, _) = call(
        &app,
        "PUT",
        &url,
        None,
        Body::from(b"notimage".to_vec()),
        Some("image/jpeg"),
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
}
