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
];

#[sqlx::test(migrations = "../../db/migrations")]
async fn admin_reads_reject_unauthenticated(pool: PgPool) {
    let app = app(&pool);
    for uri in SCOPED_READS {
        assert_eq!(
            status(&app, uri, None).await,
            StatusCode::UNAUTHORIZED,
            "{uri} must reject anonymous"
        );
    }
}

#[sqlx::test(migrations = "../../db/migrations")]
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
}
