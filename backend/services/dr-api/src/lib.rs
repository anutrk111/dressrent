pub mod access;
pub mod admin;
pub mod admin_users;
pub mod analytics;
pub mod auth;
pub mod availability;
pub mod boutiques;
pub mod catalog;
pub mod checkout;
pub mod dress_bookings;
pub mod google_auth;
pub mod idem;
pub mod integrations;
pub mod listing_requests;
pub mod media;
pub mod notifications;
pub mod ops;
pub mod settlement;
pub mod token;

use axum::{
    Extension, Json, Router,
    extract::{Request, State},
    http::{HeaderValue, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{delete, get, patch, post, put},
};
use dr_integrations::{ObjectStore, OtpSender};
use serde::Serialize;
use sqlx::PgPool;
use std::{sync::Arc, time::Duration};
use utoipa::{OpenApi, ToSchema};
use uuid::Uuid;

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub redis: redis::Client,
    pub signing_key: Arc<[u8]>,
    pub otp: Arc<dyn OtpSender>,
    pub storage: Arc<dyn ObjectStore>,
    pub otp_fixed_code: Option<String>,
    /// Gateway webhook signing secret. None => webhook endpoint fails closed.
    pub webhook_secret: Option<Arc<[u8]>>,
    pub integrations: Arc<integrations::IntegrationsRuntime>,
    /// GA4 Measurement Protocol client — None when unconfigured; sends are
    /// fire-and-forget and can never fail a request path.
    pub analytics: Option<std::sync::Arc<dr_integrations::analytics::Ga4Client>>,
    /// Selected PAYMENT adapter captured at startup from validated config
    /// (same value dr-config guards). Never read from env per-request.
    pub payment_adapter: String,
    /// Test-only Razorpay API base override; None in every real deployment.
    pub razorpay_base_url: Option<String>,
    /// Public Google OAuth client id. None means Login with Google stays unset.
    pub google_client_id: Option<String>,
}

/// Test-only webhook secret; production requires GATEWAY_WEBHOOK_SECRET and
/// rejects development-shaped values (dr-config).
pub const TEST_WEBHOOK_SECRET: &[u8] = b"test-webhook-secret-32-bytes-pad!!";

