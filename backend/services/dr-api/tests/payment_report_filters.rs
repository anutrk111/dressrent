//! Payment-report filter regression tests: date-range and cursor validation
//! on GET /api/v1/admin/payment-report (PR #94).
#![cfg(feature = "db-tests")]
mod common;
use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use common::admin_token;
use dr_api::{AppState, router};
use serde_json::{Value, json};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

fn app(pool: &PgPool) -> axum::Router {
    router(AppState::for_tests(pool.clone()))
}

async fn get(app: &axum::Router, uri: &str, token: &str) -> (StatusCode, Value) {
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri(uri)
                .header("authorization", format!("Bearer {token}"))
                .body(Body::empty())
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

#[sqlx::test(migrations = "../../../db/migrations")]
async fn payment_report_date_range_validation(pool: PgPool) {
    let app = app(&pool);
    let token = admin(&app, &pool).await;

    // from == to (identical RFC3339 instants) -> 422 INVALID_DATE_RANGE.
    // NOTE: same date-only strings are a valid 1-day IST range, not a
    // degenerate one — from=day start, to=next day start.
    let (s, b) = get(
        &app,
        "/api/v1/admin/payment-report?from=2026-01-31T00:00:00Z&to=2026-01-31T00:00:00Z",
        &token,
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(b["code"], "INVALID_DATE_RANGE");
    // same date-only day is accepted as a full IST day
    let (s, _) = get(
        &app,
        "/api/v1/admin/payment-report?from=2026-01-31&to=2026-01-31",
        &token,
    )
    .await;
    assert_eq!(s, StatusCode::OK);

    // from > to -> 422 INVALID_DATE_RANGE
    let (s, b) = get(
        &app,
        "/api/v1/admin/payment-report?from=2026-02-01&to=2026-01-31",
        &token,
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(b["code"], "INVALID_DATE_RANGE");

    // valid range accepted (200, possibly empty)
    let (s, _) = get(
        &app,
        "/api/v1/admin/payment-report?from=2026-01-01&to=2026-12-31",
        &token,
    )
    .await;
    assert_eq!(s, StatusCode::OK);

    // open-ended ranges accepted
    let (s, _) = get(&app, "/api/v1/admin/payment-report?from=2026-01-01", &token).await;
    assert_eq!(s, StatusCode::OK);
    let (s, _) = get(&app, "/api/v1/admin/payment-report?to=2026-12-31", &token).await;
    assert_eq!(s, StatusCode::OK);

    // malformed date -> 422 INVALID_DATE_FILTER
    let (s, b) = get(&app, "/api/v1/admin/payment-report?from=31/01/2026", &token).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(b["code"], "INVALID_DATE_FILTER");
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn payment_report_cursor_validation(pool: PgPool) {
    let app = app(&pool);
    let token = admin(&app, &pool).await;
    let u = Uuid::new_v4();

    // no cursor -> accepted
    let (s, _) = get(&app, "/api/v1/admin/payment-report", &token).await;
    assert_eq!(s, StatusCode::OK);

    // valid pair -> accepted
    let (s, _) = get(
        &app,
        &format!(
            "/api/v1/admin/payment-report?cursor_at={}&cursor_id={}",
            chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
            u
        ),
        &token,
    )
    .await;
    assert_eq!(s, StatusCode::OK);

    // one-sided cursors -> 422 INVALID_CURSOR
    let (s, b) = get(
        &app,
        &format!(
            "/api/v1/admin/payment-report?cursor_at={}",
            chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
        ),
        &token,
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(b["code"], "INVALID_CURSOR");
    let (s, b) = get(
        &app,
        &format!("/api/v1/admin/payment-report?cursor_id={u}"),
        &token,
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(b["code"], "INVALID_CURSOR");

    // malformed pair -> 422 INVALID_CURSOR
    let (s, b) = get(
        &app,
        &format!("/api/v1/admin/payment-report?cursor_at=not-a-date&cursor_id={u}"),
        &token,
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(b["code"], "INVALID_CURSOR");
    let (s, b) = get(
        &app,
        "/api/v1/admin/payment-report?cursor_at=2026-01-31T10:00:00Z&cursor_id=bad-uuid",
        &token,
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(b["code"], "INVALID_CURSOR");
}
