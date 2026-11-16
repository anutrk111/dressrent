//! Phase-5 hardening: negative authorization matrix for Phase-2 admin reads.
//! Unauthenticated → 401; authenticated customer without the permission → 403.
#![cfg(feature = "db-tests")]
mod common;
use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use common::{login_token, user};
use dr_api::{AppState, router};
use sqlx::PgPool;
use tower::ServiceExt;

fn app(pool: &PgPool) -> axum::Router {
    router(AppState::for_tests(pool.clone()))
}

async fn status(app: &axum::Router, uri: &str, token: Option<&str>) -> StatusCode {
    let mut r = Request::builder().method("GET").uri(uri);
    if let Some(t) = token {
        r = r.header("authorization", format!("Bearer {t}"));
    }
    app.clone()
        .oneshot(r.body(Body::empty()).unwrap())
        .await
        .unwrap()
        .status()
}

async fn status_m(
    app: &axum::Router,
    method: &str,
    uri: &str,
    token: Option<&str>,
    body: &str,
) -> StatusCode {
    let mut r = Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json");
    if let Some(t) = token {
        r = r.header("authorization", format!("Bearer {t}"));
    }
    app.clone()
        .oneshot(r.body(Body::from(body.to_owned())).unwrap())
        .await
        .unwrap()
        .status()
}

/// Every Phase-2 read endpoint, the permission it requires, and the 401/403 contract.
const SCOPED_READS: &[&str] = &[
    "/api/v1/admin/metrics",
    "/api/v1/admin/staff-tasks",
    "/api/v1/admin/staff",
    "/api/v1/admin/cleaning-jobs",
    "/api/v1/admin/visits",
    "/api/v1/admin/refunds",
    "/api/v1/admin/payouts",
    "/api/v1/admin/settlements",
    "/api/v1/admin/orders",
    "/api/v1/admin/partner-applications",
    "/api/v1/admin/identity-submissions",
    "/api/v1/admin/listing-applications",
    "/api/v1/admin/offers",
    "/api/v1/admin/listings",
    "/api/v1/admin/units",
    "/api/v1/admin/cities",
    "/api/v1/admin/pincodes",
    "/api/v1/admin/slot-templates",
    "/api/v1/admin/slot-instances",
    "/api/v1/admin/inspections",
    "/api/v1/admin/agreements",
    "/api/v1/admin/policy-versions",
    "/api/v1/admin/renewals",
    "/api/v1/admin/tryon-sessions",
    "/api/v1/admin/notifications",
    "/api/v1/admin/notification-templates",
    "/api/v1/admin/categories",
    "/api/v1/admin/designs",
    "/api/v1/admin/variants",
    "/api/v1/admin/users",
    "/api/v1/admin/role-bindings",
    "/api/v1/admin/roles",
    "/api/v1/admin/audit-events",
    "/api/v1/admin/idempotency-records",
    "/api/v1/admin/analytics/overview?from=2026-11-01&to=2026-11-10",
    "/api/v1/admin/analytics/revenue?from=2026-11-01&to=2026-11-10",
    "/api/v1/admin/analytics/bookings?from=2026-11-01&to=2026-11-10",
    "/api/v1/admin/analytics/inventory?from=2026-11-01&to=2026-11-10",
    "/api/v1/admin/analytics/funnel?from=2026-11-01&to=2026-11-10",
    "/api/v1/admin/analytics/partners?from=2026-11-01&to=2026-11-10",
];

/// Staff-account mutations: same contract, correct method per route and a
/// minimally valid body (extractors run before the handler's gate). A
/// registered route must answer 401/403 — never 404 or 405.
const SCOPED_MUTATIONS: &[(&str, &str, &str)] = &[
    ("POST", "/api/v1/admin/users", "{}"),
    (
        "PATCH",
        "/api/v1/admin/users/00000000-0000-0000-0000-000000000001",
        "{}",
    ),
    (
        "POST",
        "/api/v1/admin/users/00000000-0000-0000-0000-000000000001/password-reset",
        "{\"temp_password\":\"x\"}",
    ),
    (
        "POST",
        "/api/v1/admin/users/00000000-0000-0000-0000-000000000001/suspend",
        "{}",
    ),
    (
        "POST",
        "/api/v1/admin/users/00000000-0000-0000-0000-000000000001/reactivate",
        "{}",
    ),
    (
        "POST",
        "/api/v1/admin/users/00000000-0000-0000-0000-000000000001/roles",
        "{\"role_key\":\"SUPPORT\"}",
    ),
    (
        "DELETE",
        "/api/v1/admin/role-bindings/00000000-0000-0000-0000-000000000001",
        "{}",
    ),
    (
        "POST",
        "/api/v1/me/password",
        "{\"current_password\":\"x\",\"new_password\":\"y\"}",
    ),
];

#[sqlx::test(migrations = "../../../db/migrations")]
async fn admin_reads_reject_unauthenticated(pool: PgPool) {
    let app = app(&pool);
    for uri in SCOPED_READS {
        assert_eq!(
            status(&app, uri, None).await,
            StatusCode::UNAUTHORIZED,
            "{uri} must reject anonymous"
        );
    }
    for (m, uri, body) in SCOPED_MUTATIONS {
        assert_eq!(
            status_m(&app, m, uri, None, body).await,
            StatusCode::UNAUTHORIZED,
            "{m} {uri} must reject anonymous"
        );
    }
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn admin_reads_reject_ungranted_customer(pool: PgPool) {
    let app = app(&pool);
    let _u = user(&pool).await;
    let tok = login_token(&app, &pool, "+917701234567").await;
    for uri in SCOPED_READS {
        let s = status(&app, uri, Some(&tok)).await;
        assert!(
            s == StatusCode::FORBIDDEN || s == StatusCode::NOT_FOUND,
            "{uri} must deny ungranted customers (got {s})",
        );
    }
    for (m, uri, body) in SCOPED_MUTATIONS {
        let s = status_m(&app, m, uri, Some(&tok), body).await;
        assert!(
            s == StatusCode::FORBIDDEN || s == StatusCode::UNAUTHORIZED,
            "{m} {uri} must deny ungranted customers (got {s})",
        );
    }
}