impl AppState {
    /// Test construction: mock providers, dev signing key, fixed OTP code.
    pub fn for_tests(pool: PgPool) -> Self {
        let provider = Arc::new(dr_integrations::MockProvider::default());
        Self {
            pool,
            redis: redis::Client::open("redis://127.0.0.1:1").expect("redis url"),
            signing_key: b"test-signing-key-32-bytes-padded!!".to_vec().into(),
            otp: provider.clone(),
            storage: provider,
            otp_fixed_code: Some("123456".into()),
            webhook_secret: Some(TEST_WEBHOOK_SECRET.to_vec().into()),
            integrations: integrations::IntegrationsRuntime::for_tests(),
            analytics: None,
            payment_adapter: "mock".into(),
            razorpay_base_url: None,
            google_client_id: None,
        }
    }
    /// Test construction with a chosen probe transport / release mode.
    pub fn for_tests_with(
        pool: PgPool,
        transport: Arc<dyn dr_integrations::probe::Transport>,
        release_env: bool,
    ) -> Self {
        let mut state = Self::for_tests(pool);
        state.integrations =
            integrations::IntegrationsRuntime::for_tests_with(transport, release_env);
        state
    }
}
#[derive(Clone, Copy)]
pub struct RequestId(pub Uuid);
#[derive(Serialize, ToSchema)]
pub struct Health {
    pub status: String,
}
#[derive(Serialize, ToSchema)]
pub struct ApiError {
    pub code: String,
    pub message: String,
    pub fields: serde_json::Value,
    pub request_id: Uuid,
}
impl ApiError {
    pub fn with_fields(
        code: &str,
        status: StatusCode,
        fields: serde_json::Value,
        id: RequestId,
    ) -> Response {
        (
            status,
            Json(Self {
                code: code.into(),
                message: code.into(),
                fields,
                request_id: id.0,
            }),
        )
            .into_response()
    }
    pub fn response(code: &str, status: StatusCode, id: RequestId) -> Response {
        (
            status,
            Json(Self {
                code: code.into(),
                message: code.into(),
                fields: serde_json::json!({}),
                request_id: id.0,
            }),
        )
            .into_response()
    }
}
#[derive(Serialize, ToSchema)]
pub struct Pagination {
    pub next_cursor: Option<String>,
    pub limit: u16,
}
async fn request_id(mut request: Request, next: Next) -> Response {
    let id = RequestId(Uuid::new_v4());
    request.extensions_mut().insert(id);
    let mut response = next.run(request).await;
    response.headers_mut().insert(
        "x-request-id",
        HeaderValue::from_str(&id.0.to_string()).expect("UUID header"),
    );
    // Explicit allowlist, no headers, bodies, URLs or error-source strings are logged.
    tracing::info!(request_id=%id.0,status=response.status().as_u16(),"request_completed");
    response
}
#[utoipa::path(get,path="/healthz",responses((status=200,body=Health)))]
async fn health() -> Json<Health> {
    Json(Health {
        status: "ok".into(),
    })
}
#[utoipa::path(get,path="/readyz",responses((status=200,body=Health),(status=503,body=ApiError)))]
async fn ready(State(state): State<AppState>, Extension(id): Extension<RequestId>) -> Response {
    let check = async {
        sqlx::query("SELECT 1")
            .execute(&state.pool)
            .await
            .map_err(|_| ())?;
        let mut conn = state
            .redis
            .get_multiplexed_async_connection()
            .await
            .map_err(|_| ())?;
        let _: String = redis::cmd("PING")
            .query_async(&mut conn)
            .await
            .map_err(|_| ())?;
        Ok::<(), ()>(())
    };
    match tokio::time::timeout(Duration::from_secs(2), check).await {
        Ok(Ok(())) => Json(Health {
            status: "ready".into(),
        })
        .into_response(),
        _ => ApiError::response(
            "DEPENDENCY_UNAVAILABLE",
            StatusCode::SERVICE_UNAVAILABLE,
            id,
        ),
    }
}
async fn not_found(Extension(id): Extension<RequestId>) -> Response {
    ApiError::response("NOT_FOUND", StatusCode::NOT_FOUND, id)
}
async fn method_not_allowed(Extension(id): Extension<RequestId>) -> Response {
    ApiError::response("METHOD_NOT_ALLOWED", StatusCode::METHOD_NOT_ALLOWED, id)
}
pub fn router(state: AppState) -> Router {
    let router = Router::new()
        .route("/healthz", get(health))
        .route("/readyz", get(ready))
        .route("/api/v1/auth/otp/request", post(auth::otp_request))
        .route("/api/v1/auth/otp/verify", post(auth::otp_verify))
        .route("/api/v1/auth/google", post(google_auth::google_login))
        .route(
            "/api/v1/auth/owner-register",
            post(google_auth::owner_register),
        )
        .route(
            "/api/v1/public/google-client",
            get(google_auth::google_client),
        )
        .route("/api/v1/auth/password-login", post(auth::password_login))
        .route("/api/v1/auth/login-id", post(auth::login_id_known))
        .route("/api/v1/auth/password-change", post(auth::password_change))
        .route("/api/v1/auth/refresh", post(auth::refresh))
        .route("/api/v1/auth/logout", post(auth::logout))
        .route("/api/v1/me", get(auth::me))
        .route("/api/v1/me/password", post(auth::change_my_password))
        .route("/api/v1/media/upload-intents", post(media::upload_intent))
        .route(
            "/api/v1/media/{id}/content",
            put(media::upload_content).get(media::download_content),
        )
        .route("/api/v1/media/{id}/finalize", post(media::finalize))
        .route(
            "/api/v1/media/{id}/download-intent",
            post(media::download_intent),
        )
        .route(
            "/api/v1/boutiques/{id}/members",
            post(boutiques::grant_member),
        )
        .route(
            "/api/v1/partner-applications",
            post(catalog::create_registration),
        )
        .route(
            "/api/v1/partner-applications/{id}/decisions",
            post(catalog::decide_registration),
        )
        .route(
            "/api/v1/me/identity-submissions",
            post(catalog::submit_identity),
        )
        .route(
            "/api/v1/identity-submissions/{id}/decisions",
            post(catalog::decide_identity),
        )
        .route(
            "/api/v1/listing-applications",
            post(catalog::create_listing_application),
        )
        .route(
            "/api/v1/listing-applications/{id}/evidence-decisions",
            post(catalog::decide_evidence),
        )
        .route(
            "/api/v1/listing-applications/{id}/evidence",
            post(catalog::resubmit_evidence),
        )
        .route(
            "/api/v1/listing-applications/{id}/valuations",
            post(catalog::create_valuation),
        )
        .route(
            "/api/v1/listing-applications/{id}/offers",
            post(catalog::create_offer),
        )
        .route(
            "/api/v1/offers/{id}/acceptances",
            post(catalog::accept_offer),
        )
        .route(
            "/api/v1/listing-applications/{id}/publication-decisions",
            post(catalog::publication_decision),
        )
        .route(
            "/api/v1/listings/{id}/renewal-acceptances",
            post(catalog::renew_commitment),
        )
        .route("/api/v1/catalog", get(catalog::get_catalog))
        .route("/api/v1/public/landing", get(catalog::public_landing))
        .route(
            "/api/v1/public/dress-bookings",
            post(dress_bookings::create_dress_booking),
        )
        .route(
            "/api/v1/public/listing-requests",
            post(listing_requests::create_listing_request),
        )
        .route("/api/v1/listings/{id}", get(catalog::get_listing))
        .route("/api/v1/slots", get(availability::list_slots))
        .route("/api/v1/me/orders", get(checkout::my_orders))
        .route("/api/v1/me/staff-tasks", get(ops::my_tasks))
        .route("/api/v1/me/partner", get(checkout::my_partner))
        .route(
            "/api/v1/agreements/{kind}/current",
            get(checkout::current_agreement),
        )
        .route("/api/v1/agreements/{id}", get(catalog::agreement))
        .route(
            "/api/v1/units/{id}/blocks",
            post(availability::create_block),
        )
        .route(
            "/api/v1/units/{id}/availability",
            get(availability::check_availability),
        )
        .route("/api/v1/quotes", post(checkout::create_quote))
        .route("/api/v1/checkout-sessions", post(checkout::create_checkout))
        .route(
            "/api/v1/checkout-sessions/{id}",
            get(checkout::get_checkout),
        )
        .route(
            "/api/v1/checkout-sessions/{id}/payment-orders",
            post(checkout::create_payment_order),
        )
        .route(
            "/api/v1/integrations/payments/webhook",
            post(checkout::payment_webhook),
        )
        .route(
            "/api/v1/integrations/payments/razorpay/webhook",
            post(checkout::razorpay_webhook),
        )
        .route(
            "/api/v1/checkout-sessions/{id}/payment-verify",
            post(checkout::verify_payment_callback),
        )
        .route("/api/v1/orders/{id}", get(checkout::get_order))
        .route(
            "/api/v1/payments/{id}/refunds",
            post(checkout::request_refund),
        )
        .route(
            "/api/v1/finance/reconciliation",
            get(checkout::reconciliation),
        )
        .route(
            "/api/v1/refunds/{id}/reconcile",
            post(checkout::reconcile_refund),
        )
        .route(
            "/api/v1/order-items/{id}/reschedule",
            post(checkout::reschedule_item),
        )
        .route(
            "/api/v1/order-items/{id}/cancel",
            post(checkout::cancel_item),
        )
        .route("/api/v1/staff-tasks", post(ops::assign_task))
        .route(
            "/api/v1/staff-tasks/{id}/complete",
            post(ops::complete_task),
        )
        .route(
            "/api/v1/staff-tasks/{id}/transfer-otp",
            post(ops::transfer_otp),
        )
        .route("/api/v1/cleaning-jobs", post(ops::dispatch_cleaning))
        .route(
            "/api/v1/cleaning-jobs/{id}/return",
            post(ops::return_cleaning),
        )
        .route("/api/v1/units/{id}/custody", get(ops::custody_chain))
        .route(
            "/api/v1/notifications",
            post(notifications::queue_notification),
        )
        .route(
            "/api/v1/integrations/whatsapp/webhook",
            post(notifications::whatsapp_webhook),
        )
        .route("/api/v1/tryon", post(notifications::request_tryon))
        .route("/api/v1/tryon/{id}", get(notifications::get_tryon))
        .route(
            "/api/v1/order-items/{id}/inspections",
            post(settlement::record_inspection),
        )
        .route(
            "/api/v1/order-items/{id}/settlement",
            post(settlement::create_settlement),
        )
        .route(
            "/api/v1/settlements/{id}/payouts",
            post(settlement::reserve_payout),
        )
        .route(
            "/api/v1/admin/booking-policy",
            get(admin::get_booking_policy).patch(admin::update_booking_policy),
        )
        .route("/api/v1/admin/pincodes/{pincode}", put(admin::set_pincode))
        .route(
            "/api/v1/admin/slot-templates",
            get(admin::slot_templates_list).post(admin::create_slot_template),
        )
        .route(
            "/api/v1/admin/slot-instances",
            get(admin::slot_instances_list),
        )
        .route(
            "/api/v1/admin/listing-applications",
            get(admin::listing_applications_list),
        )
        .route(
            "/api/v1/admin/slot-templates/{id}",
            put(admin::update_slot_template),
        )
        .route("/api/v1/admin/slots/{id}", patch(admin::set_slot_capacity))
        .route("/api/v1/admin/ops-reviews", get(admin::list_ops_reviews))
        .route("/api/v1/admin/metrics", get(admin::metrics))
        .route("/api/v1/admin/ops-overview", get(admin::ops_overview))
        .route("/api/v1/admin/staff-tasks", get(admin::staff_tasks))
        .route("/api/v1/admin/staff", get(admin::staff_directory))
        .route("/api/v1/admin/cleaning-jobs", get(admin::cleaning_jobs))
        .route("/api/v1/admin/visits", get(admin::visits))
        .route("/api/v1/admin/refunds", get(admin::refunds))
        .route("/api/v1/admin/payouts", get(admin::payouts))
        .route("/api/v1/admin/settlements", get(admin::settlements_list))
        .route("/api/v1/admin/orders", get(admin::orders_list))
        .route(
            "/api/v1/admin/dress-bookings",
            get(dress_bookings::list_dress_bookings).post(dress_bookings::create_desk_booking),
        )
        .route(
            "/api/v1/admin/listing-requests",
            get(listing_requests::list_listing_requests),
        )
        .route("/api/v1/admin/orders/{id}", get(admin::order_detail))
        .route("/api/v1/admin/payment-report", get(admin::payment_report))
        .route(
            "/api/v1/admin/payment-report/export",
            get(admin::payment_report_export),
        )
        .route(
            "/api/v1/admin/units/{id}/calendar",
            get(admin::unit_calendar),
        )
        .route("/api/v1/admin/landing", get(admin::landing_list))
        .route("/api/v1/admin/landing/{key}", put(admin::landing_save))
        .route(
            "/api/v1/admin/landing/{key}/status",
            post(admin::landing_status),
        )
        .route(
            "/api/v1/admin/landing/{key}/versions",
            get(admin::landing_versions),
        )
        .route(
            "/api/v1/admin/landing/{key}/rollback",
            post(admin::landing_rollback),
        )
        .route("/api/v1/admin/workers/health", get(admin::workers_health))
        .route("/api/v1/admin/workers/queue", get(admin::workers_queue))
        .route("/api/v1/admin/workers/pause", post(admin::workers_pause))
        .route("/api/v1/admin/workers/resume", post(admin::workers_resume))
        .route(
            "/api/v1/admin/workers/dead-letters/{id}/retry",
            post(admin::workers_dlq_retry),
        )
        .route(
            "/api/v1/admin/partner-applications",
            get(admin::partner_applications_list),
        )
        .route(
            "/api/v1/admin/identity-submissions",
            get(admin::identity_submissions_list),
        )
        .route(
            "/api/v1/admin/ops-reviews/{id}/resolve",
            post(admin::resolve_ops_review),
        )
        .route(
            "/api/v1/admin/listing-applications/{id}",
            get(admin::listing_application_detail),
        )
        .route("/api/v1/admin/offers", get(admin::offers_list))
        .route("/api/v1/admin/listings", get(admin::listings_list))
        .route(
            "/api/v1/admin/listings/{id}",
            get(admin::listing_detail).patch(admin::set_listing_state),
        )
        .route(
            "/api/v1/admin/units",
            get(admin::units_list).post(admin::create_unit),
        )
        .route(
            "/api/v1/admin/units/{id}",
            get(admin::unit_detail).patch(admin::update_unit),
        )
        .route("/api/v1/admin/cities", get(admin::cities_list))
        .route("/api/v1/admin/pincodes", get(admin::pincodes_list))
        .route("/api/v1/admin/inspections", get(admin::inspections_list))
        .route("/api/v1/admin/agreements", get(admin::agreements_list))
        .route(
            "/api/v1/admin/policy-versions",
            get(admin::policy_versions_list),
        )
        .route("/api/v1/admin/renewals", get(admin::renewals_list))
        .route(
            "/api/v1/admin/tryon-sessions",
            get(admin::tryon_sessions_list),
        )
        .route(
            "/api/v1/admin/notifications",
            get(admin::notifications_list),
        )
        .route(
            "/api/v1/admin/notification-templates",
            get(admin::notification_templates_list),
        )
        .route(
            "/api/v1/admin/categories",
            get(admin::categories_list).post(admin::create_category),
        )
        .route(
            "/api/v1/admin/categories/{id}",
            patch(admin::update_category),
        )
        .route(
            "/api/v1/admin/designs",
            get(admin::designs_list).post(admin::create_design),
        )
        .route("/api/v1/admin/designs/{id}", patch(admin::update_design))
        .route(
            "/api/v1/admin/variants",
            get(admin::variants_list).post(admin::create_variant),
        )
        .route(
            "/api/v1/admin/users",
            get(admin::admin_users_list).post(admin_users::create_user),
        )
        .route("/api/v1/admin/users/{id}", patch(admin_users::update_user))
        .route(
            "/api/v1/admin/users/{id}/password-reset",
            post(admin_users::reset_password),
        )
        .route(
            "/api/v1/admin/users/{id}/suspend",
            post(admin_users::suspend_user),
        )
        .route(
            "/api/v1/admin/users/{id}/reactivate",
            post(admin_users::reactivate_user),
        )
        .route(
            "/api/v1/admin/users/{id}/roles",
            post(admin_users::grant_role),
        )
        .route(
            "/api/v1/admin/role-bindings/{binding_id}",
            delete(admin_users::revoke_binding),
        )
        .route(
            "/api/v1/admin/role-bindings",
            get(admin::role_bindings_list),
        )
        .route("/api/v1/admin/roles", get(admin::roles_list))
        .route("/api/v1/admin/audit-events", get(admin::audit_events_list))
        .route(
            "/api/v1/admin/integrations",
            get(integrations::list_integrations),
        )
        .route(
            "/api/v1/admin/integrations/{category}",
            get(integrations::get_integration)
                .put(integrations::put_integration)
                .delete(integrations::delete_integration),
        )
        .route(
            "/api/v1/admin/integrations/analytics/test-event",
            post(integrations::analytics_test_event),
        )
        .route(
            "/api/v1/admin/integrations/{category}/test",
            post(integrations::test_integration),
        )
        .route(
            "/api/v1/admin/integrations/{category}/enablement",
            post(integrations::set_enablement),
        )
        .route("/api/v1/admin/analytics/overview", get(analytics::overview))
        .route("/api/v1/admin/analytics/revenue", get(analytics::revenue))
        .route("/api/v1/admin/analytics/bookings", get(analytics::bookings))
        .route(
            "/api/v1/admin/analytics/inventory",
            get(analytics::inventory),
        )
        .route("/api/v1/admin/analytics/funnel", get(analytics::funnel))
        .route("/api/v1/admin/analytics/partners", get(analytics::partners))
        .route(
            "/api/v1/admin/idempotency-records",
            get(admin::idempotency_records_list),
        );
    #[cfg(feature = "dev-routes")]
    let router = router.route("/__test/echo", axum::routing::post(echo));
    router
        .fallback(not_found)
        .method_not_allowed_fallback(method_not_allowed)
        .with_state(state)
        .layer(middleware::from_fn(request_id))
        .layer(axum::extract::DefaultBodyLimit::max(
            dr_persistence::media::MAX_UPLOAD_BYTES + 1024,
        ))
}
#[cfg(feature = "dev-routes")]
async fn echo(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    request: Request,
) -> Response {
    let Some(key) = request
        .headers()
        .get("idempotency-key")
        .and_then(|v| v.to_str().ok())
        .filter(|v| !v.is_empty() && v.len() <= 128)
        .map(str::to_owned)
    else {
        return ApiError::response(
            "INVALID_IDEMPOTENCY_KEY",
            StatusCode::UNPROCESSABLE_ENTITY,
            id,
        );
    };
    let bytes = match axum::body::to_bytes(request.into_body(), 4096).await {
        Ok(b) => b,
        Err(_) => return ApiError::response("BODY_TOO_LARGE", StatusCode::PAYLOAD_TOO_LARGE, id),
    };
    let body: serde_json::Value = match serde_json::from_slice(&bytes) {
        Ok(b) => b,
        Err(_) => return ApiError::response("INVALID_JSON", StatusCode::BAD_REQUEST, id),
    };
    match dr_persistence::echo_once(&state.pool, Uuid::nil(), &key, &body).await {
        Ok(value) => {
            Json(serde_json::json!({"id":Uuid::nil(),"revision":1,"request_id":id.0,"value":value}))
                .into_response()
        }
        Err(dr_persistence::StoreError::KeyReused) => {
            ApiError::response("IDEMPOTENCY_KEY_REUSED", StatusCode::CONFLICT, id)
        }
        Err(_) => ApiError::response("DATABASE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id),
    }
}
#[derive(OpenApi)]
#[openapi(
    paths(
        health,
        ready,
        auth::otp_request,
        auth::otp_verify,
        google_auth::google_client,
        google_auth::google_login,
        google_auth::owner_register,
        auth::password_login,
        auth::password_change,
        auth::change_my_password,
        auth::refresh,
        auth::logout,
        auth::me,
        media::upload_intent,
        media::finalize,
        media::download_intent,
        boutiques::grant_member,
        catalog::create_registration,
        catalog::decide_registration,
        catalog::submit_identity,
        catalog::decide_identity,
        catalog::create_listing_application,
        catalog::decide_evidence,
        catalog::resubmit_evidence,
        catalog::create_valuation,
        catalog::create_offer,
        catalog::accept_offer,
        catalog::agreement,
        catalog::publication_decision,
        catalog::renew_commitment,
        catalog::get_catalog,
        availability::create_block,
        availability::check_availability,
        checkout::create_quote,
        checkout::create_checkout,
        checkout::get_checkout,
        checkout::create_payment_order,
        checkout::payment_webhook,
        checkout::get_order,
        checkout::request_refund,
        checkout::reconciliation,
        checkout::reconcile_refund,
        checkout::reschedule_item,
        checkout::cancel_item,
        checkout::my_orders,
        checkout::current_agreement,
        checkout::my_partner,
        ops::my_tasks,
        availability::list_slots,
        catalog::get_listing,
        ops::assign_task,
        ops::complete_task,
        ops::transfer_otp,
        ops::dispatch_cleaning,
        ops::return_cleaning,
        ops::custody_chain,
        notifications::queue_notification,
        notifications::request_tryon,
        notifications::get_tryon,
        settlement::record_inspection,
        settlement::create_settlement,
        settlement::reserve_payout,
        admin::get_booking_policy,
        admin::update_booking_policy,
        admin::set_pincode,
        admin::create_slot_template,
        admin::update_slot_template,
        admin::set_slot_capacity,
        admin::list_ops_reviews,
        admin::resolve_ops_review,
        admin::metrics,
        admin::ops_overview,
        admin::staff_tasks,
        admin::staff_directory,
        admin::cleaning_jobs,
        admin::visits,
        admin::refunds,
        admin::payouts,
        admin::settlements_list,
        admin::orders_list,
        dress_bookings::create_dress_booking,
        dress_bookings::create_desk_booking,
        dress_bookings::list_dress_bookings,
        listing_requests::create_listing_request,
        listing_requests::list_listing_requests,
        admin::partner_applications_list,
        admin::identity_submissions_list,
        admin::listing_applications_list,
        admin::offers_list,
        admin::listings_list,
        admin::units_list,
        admin::cities_list,
        admin::pincodes_list,
        admin::slot_templates_list,
        admin::slot_instances_list,
        admin::inspections_list,
        admin::agreements_list,
        admin::policy_versions_list,
        admin::renewals_list,
        admin::tryon_sessions_list,
        admin::notifications_list,
        admin::notification_templates_list,
        admin::categories_list,
        admin::designs_list,
        admin::variants_list,
        admin::admin_users_list,
        admin::role_bindings_list,
        admin::roles_list,
        admin::audit_events_list,
        integrations::list_integrations,
        integrations::get_integration,
        integrations::put_integration,
        integrations::delete_integration,
        integrations::test_integration,
        integrations::set_enablement,
        admin::idempotency_records_list,
        admin_users::create_user,
        admin_users::update_user,
        admin_users::reset_password,
        admin_users::suspend_user,
        admin_users::reactivate_user,
        admin_users::grant_role,
        admin_users::revoke_binding,
        analytics::overview,
        analytics::revenue,
        analytics::bookings,
        analytics::inventory,
        analytics::funnel,
        analytics::partners,
    ),
    components(schemas(
        Health,
        ApiError,
        Pagination,
        auth::OtpRequest,
        auth::OtpVerify,
        auth::RefreshRequest,
        auth::PasswordLoginRequest,
        auth::PasswordChangeRequest,
        auth::MyPasswordRequest,
        auth::ChallengeResponse,
        auth::TokenResponse,
        auth::MeResponse,
        google_auth::GoogleClientResponse,
        google_auth::GoogleLoginBody,
        google_auth::OwnerRegisterBody,
        media::UploadIntent,
        media::UrlResponse,
        media::FinalizeResponse,
        admin::PolicyRequest,
        admin::PincodeRequest,
        admin::SlotTemplateRequest,
        admin::SlotTemplateUpdate,
        admin::SlotCapacityRequest,
        admin::OpsMetricsResponse,
        admin::OpsOverviewResponse,
        admin::StaffTasksResponse,
        admin::StaffDirectoryResponse,
        admin::CleaningJobsResponse,
        admin::VisitsResponse,
        admin::RefundsResponse,
        admin::PayoutsResponse,
        admin::SettlementsResponse,
        admin::OrdersResponse,
        dress_bookings::DeskBookingBody,
        dress_bookings::DressBookingBody,
        dress_bookings::DressBookingCreated,
        dress_bookings::DressBookingView,
        dress_bookings::DressBookingsResponse,
        listing_requests::ListingRequestBody,
        listing_requests::ListingRequestCreated,
        listing_requests::ListingRequestView,
        listing_requests::ListingRequestsResponse,
        admin::PartnerApplicationsResponse,
        admin::IdentitySubmissionsResponse,
        admin::ListingApplicationsResponse,
        admin::OffersResponse,
        admin::ListingsResponse,
        admin::UnitsResponse,
        admin::CitiesResponse,
        admin::PincodesResponse,
        admin::SlotTemplatesResponse,
        admin::SlotInstancesResponse,
        admin::InspectionsResponse,
        admin::AgreementVersionsResponse,
        admin::PolicyVersionsResponse,
        admin::RenewalsResponse,
        admin::TryonSessionsResponse,
        admin::NotificationsResponse,
        admin::NotificationTemplatesResponse,
        admin::CategoriesResponse,
        admin::DesignsResponse,
        admin::VariantsResponse,
        admin::AdminUsersResponse,
        admin::RoleBindingsResponse,
        admin::RolesResponse,
        admin::AuditEventsResponse,
        admin_users::CreateUserRequest,
        admin_users::GrantBody,
        admin_users::UpdateUserRequest,
        admin_users::PasswordResetRequest,
        admin_users::SuspendRequest,
        admin_users::GrantRoleRequest,
        admin_users::CreatedUserResponse,
        admin_users::BindingResponse,
        boutiques::MemberGrant,
        boutiques::MemberResponse,
        catalog::RegistrationRequest,
        catalog::Decision,
        catalog::IdentitySubmissionRequest,
        catalog::ListingApplicationRequest,
        catalog::EvidenceRequest,
        catalog::ValuationRequest,
        catalog::OfferRequest,
        catalog::PublicationDecision,
        catalog::CatalogEntry,
        catalog::CatalogResponse,
        availability::BlockRequest,
        availability::AvailabilityResponse,
        checkout::QuoteItemBody,
        checkout::QuoteRequest,
        checkout::CheckoutRequest,
        checkout::RefundRequest,
        checkout::ReconciliationRow,
        checkout::ReconciliationResponse,
        checkout::QuoteResponse,
        checkout::CheckoutResponse,
        checkout::SessionStatusResponse,
        checkout::PaymentOrderResponse,
        checkout::OrderResponse,
        checkout::RescheduleRequest,
        ops::TaskRequest,
        ops::TaskCompleteRequest,
        ops::CleaningRequest,
        ops::TaskResponse,
        ops::CustodyEventView,
        ops::CustodyChainResponse,
        settlement::DeductionInput,
        settlement::InspectionRequest,
        settlement::PayoutRequest,
        settlement::InspectionResponse,
        settlement::SettlementResponse,
        notifications::NotifyRequest,
        notifications::TryonRequest,
        notifications::TryonResponse,
        integrations::IntegrationView,
        integrations::IntegrationsListResponse,
        integrations::IntegrationResponse,
        integrations::IntegrationUpsert,
        integrations::IntegrationTestResponse,
        integrations::EnablementRequest,
        integrations::RuntimeView,
        integrations::SecretView,
        dr_integrations::settings::Category,
        dr_integrations::settings::Environment,
        dr_integrations::settings::FieldKind,
        dr_integrations::settings::FieldSpec,
        dr_integrations::settings::ProviderSpec,
        dr_integrations::settings::Mode
    ))
)]
pub struct ApiDoc;

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use tower::ServiceExt;
    fn app() -> Router {
        let pool = sqlx::postgres::PgPoolOptions::new()
            .connect_lazy("postgres://test:test@127.0.0.1:1/test")
            .unwrap();
        router(AppState::for_tests(pool))
    }
    #[tokio::test]
    async fn p0_health_and_error_request_id() {
        let response = app()
            .oneshot(
                Request::builder()
                    .uri("/healthz")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert!(response.headers().contains_key("x-request-id"));
        let response = app()
            .oneshot(
                Request::builder()
                    .uri("/absent")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
        let header = response.headers()["x-request-id"]
            .to_str()
            .unwrap()
            .to_owned();
        let body = axum::body::to_bytes(response.into_body(), 8192)
            .await
            .unwrap();
        let value: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(value["request_id"], header);
    }
    #[tokio::test]
    async fn p0_readiness_fails_with_dependencies_down() {
        let response = app()
            .oneshot(
                Request::builder()
                    .uri("/readyz")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    }
    #[cfg(not(feature = "dev-routes"))]
    #[tokio::test]
    async fn p0_test_routes_absent() {
        let response = app()
            .oneshot(
                Request::builder()
                    .uri("/__test/echo")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }
}
