use crate::{
    ApiError, AppState, RequestId,
    access::{AuthUser, require_permission},
};
use axum::{
    Extension, Json,
    extract::{Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use dr_persistence::admin_ops::{self, AdminError, PolicyPatch};
use serde::Deserialize;
use utoipa::ToSchema;
use uuid::Uuid;

fn err(code: &str, status: StatusCode, id: RequestId) -> Response {
    ApiError::response(code, status, id)
}
fn map(e: AdminError, id: RequestId) -> Response {
    match e {
        AdminError::NotFound => err("NOT_FOUND", StatusCode::NOT_FOUND, id),
        AdminError::InvalidState => err("INVALID_STATE", StatusCode::CONFLICT, id),
        AdminError::DecisionRequired => err("DECISION_REQUIRED", StatusCode::CONFLICT, id),
        AdminError::CapacityConflict => err("CAPACITY_CONFLICT", StatusCode::CONFLICT, id),
        AdminError::Database(_) => err("DATABASE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id),
    }
}

/// Distinguishes "field absent" (None) from "present + null" (Some(None))
/// for Option<Option<T>> patch fields — plain serde maps null -> None.
fn de_present_null<'de, D>(d: D) -> Result<Option<Option<i32>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Option::<i32>::deserialize(d).map(Some)
}

#[derive(Deserialize, ToSchema)]
pub struct PolicyRequest {
    pub hold_secs: Option<i32>,
    pub horizon_days: Option<i32>,
    pub min_lead_minutes: Option<i32>,
    /// Present + null clears the maximum; absent leaves it unchanged.
    #[serde(default, deserialize_with = "de_present_null")]
    pub max_rental_days: Option<Option<i32>>,
    /// CONFIRMED decision_records id required to clear `provisional`.
    pub confirm_decision_id: Option<String>,
}
#[derive(Deserialize, ToSchema)]
pub struct PincodeRequest {
    pub active: bool,
    pub city_id: Option<Uuid>,
}
#[derive(Deserialize, ToSchema)]
pub struct SlotTemplateRequest {
    pub city_id: Uuid,
    pub kind: String,
    pub start_time: String,
    pub end_time: String,
}
#[derive(Deserialize, ToSchema)]
pub struct SlotTemplateUpdate {
    pub active: bool,
}
#[derive(Deserialize, ToSchema)]
pub struct SlotCapacityRequest {
    pub capacity: i32,
}
#[derive(Deserialize)]
pub struct ReviewQuery {
    pub all: Option<bool>,
}

/// Current booking policy revision and values.
#[utoipa::path(get, path = "/api/v1/admin/booking-policy")]
pub async fn get_booking_policy(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
) -> Response {
    if let Err(r) = require_permission(&state, user, "policy.manage", None, None, id).await {
        return r;
    }
    match admin_ops::get_booking_policy(&state.pool).await {
        Ok(p) => Json(serde_json::json!({"policy":p,"request_id":id.0})).into_response(),
        Err(e) => map(e, id),
    }
}

/// Revisioned booking-policy update (provisional flag clears only with a
/// CONFIRMED decision record — O-01..O-13 stay PROPOSED otherwise).
#[utoipa::path(patch, path = "/api/v1/admin/booking-policy", request_body = PolicyRequest)]
pub async fn update_booking_policy(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Json(body): Json<PolicyRequest>,
) -> Response {
    if let Err(r) = require_permission(&state, user, "policy.manage", None, None, id).await {
        return r;
    }
    match admin_ops::update_booking_policy(
        &state.pool,
        user.0,
        PolicyPatch {
            hold_secs: body.hold_secs,
            horizon_days: body.horizon_days,
            min_lead_minutes: body.min_lead_minutes,
            max_rental_days: body.max_rental_days,
            confirm_decision_id: body.confirm_decision_id,
        },
    )
    .await
    {
        Ok(p) => Json(serde_json::json!({"policy":p,"request_id":id.0})).into_response(),
        Err(e) => map(e, id),
    }
}

/// Activate/deactivate a serviceable pincode (AT-45: future commitments are
/// flagged for review, never silently cancelled).
#[utoipa::path(put, path = "/api/v1/admin/pincodes/{pincode}", request_body = PincodeRequest)]
pub async fn set_pincode(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Path(pincode): Path<String>,
    Json(body): Json<PincodeRequest>,
) -> Response {
    if let Err(r) = require_permission(&state, user, "policy.manage", None, None, id).await {
        return r;
    }
    match admin_ops::set_pincode_active(&state.pool, user.0, &pincode, body.active, body.city_id)
        .await
    {
        Ok(flagged) => Json(
            serde_json::json!({"pincode":pincode,"flagged_commitments":flagged,"request_id":id.0}),
        )
        .into_response(),
        Err(e) => map(e, id),
    }
}

#[utoipa::path(post, path = "/api/v1/admin/slot-templates", request_body = SlotTemplateRequest)]
pub async fn create_slot_template(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Json(body): Json<SlotTemplateRequest>,
) -> Response {
    if let Err(r) = require_permission(&state, user, "calendar.manage", None, None, id).await {
        return r;
    }
    let (Ok(start), Ok(end)) = (
        chrono::NaiveTime::parse_from_str(&body.start_time, "%H:%M"),
        chrono::NaiveTime::parse_from_str(&body.end_time, "%H:%M"),
    ) else {
        return err("INVALID_STATE", StatusCode::CONFLICT, id);
    };
    match admin_ops::create_slot_template(&state.pool, user.0, body.city_id, &body.kind, start, end)
        .await
    {
        Ok(template) => {
            Json(serde_json::json!({"slot_template_id":template,"request_id":id.0})).into_response()
        }
        Err(e) => map(e, id),
    }
}

#[utoipa::path(put, path = "/api/v1/admin/slot-templates/{id}", request_body = SlotTemplateUpdate)]
pub async fn update_slot_template(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Path(template): Path<Uuid>,
    Json(body): Json<SlotTemplateUpdate>,
) -> Response {
    if let Err(r) = require_permission(&state, user, "calendar.manage", None, None, id).await {
        return r;
    }
    match admin_ops::set_slot_template_active(&state.pool, user.0, template, body.active).await {
        Ok(()) => Json(serde_json::json!({"updated":true,"request_id":id.0})).into_response(),
        Err(e) => map(e, id),
    }
}

/// Resize a slot's shared capacity — never below the held+confirmed load.
#[utoipa::path(patch, path = "/api/v1/admin/slots/{id}", request_body = SlotCapacityRequest)]
pub async fn set_slot_capacity(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Path(slot): Path<Uuid>,
    Json(body): Json<SlotCapacityRequest>,
) -> Response {
    if let Err(r) = require_permission(&state, user, "calendar.manage", None, None, id).await {
        return r;
    }
    match admin_ops::set_slot_capacity(&state.pool, user.0, slot, body.capacity).await {
        Ok(()) => Json(serde_json::json!({"updated":true,"request_id":id.0})).into_response(),
        Err(e) => map(e, id),
    }
}

/// Operational review queue (policy/serviceability-affected commitments).
#[utoipa::path(get, path = "/api/v1/admin/ops-reviews")]
pub async fn list_ops_reviews(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Query(q): Query<ReviewQuery>,
) -> Response {
    if let Err(r) = require_permission(&state, user, "ops.assign", None, None, id).await {
        return r;
    }
    match admin_ops::list_ops_reviews(&state.pool, !q.all.unwrap_or(false)).await {
        Ok(reviews) => {
            Json(serde_json::json!({"reviews":reviews,"request_id":id.0})).into_response()
        }
        Err(e) => map(e, id),
    }
}

#[utoipa::path(post, path = "/api/v1/admin/ops-reviews/{id}/resolve")]
pub async fn resolve_ops_review(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Path(review): Path<Uuid>,
) -> Response {
    if let Err(r) = require_permission(&state, user, "ops.assign", None, None, id).await {
        return r;
    }
    match admin_ops::resolve_ops_review(&state.pool, user.0, review).await {
        Ok(()) => Json(serde_json::json!({"resolved":true,"request_id":id.0})).into_response(),
        Err(e) => map(e, id),
    }
}

#[derive(serde::Serialize, ToSchema)]
pub struct OpsMetricsResponse {
    pub open_reviews: i64,
    pub recon_queue: i64,
    pub pending_partner_applications: i64,
    pub pending_identity_submissions: i64,
    pub pending_listing_applications: i64,
    pub tasks_due_today: i64,
    pub request_id: Uuid,
}

/// Overview dashboard counts across operational domains.
#[utoipa::path(get, path = "/api/v1/admin/metrics", responses((status = 200, body = OpsMetricsResponse)))]
pub async fn metrics(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
) -> Response {
    if let Err(r) = require_permission(&state, user, "ops.assign", None, None, id).await {
        return r;
    }
    match admin_ops::ops_metrics(&state.pool).await {
        Ok(m) => Json(OpsMetricsResponse {
            open_reviews: m.open_reviews,
            recon_queue: m.recon_queue,
            pending_partner_applications: m.pending_partner_applications,
            pending_identity_submissions: m.pending_identity_submissions,
            pending_listing_applications: m.pending_listing_applications,
            tasks_due_today: m.tasks_due_today,
            request_id: id.0,
        })
        .into_response(),
        Err(e) => map(e, id),
    }
}

#[derive(serde::Serialize, ToSchema)]
pub struct OpsOverviewResponse {
    pub overview: admin_ops::OpsOverview,
    pub request_id: Uuid,
}

/// Operational overview feed: deliveries, pickup backlog, cleaning delays,
/// overdue tasks, identity backlog age, expiring commitments, pending renewals.
#[utoipa::path(get, path = "/api/v1/admin/ops-overview", responses((status = 200, body = OpsOverviewResponse)))]
pub async fn ops_overview(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
) -> Response {
    if let Err(r) = require_permission(&state, user, "ops.assign", None, None, id).await {
        return r;
    }
    match admin_ops::ops_overview(&state.pool).await {
        Ok(o) => Json(OpsOverviewResponse {
            overview: o,
            request_id: id.0,
        })
        .into_response(),
        Err(e) => map(e, id),
    }
}

#[derive(serde::Serialize, ToSchema)]
pub struct StaffTasksResponse {
    pub tasks: Vec<admin_ops::StaffTaskRow>,
    pub request_id: Uuid,
}
#[derive(serde::Serialize, ToSchema)]
pub struct StaffDirectoryResponse {
    pub staff: Vec<admin_ops::StaffUser>,
    pub request_id: Uuid,
}
#[derive(serde::Serialize, ToSchema)]
pub struct CleaningJobsResponse {
    pub jobs: Vec<admin_ops::CleaningJobRow>,
    pub request_id: Uuid,
}
#[derive(serde::Serialize, ToSchema)]
pub struct VisitsResponse {
    pub visits: Vec<admin_ops::VisitRow>,
    pub request_id: Uuid,
}
#[derive(Deserialize)]
pub struct TaskFilter {
    pub state: Option<String>,
    pub kind: Option<String>,
}

/// Dispatch board: staff tasks with optional state/kind filters.
#[utoipa::path(get, path = "/api/v1/admin/staff-tasks", responses((status = 200, body = StaffTasksResponse)))]
pub async fn staff_tasks(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Query(f): Query<TaskFilter>,
) -> Response {
    if let Err(r) = require_permission(&state, user, "ops.assign", None, None, id).await {
        return r;
    }
    match admin_ops::list_staff_tasks(&state.pool, f.state.as_deref(), f.kind.as_deref()).await {
        Ok(tasks) => Json(StaffTasksResponse {
            tasks,
            request_id: id.0,
        })
        .into_response(),
        Err(e) => map(e, id),
    }
}

/// Assignable staff directory for task-assignment pickers.
#[utoipa::path(get, path = "/api/v1/admin/staff", responses((status = 200, body = StaffDirectoryResponse)))]
pub async fn staff_directory(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
) -> Response {
    if let Err(r) = require_permission(&state, user, "ops.assign", None, None, id).await {
        return r;
    }
    match admin_ops::list_staff_directory(&state.pool).await {
        Ok(staff) => Json(StaffDirectoryResponse {
            staff,
            request_id: id.0,
        })
        .into_response(),
        Err(e) => map(e, id),
    }
}

/// Cleaning job list (dispatch board).
#[utoipa::path(get, path = "/api/v1/admin/cleaning-jobs", responses((status = 200, body = CleaningJobsResponse)))]
pub async fn cleaning_jobs(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
) -> Response {
    if let Err(r) = require_permission(&state, user, "ops.assign", None, None, id).await {
        return r;
    }
    match admin_ops::list_cleaning_jobs(&state.pool).await {
        Ok(jobs) => Json(CleaningJobsResponse {
            jobs,
            request_id: id.0,
        })
        .into_response(),
        Err(e) => map(e, id),
    }
}

/// Slot visits (delivery/pickup grouping view).
#[utoipa::path(get, path = "/api/v1/admin/visits", responses((status = 200, body = VisitsResponse)))]
pub async fn visits(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
) -> Response {
    if let Err(r) = require_permission(&state, user, "ops.assign", None, None, id).await {
        return r;
    }
    match admin_ops::list_visits(&state.pool).await {
        Ok(visits) => Json(VisitsResponse {
            visits,
            request_id: id.0,
        })
        .into_response(),
        Err(e) => map(e, id),
    }
}

macro_rules! scoped_list {
    ($name:ident, $perm:literal, $resp:ident, $field:ident, $path:literal, $call:expr) => {
        #[utoipa::path(get, path = $path, responses((status = 200, body = $resp)))]
        pub async fn $name(
            State(state): State<AppState>,
            Extension(id): Extension<RequestId>,
            user: AuthUser,
            Query(f): Query<TaskFilter>,
        ) -> Response {
            if let Err(r) = require_permission(&state, user, $perm, None, None, id).await {
                return r;
            }
            match $call(&state.pool, f.state.as_deref()).await {
                Ok($field) => Json($resp {
                    $field,
                    request_id: id.0,
                })
                .into_response(),
                Err(e) => map(e, id),
            }
        }
    };
}

#[derive(serde::Serialize, ToSchema)]
pub struct RefundsResponse {
    pub refunds: Vec<admin_ops::RefundRow>,
    pub request_id: Uuid,
}
#[derive(serde::Serialize, ToSchema)]
pub struct PayoutsResponse {
    pub payouts: Vec<admin_ops::PayoutRow>,
    pub request_id: Uuid,
}
#[derive(serde::Serialize, ToSchema)]
pub struct SettlementsResponse {
    pub settlements: Vec<admin_ops::SettlementRow>,
    pub request_id: Uuid,
}
#[derive(serde::Serialize, ToSchema)]
pub struct OrdersResponse {
    pub orders: Vec<admin_ops::OrderRow>,
    pub request_id: Uuid,
}

scoped_list!(
    refunds,
    "refund.execute",
    RefundsResponse,
    refunds,
    "/api/v1/admin/refunds",
    admin_ops::list_refunds
);
scoped_list!(
    payouts,
    "payout.execute",
    PayoutsResponse,
    payouts,
    "/api/v1/admin/payouts",
    admin_ops::list_payouts
);
scoped_list!(
    settlements_list,
    "refund.execute",
    SettlementsResponse,
    settlements,
    "/api/v1/admin/settlements",
    admin_ops::list_settlements
);
scoped_list!(
    orders_list,
    "order.view",
    OrdersResponse,
    orders,
    "/api/v1/admin/orders",
    admin_ops::list_orders_admin
);

#[derive(serde::Serialize, ToSchema)]
pub struct AdminOrderDetailResponse {
    pub order: Option<admin_ops::AdminOrderDetail>,
    pub request_id: Uuid,
}

/// Booking detail for the Ops Console — items, visits, payments, safe timeline.
/// PII-minimised: masked mobile only; no address snapshots or raw audit payloads.
#[utoipa::path(get, path = "/api/v1/admin/orders/{id}", params(("id" = Uuid, Path)), responses((status = 200, body = AdminOrderDetailResponse), (status = 404), (status = 403)))]
pub async fn order_detail(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Path(order_id): Path<Uuid>,
) -> Response {
    if let Err(r) = require_permission(&state, user, "order.view", None, None, id).await {
        return r;
    }
    match admin_ops::admin_order_detail(&state.pool, order_id).await {
        Ok(Some(order)) => Json(AdminOrderDetailResponse {
            order: Some(order),
            request_id: id.0,
        })
        .into_response(),
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({"error":"not_found","request_id":id.0})),
        )
            .into_response(),
        Err(e) => map(e, id),
    }
}

#[derive(serde::Serialize, ToSchema)]
pub struct PaymentReportResponse {
    pub payments: Vec<admin_ops::PaymentReportRow>,
    pub request_id: Uuid,
}

/// Business timezone for date-only report filters: Asia/Kolkata (UTC+5:30,
/// no DST) — same convention as analytics (docs/17).
fn ist_day_start_utc(d: chrono::NaiveDate) -> chrono::DateTime<chrono::Utc> {
    (d.and_hms_opt(0, 0, 0).unwrap() - chrono::Duration::minutes(330)).and_utc()
}

/// Parse a report date filter: RFC3339 stays precise; bare YYYY-MM-DD is an
/// IST calendar date. `next_day` yields the exclusive end bound.
fn parse_payment_dt(
    s: &Option<String>,
    next_day: bool,
) -> Result<Option<chrono::DateTime<chrono::Utc>>, ()> {
    let Some(raw) = s.as_deref() else {
        return Ok(None);
    };
    if let Ok(d) = chrono::DateTime::parse_from_rfc3339(raw) {
        return Ok(Some(d.with_timezone(&chrono::Utc)));
    }
    if let Ok(d) = chrono::NaiveDate::parse_from_str(raw, "%Y-%m-%d") {
        let d = if next_day {
            d + chrono::Duration::days(1)
        } else {
            d
        };
        return Ok(Some(ist_day_start_utc(d)));
    }
    Err(())
}

#[cfg(test)]
mod payment_dt_tests {
    use super::*;
    #[test]
    fn ist_date_boundaries() {
        // 2026-01-31 IST day = 2026-01-30 18:30Z .. 2026-01-31 18:30Z
        let from = parse_payment_dt(&Some("2026-01-31".into()), false)
            .unwrap()
            .unwrap();
        let to = parse_payment_dt(&Some("2026-01-31".into()), true)
            .unwrap()
            .unwrap();
        assert_eq!(from.to_rfc3339(), "2026-01-30T18:30:00+00:00");
        assert_eq!(to.to_rfc3339(), "2026-01-31T18:30:00+00:00");
        // malformed rejected
        assert!(parse_payment_dt(&Some("31/01/2026".into()), false).is_err());
        assert!(parse_payment_dt(&Some("2026-13-01".into()), false).is_err());
        // RFC3339 precise
        let rfc = parse_payment_dt(&Some("2026-01-31T10:00:00+05:30".into()), false)
            .unwrap()
            .unwrap();
        assert_eq!(rfc.to_rfc3339(), "2026-01-31T04:30:00+00:00");
    }

    #[test]
    fn cursor_pair_validation() {
        // both absent -> ok
        assert!(parse_payment_cursor(None, None).is_ok());
        // both present + valid -> ok
        let u = Uuid::new_v4();
        let r = parse_payment_cursor(Some("2026-01-31T10:00:00Z"), Some(&u.to_string())).unwrap();
        assert!(r.0.is_some() && r.1 == Some(u));
        // single-sided -> err
        assert!(parse_payment_cursor(Some("2026-01-31T10:00:00Z"), None).is_err());
        assert!(parse_payment_cursor(None, Some(&u.to_string())).is_err());
        // malformed -> err
        assert!(parse_payment_cursor(Some("not-a-date"), Some(&u.to_string())).is_err());
        assert!(parse_payment_cursor(Some("2026-01-31T10:00:00Z"), Some("bad-uuid")).is_err());
    }
}

/// Parse the keyset cursor pair: both absent -> (None,None); both present
/// and valid -> (Some,Some); anything else -> Err (caller returns 422).
fn parse_payment_cursor(
    at: Option<&str>,
    id: Option<&str>,
) -> Result<(Option<chrono::DateTime<chrono::Utc>>, Option<Uuid>), ()> {
    match (at, id) {
        (None, None) => Ok((None, None)),
        (Some(a), Some(b)) => {
            let at = chrono::DateTime::parse_from_rfc3339(a)
                .map(|d| d.with_timezone(&chrono::Utc))
                .map_err(|_| ())?;
            let cid = b.parse::<Uuid>().map_err(|_| ())?;
            Ok((Some(at), Some(cid)))
        }
        _ => Err(()),
    }
}

/// Transaction-level payment report — masked PII, provider name only.
#[utoipa::path(get, path = "/api/v1/admin/payment-report", params(
    ("from" = Option<String>, Query), ("to" = Option<String>, Query),
    ("state" = Option<String>, Query), ("provider" = Option<String>, Query),
    ("order" = Option<String>, Query), ("limit" = Option<i64>, Query),
    ("cursor_at" = Option<String>, Query), ("cursor_id" = Option<String>, Query)
), responses((status = 200, body = PaymentReportResponse), (status = 403), (status = 422)))]
pub async fn payment_report(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Query(f): Query<PaymentReportFilter>,
) -> Response {
    if let Err(r) = require_permission(&state, user, "finance.manage", None, None, id).await {
        return r;
    }
    // Same date semantics as the CSV export: bare YYYY-MM-DD is an IST
    // calendar date (docs/17); RFC3339 stays a precise instant.
    let (from, to) = match (
        parse_payment_dt(&f.from, false),
        parse_payment_dt(&f.to, true),
    ) {
        (Ok(a), Ok(b)) => (a, b),
        _ => return err("INVALID_DATE_FILTER", StatusCode::UNPROCESSABLE_ENTITY, id),
    };
    if let (Some(a), Some(b)) = (from, to)
        && a >= b
    {
        return err("INVALID_DATE_RANGE", StatusCode::UNPROCESSABLE_ENTITY, id);
    }
    let (cursor_at, cursor_id) =
        match parse_payment_cursor(f.cursor_at.as_deref(), f.cursor_id.as_deref()) {
            Ok(c) => c,
            Err(()) => return err("INVALID_CURSOR", StatusCode::UNPROCESSABLE_ENTITY, id),
        };
    match admin_ops::payment_report(
        &state.pool,
        from,
        to,
        f.state.as_deref(),
        f.provider.as_deref() == Some("configured"),
        f.order.as_deref(),
        cursor_at,
        cursor_id,
        f.limit.unwrap_or(500),
    )
    .await
    {
        Ok(payments) => Json(PaymentReportResponse {
            payments,
            request_id: id.0,
        })
        .into_response(),
        Err(e) => map(e, id),
    }
}

/// Server-side CSV export — streams all filtered rows in bounded pages.
/// Same filters/cursor contract as the JSON report; finance.manage only.
#[utoipa::path(get, path = "/api/v1/admin/payment-report/export", params(
    ("from" = Option<String>, Query), ("to" = Option<String>, Query),
    ("state" = Option<String>, Query), ("provider" = Option<String>, Query),
    ("order" = Option<String>, Query)
), responses((status = 200, description = "CSV download", content_type = "text/csv"), (status = 403), (status = 422)))]
pub async fn payment_report_export(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Query(f): Query<PaymentReportFilter>,
) -> Response {
    if let Err(r) = require_permission(&state, user, "finance.manage", None, None, id).await {
        return r;
    }
    let (from, to) = match (
        parse_payment_dt(&f.from, false),
        parse_payment_dt(&f.to, true),
    ) {
        (Ok(a), Ok(b)) => (a, b),
        _ => return err("INVALID_DATE_FILTER", StatusCode::UNPROCESSABLE_ENTITY, id),
    };
    if let (Some(a), Some(b)) = (from, to)
        && a >= b
    {
        return err("INVALID_DATE_FILTER", StatusCode::UNPROCESSABLE_ENTITY, id);
    }
    // Bounded export: page through ALL matching rows server-side, cap at
    // EXPORT_CAP; exceeding it is explicit via a trailing marker row.
    const EXPORT_CAP: usize = 50_000;
    const PAGE: i64 = 2000;
    let mut out = String::from(
        "payment_id,order_ref,customer_masked,amount_paise,state,provider,verified_by,created_at,captured_at\n",
    );
    let mut cursor_at: Option<chrono::DateTime<chrono::Utc>> = None;
    let mut cursor_id: Option<Uuid> = None;
    let mut total = 0usize;
    let mut truncated = false;
    loop {
        let rows = match admin_ops::payment_report(
            &state.pool,
            from,
            to,
            f.state.as_deref(),
            f.provider.as_deref() == Some("configured"),
            f.order.as_deref(),
            cursor_at,
            cursor_id,
            PAGE,
        )
        .await
        {
            Ok(r) => r,
            Err(e) => return map(e, id),
        };
        if rows.is_empty() {
            break;
        }
        for r in &rows {
            if total >= EXPORT_CAP {
                truncated = true;
                break;
            }
            let esc = |v: &str| v.replace('"', "\"\"");
            let opt = |v: &Option<String>| esc(v.as_deref().unwrap_or(""));
            out.push_str(&format!(
                "{},\"{}\",\"{}\",{},\"{}\",\"{}\",\"{}\",{},{}\n",
                r.id,
                opt(&r.order_ref),
                opt(&r.customer_mobile_masked),
                r.amount_paise,
                esc(&r.state),
                opt(&r.provider),
                opt(&r.verified_by),
                r.created_at,
                r.captured_at.map(|d| d.to_rfc3339()).unwrap_or_default()
            ));
            total += 1;
        }
        if truncated || rows.len() < PAGE as usize {
            break;
        }
        let last = rows.last().unwrap();
        cursor_at = Some(last.created_at);
        cursor_id = Some(last.id);
    }
    if truncated {
        out.push_str(&format!(
            "# TRUNCATED at {EXPORT_CAP} rows — refine filters for complete data\n"
        ));
    }
    (
        [
            (axum::http::header::CONTENT_TYPE, "text/csv; charset=utf-8"),
            (
                axum::http::header::CONTENT_DISPOSITION,
                "attachment; filename=payment-report.csv",
            ),
        ],
        out,
    )
        .into_response()
}

#[derive(serde::Deserialize, ToSchema)]
pub struct PaymentReportFilter {
    pub from: Option<String>,
    pub to: Option<String>,
    pub state: Option<String>,
    pub provider: Option<String>,
    pub order: Option<String>,
    pub limit: Option<i64>,
    pub cursor_at: Option<String>,
    pub cursor_id: Option<String>,
}

// ---- Worker control plane (megaplan P3) ----

#[derive(serde::Serialize, ToSchema)]
pub struct WorkerHealthResponse {
    pub health: admin_ops::WorkerHealth,
    pub request_id: Uuid,
}
#[derive(serde::Serialize, ToSchema)]
pub struct WorkerQueueResponse {
    pub items: Vec<admin_ops::WorkerQueueRow>,
    pub request_id: Uuid,
}
#[derive(serde::Deserialize, ToSchema)]
pub struct WorkerPauseRequest {
    pub scope: String,
    pub reason: String,
}
#[derive(serde::Deserialize, ToSchema)]
pub struct WorkerRetryRequest {
    pub reason: String,
}

#[utoipa::path(get, path = "/api/v1/admin/workers/health", responses((status = 200, body = WorkerHealthResponse), (status = 403)))]
pub async fn workers_health(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
) -> Response {
    if let Err(r) = require_permission(&state, user, "worker.view", None, None, id).await {
        return r;
    }
    match admin_ops::worker_health(&state.pool).await {
        Ok(health) => Json(WorkerHealthResponse {
            health,
            request_id: id.0,
        })
        .into_response(),
        Err(e) => map(e, id),
    }
}

#[utoipa::path(get, path = "/api/v1/admin/workers/queue", params(("state" = Option<String>, Query), ("limit" = Option<i64>, Query)), responses((status = 200, body = WorkerQueueResponse), (status = 403)))]
pub async fn workers_queue(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Query(f): Query<WorkerQueueFilter>,
) -> Response {
    if let Err(r) = require_permission(&state, user, "worker.view", None, None, id).await {
        return r;
    }
    match admin_ops::worker_queue(&state.pool, f.state.as_deref(), f.limit.unwrap_or(100)).await {
        Ok(items) => Json(WorkerQueueResponse {
            items,
            request_id: id.0,
        })
        .into_response(),
        Err(e) => map(e, id),
    }
}
#[derive(serde::Deserialize, ToSchema)]
pub struct WorkerQueueFilter {
    pub state: Option<String>,
    pub limit: Option<i64>,
}

#[utoipa::path(post, path = "/api/v1/admin/workers/pause", request_body = WorkerPauseRequest, responses((status = 200), (status = 403), (status = 404), (status = 422)))]
pub async fn workers_pause(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Json(body): Json<WorkerPauseRequest>,
) -> Response {
    if let Err(r) = require_permission(&state, user, "worker.control", None, None, id).await {
        return r;
    }
    if body.reason.trim().is_empty() {
        return err("REASON_REQUIRED", StatusCode::UNPROCESSABLE_ENTITY, id);
    }
    match admin_ops::set_worker_control(
        &state.pool,
        &body.scope,
        true,
        Some(body.reason.trim()),
        user.0,
    )
    .await
    {
        Ok(true) => {
            let _ = sqlx::query("INSERT INTO audit_events (actor_id,event_type,aggregate_id,payload) VALUES ($1,'worker.pause',NULL,$2)")
                .bind(user.0).bind(serde_json::json!({"scope":body.scope,"reason":body.reason})).execute(&state.pool).await;
            Json(serde_json::json!({"paused":true,"scope":body.scope,"request_id":id.0}))
                .into_response()
        }
        Ok(false) => err("UNKNOWN_SCOPE", StatusCode::NOT_FOUND, id),
        Err(e) => map(e, id),
    }
}

#[utoipa::path(post, path = "/api/v1/admin/workers/resume", request_body = WorkerPauseRequest, responses((status = 200), (status = 403), (status = 404)))]
pub async fn workers_resume(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Json(body): Json<WorkerPauseRequest>,
) -> Response {
    if let Err(r) = require_permission(&state, user, "worker.control", None, None, id).await {
        return r;
    }
    match admin_ops::set_worker_control(&state.pool, &body.scope, false, None, user.0).await {
        Ok(true) => {
            let _ = sqlx::query("INSERT INTO audit_events (actor_id,event_type,aggregate_id,payload) VALUES ($1,'worker.resume',NULL,$2)")
                .bind(user.0).bind(serde_json::json!({"scope":body.scope})).execute(&state.pool).await;
            Json(serde_json::json!({"paused":false,"scope":body.scope,"request_id":id.0}))
                .into_response()
        }
        Ok(false) => err("UNKNOWN_SCOPE", StatusCode::NOT_FOUND, id),
        Err(e) => map(e, id),
    }
}

#[utoipa::path(post, path = "/api/v1/admin/workers/dead-letters/{id}/retry", request_body = WorkerRetryRequest, responses((status = 200), (status = 403), (status = 404), (status = 409)))]
pub async fn workers_dlq_retry(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Path(item_id): Path<Uuid>,
    Json(body): Json<WorkerRetryRequest>,
) -> Response {
    if let Err(r) = require_permission(&state, user, "worker.control", None, None, id).await {
        return r;
    }
    if body.reason.trim().is_empty() {
        return err("REASON_REQUIRED", StatusCode::UNPROCESSABLE_ENTITY, id);
    }
    match admin_ops::retry_dead_letter(&state.pool, item_id, user.0, body.reason.trim()).await {
        Ok(Ok(true)) => Json(serde_json::json!({"retried":true,"request_id":id.0})).into_response(),
        Ok(Ok(false)) => err("NOT_DEAD_OR_LEASED", StatusCode::CONFLICT, id),
        Ok(Err(())) => err("MANUAL_RESOLUTION_REQUIRED", StatusCode::CONFLICT, id),
        Err(e) => map(e, id),
    }
}

// ---- Landing CMS admin (megaplan P4) ----

#[derive(serde::Serialize, ToSchema)]
pub struct LandingSectionsResponse {
    pub sections: Vec<admin_ops::LandingSection>,
    pub request_id: Uuid,
}
#[derive(serde::Serialize, ToSchema)]
pub struct LandingSectionResponse {
    pub section: Option<admin_ops::LandingSection>,
    pub request_id: Uuid,
}
#[derive(serde::Serialize, ToSchema)]
pub struct LandingVersionsResponse {
    pub versions: Vec<admin_ops::LandingSectionVersion>,
    pub request_id: Uuid,
}
#[derive(serde::Deserialize, ToSchema)]
pub struct LandingSaveRequest {
    pub payload: serde_json::Value,
    pub expected_version: i32,
}
#[derive(serde::Deserialize, ToSchema)]
pub struct LandingStatusRequest {
    pub status: String,
}
#[derive(serde::Deserialize, ToSchema)]
pub struct LandingRollbackRequest {
    pub version: i32,
    pub reason: String,
}

#[utoipa::path(get, path = "/api/v1/admin/landing", responses((status = 200, body = LandingSectionsResponse), (status = 403)))]
pub async fn landing_list(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
) -> Response {
    if let Err(r) = require_permission(&state, user, "content.manage", None, None, id).await {
        return r;
    }
    match admin_ops::landing_list(&state.pool).await {
        Ok(sections) => Json(LandingSectionsResponse {
            sections,
            request_id: id.0,
        })
        .into_response(),
        Err(e) => map(e, id),
    }
}

#[utoipa::path(put, path = "/api/v1/admin/landing/{key}", request_body = LandingSaveRequest, responses((status = 200), (status = 403), (status = 409)))]
pub async fn landing_save(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Path(key): Path<String>,
    Json(body): Json<LandingSaveRequest>,
) -> Response {
    if let Err(r) = require_permission(&state, user, "content.manage", None, None, id).await {
        return r;
    }
    match admin_ops::landing_save(
        &state.pool,
        &key,
        &body.payload,
        body.expected_version,
        user.0,
    )
    .await
    {
        Ok(Ok(v)) => Json(serde_json::json!({"version":v,"request_id":id.0})).into_response(),
        Ok(Err(())) => err("VERSION_CONFLICT_OR_INVALID", StatusCode::CONFLICT, id),
        Err(e) => map(e, id),
    }
}

#[utoipa::path(post, path = "/api/v1/admin/landing/{key}/status", request_body = LandingStatusRequest, responses((status = 200), (status = 403), (status = 404)))]
pub async fn landing_status(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Path(key): Path<String>,
    Json(body): Json<LandingStatusRequest>,
) -> Response {
    if let Err(r) = require_permission(&state, user, "content.manage", None, None, id).await {
        return r;
    }
    if !["draft", "published", "unpublished"].contains(&body.status.as_str()) {
        return err("INVALID_STATUS", StatusCode::UNPROCESSABLE_ENTITY, id);
    }
    match admin_ops::landing_set_status(&state.pool, &key, &body.status, user.0).await {
        Ok(true) => Json(serde_json::json!({"ok":true,"request_id":id.0})).into_response(),
        Ok(false) => err("NOT_FOUND", StatusCode::NOT_FOUND, id),
        Err(e) => map(e, id),
    }
}

#[utoipa::path(get, path = "/api/v1/admin/landing/{key}/versions", responses((status = 200, body = LandingVersionsResponse), (status = 403)))]
pub async fn landing_versions(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Path(key): Path<String>,
) -> Response {
    if let Err(r) = require_permission(&state, user, "content.manage", None, None, id).await {
        return r;
    }
    match admin_ops::landing_versions(&state.pool, &key).await {
        Ok(versions) => Json(LandingVersionsResponse {
            versions,
            request_id: id.0,
        })
        .into_response(),
        Err(e) => map(e, id),
    }
}

#[utoipa::path(post, path = "/api/v1/admin/landing/{key}/rollback", request_body = LandingRollbackRequest, responses((status = 200), (status = 403), (status = 404)))]
pub async fn landing_rollback(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Path(key): Path<String>,
    Json(body): Json<LandingRollbackRequest>,
) -> Response {
    if let Err(r) = require_permission(&state, user, "content.manage", None, None, id).await {
        return r;
    }
    let reason = body.reason.trim();
    if reason.is_empty() {
        return err("REASON_REQUIRED", StatusCode::UNPROCESSABLE_ENTITY, id);
    }
    if reason.chars().count() > 500 {
        return err("REASON_TOO_LONG", StatusCode::UNPROCESSABLE_ENTITY, id);
    }
    match admin_ops::landing_rollback(&state.pool, &key, body.version, user.0, reason).await {
        Ok(true) => Json(serde_json::json!({"ok":true,"request_id":id.0})).into_response(),
        Ok(false) => err("VERSION_NOT_FOUND", StatusCode::NOT_FOUND, id),
        Err(e) => map(e, id),
    }
}

// ---- Unit calendar (megaplan P5) ----

#[derive(serde::Serialize, ToSchema)]
pub struct UnitCalendarResponse {
    pub entries: Vec<admin_ops::UnitCalendarEntry>,
    pub request_id: Uuid,
}

#[utoipa::path(get, path = "/api/v1/admin/units/{id}/calendar", params(("id" = Uuid, Path), ("from" = String, Query), ("to" = String, Query)), responses((status = 200, body = UnitCalendarResponse), (status = 403), (status = 422)))]
pub async fn unit_calendar(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Path(unit_id): Path<Uuid>,
    Query(f): Query<UnitCalendarFilter>,
) -> Response {
    if let Err(r) = require_permission(&state, user, "order.view", None, None, id).await {
        return r;
    }
    let parse = |s: &Option<String>| {
        s.as_deref()
            .and_then(|v| chrono::DateTime::parse_from_rfc3339(v).ok())
            .map(|d| d.with_timezone(&chrono::Utc))
    };
    let (Some(from), Some(to)) = (parse(&f.from), parse(&f.to)) else {
        return err("INVALID_RANGE", StatusCode::UNPROCESSABLE_ENTITY, id);
    };
    if to <= from {
        return err("INVALID_RANGE", StatusCode::UNPROCESSABLE_ENTITY, id);
    }
    match admin_ops::unit_calendar(&state.pool, unit_id, from, to).await {
        Ok(entries) => Json(UnitCalendarResponse {
            entries,
            request_id: id.0,
        })
        .into_response(),
        Err(e) => map(e, id),
    }
}
#[derive(serde::Deserialize, ToSchema)]
pub struct UnitCalendarFilter {
    pub from: Option<String>,
    pub to: Option<String>,
}

#[derive(serde::Serialize, ToSchema)]
pub struct PartnerApplicationsResponse {
    pub applications: Vec<admin_ops::PartnerApplicationRow>,
    pub request_id: Uuid,
}
#[derive(serde::Serialize, ToSchema)]
pub struct IdentitySubmissionsResponse {
    pub submissions: Vec<admin_ops::IdentitySubmissionRow>,
    pub request_id: Uuid,
}

/// Compliance queue: partner registration applications.
#[utoipa::path(get, path = "/api/v1/admin/partner-applications", responses((status = 200, body = PartnerApplicationsResponse)))]
pub async fn partner_applications_list(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Query(f): Query<TaskFilter>,
) -> Response {
    if let Err(r) = require_permission(&state, user, "compliance.review", None, None, id).await {
        return r;
    }
    match admin_ops::list_partner_applications(&state.pool, f.state.as_deref()).await {
        Ok(applications) => Json(PartnerApplicationsResponse {
            applications,
            request_id: id.0,
        })
        .into_response(),
        Err(e) => map(e, id),
    }
}

/// Identity-review queue: submissions pending/approved/rejected.
#[utoipa::path(get, path = "/api/v1/admin/identity-submissions", responses((status = 200, body = IdentitySubmissionsResponse)))]
pub async fn identity_submissions_list(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Query(f): Query<TaskFilter>,
) -> Response {
    if let Err(r) = require_permission(&state, user, "identity.review", None, None, id).await {
        return r;
    }
    match admin_ops::list_identity_submissions(&state.pool, f.state.as_deref()).await {
        Ok(submissions) => Json(IdentitySubmissionsResponse {
            submissions,
            request_id: id.0,
        })
        .into_response(),
        Err(e) => map(e, id),
    }
}

#[derive(serde::Serialize, ToSchema)]
pub struct ListingApplicationsResponse {
    pub applications: Vec<admin_ops::ListingApplicationRow>,
    pub request_id: Uuid,
}
#[derive(serde::Serialize, ToSchema)]
pub struct OffersResponse {
    pub offers: Vec<admin_ops::OfferRow>,
    pub request_id: Uuid,
}

/// Valuation desk: listing applications pipeline.
#[utoipa::path(get, path = "/api/v1/admin/listing-applications", responses((status = 200, body = ListingApplicationsResponse)))]
pub async fn listing_applications_list(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Query(f): Query<TaskFilter>,
) -> Response {
    if let Err(r) = require_permission(&state, user, "valuation.review", None, None, id).await {
        return r;
    }
    match admin_ops::list_listing_applications(&state.pool, f.state.as_deref()).await {
        Ok(applications) => Json(ListingApplicationsResponse {
            applications,
            request_id: id.0,
        })
        .into_response(),
        Err(e) => map(e, id),
    }
}

#[derive(serde::Serialize, ToSchema)]
pub struct ListingApplicationDetailResponse {
    pub application: admin_ops::ListingApplicationDetail,
    pub request_id: Uuid,
}

/// Catalog/publication queue: one application's decision context.
#[utoipa::path(get, path = "/api/v1/admin/listing-applications/{id}", responses((status = 200, body = ListingApplicationDetailResponse)))]
pub async fn listing_application_detail(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Path(app): Path<Uuid>,
) -> Response {
    if let Err(r) = require_permission(&state, user, "valuation.review", None, None, id).await {
        return r;
    }
    match admin_ops::get_listing_application(&state.pool, app).await {
        Ok(Some(application)) => Json(ListingApplicationDetailResponse {
            application,
            request_id: id.0,
        })
        .into_response(),
        Ok(None) => err("NOT_FOUND", StatusCode::NOT_FOUND, id),
        Err(e) => map(e, id),
    }
}

/// Valuation desk: offers issued against applications.
#[utoipa::path(get, path = "/api/v1/admin/offers", responses((status = 200, body = OffersResponse)))]
pub async fn offers_list(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Query(f): Query<TaskFilter>,
) -> Response {
    if let Err(r) = require_permission(&state, user, "valuation.review", None, None, id).await {
        return r;
    }
    match admin_ops::list_offers_admin(&state.pool, f.state.as_deref()).await {
        Ok(offers) => Json(OffersResponse {
            offers,
            request_id: id.0,
        })
        .into_response(),
        Err(e) => map(e, id),
    }
}

#[derive(serde::Serialize, ToSchema)]
pub struct ListingsResponse {
    pub listings: Vec<admin_ops::ListingRow>,
    pub request_id: Uuid,
}
#[derive(serde::Serialize, ToSchema)]
pub struct UnitsResponse {
    pub units: Vec<admin_ops::UnitRow>,
    pub request_id: Uuid,
}

/// Catalog module: published listings with latest terms.
#[utoipa::path(get, path = "/api/v1/admin/listings", responses((status = 200, body = ListingsResponse)))]
pub async fn listings_list(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Query(f): Query<TaskFilter>,
) -> Response {
    if let Err(r) = require_permission(&state, user, "publication.approve", None, None, id).await {
        return r;
    }
    match admin_ops::list_listings_admin(&state.pool, f.state.as_deref()).await {
        Ok(listings) => Json(ListingsResponse {
            listings,
            request_id: id.0,
        })
        .into_response(),
        Err(e) => map(e, id),
    }
}

#[derive(Deserialize, ToSchema)]
pub struct ListingStateRequest {
    pub action: String,
}

/// Catalog module: PAUSE/RESUME/SUSPEND a listing's publication state.
#[utoipa::path(patch, path = "/api/v1/admin/listings/{id}", request_body = ListingStateRequest, responses((status = 200)))]
pub async fn set_listing_state(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Path(listing): Path<Uuid>,
    Json(body): Json<ListingStateRequest>,
) -> Response {
    if let Err(r) = require_permission(&state, user, "catalog.manage", None, None, id).await {
        return r;
    }
    match admin_ops::set_listing_state(&state.pool, listing, &body.action, user.0).await {
        Ok(state) => Json(
            serde_json::json!({"listing_id":listing,"publication_state":state,"request_id":id.0}),
        )
        .into_response(),
        Err(e) => map(e, id),
    }
}

#[derive(serde::Serialize, ToSchema)]
pub struct ListingDetailResponse {
    pub listing: admin_ops::ListingDetail,
    pub request_id: Uuid,
}

/// Catalog module: one listing with terms, commitment and inventory rollup.
#[utoipa::path(get, path = "/api/v1/admin/listings/{id}", responses((status = 200, body = ListingDetailResponse)))]
pub async fn listing_detail(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Path(listing): Path<Uuid>,
) -> Response {
    if let Err(r) = require_permission(&state, user, "catalog.manage", None, None, id).await {
        return r;
    }
    match admin_ops::get_listing_detail(&state.pool, listing).await {
        Ok(Some(listing)) => Json(ListingDetailResponse {
            listing,
            request_id: id.0,
        })
        .into_response(),
        Ok(None) => err("NOT_FOUND", StatusCode::NOT_FOUND, id),
        Err(e) => map(e, id),
    }
}

#[derive(Deserialize, ToSchema)]
pub struct CategoryRequest {
    pub name: String,
    pub parent_id: Option<Uuid>,
    pub measurement_rules: serde_json::Value,
}

#[derive(Deserialize, ToSchema)]
pub struct CategoryUpdate {
    pub name: Option<String>,
    pub parent_id: Option<Option<Uuid>>,
    pub measurement_rules: Option<serde_json::Value>,
}

/// Catalog module: create a category.
#[utoipa::path(post, path = "/api/v1/admin/categories", request_body = CategoryRequest, responses((status = 200)))]
pub async fn create_category(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Json(body): Json<CategoryRequest>,
) -> Response {
    if let Err(r) = require_permission(&state, user, "catalog.manage", None, None, id).await {
        return r;
    }
    match admin_ops::create_category(
        &state.pool,
        &body.name,
        body.parent_id,
        body.measurement_rules,
        user.0,
    )
    .await
    {
        Ok(cat) => Json(serde_json::json!({"category_id":cat,"request_id":id.0})).into_response(),
        Err(e) => map(e, id),
    }
}

/// Catalog module: rename/re-parent a category or change its rules.
#[utoipa::path(patch, path = "/api/v1/admin/categories/{id}", request_body = CategoryUpdate, responses((status = 200)))]
pub async fn update_category(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Path(cat): Path<Uuid>,
    Json(body): Json<CategoryUpdate>,
) -> Response {
    if let Err(r) = require_permission(&state, user, "catalog.manage", None, None, id).await {
        return r;
    }
    match admin_ops::update_category(
        &state.pool,
        cat,
        body.name.as_deref(),
        body.parent_id,
        body.measurement_rules,
        user.0,
    )
    .await
    {
        Ok(()) => Json(serde_json::json!({"category_id":cat,"request_id":id.0})).into_response(),
        Err(e) => map(e, id),
    }
}

#[derive(Deserialize, ToSchema)]
pub struct DesignRequest {
    pub category_id: Uuid,
    pub name: String,
}

/// Catalog module: create a design under a category.
#[utoipa::path(post, path = "/api/v1/admin/designs", request_body = DesignRequest, responses((status = 200)))]
pub async fn create_design(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Json(body): Json<DesignRequest>,
) -> Response {
    if let Err(r) = require_permission(&state, user, "catalog.manage", None, None, id).await {
        return r;
    }
    match admin_ops::create_design(&state.pool, body.category_id, &body.name, user.0).await {
        Ok(design) => {
            Json(serde_json::json!({"design_id":design,"request_id":id.0})).into_response()
        }
        Err(e) => map(e, id),
    }
}

/// Catalog module: rename a design.
#[utoipa::path(patch, path = "/api/v1/admin/designs/{id}", responses((status = 200)))]
pub async fn update_design(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Path(design): Path<Uuid>,
    Json(body): Json<DesignRequest>,
) -> Response {
    if let Err(r) = require_permission(&state, user, "catalog.manage", None, None, id).await {
        return r;
    }
    match admin_ops::update_design(&state.pool, design, &body.name, user.0).await {
        Ok(()) => Json(serde_json::json!({"design_id":design,"request_id":id.0})).into_response(),
        Err(e) => map(e, id),
    }
}

/// Catalog module: physical garment units.
#[utoipa::path(get, path = "/api/v1/admin/units", responses((status = 200, body = UnitsResponse)))]
pub async fn units_list(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Query(f): Query<TaskFilter>,
) -> Response {
    if let Err(r) = require_permission(&state, user, "publication.approve", None, None, id).await {
        return r;
    }
    match admin_ops::list_units_admin(&state.pool, f.state.as_deref()).await {
        Ok(units) => Json(UnitsResponse {
            units,
            request_id: id.0,
        })
        .into_response(),
        Err(e) => map(e, id),
    }
}

#[derive(Deserialize, ToSchema)]
pub struct VariantRequest {
    pub listing_id: Uuid,
    pub size_label: String,
    pub measurements: serde_json::Value,
}

/// Measurements must be a flat object of positive finite numbers (cm).
/// Rejects NaN/Infinity (impossible in JSON but guarded), zero, negatives,
/// and non-numeric values like "." or ".." which would serialize as null.
/// Keys are limited to MAX_MEASUREMENT_KEY_CHARS Unicode scalar values.
const MAX_MEASUREMENT_KEY_CHARS: usize = 40;

fn validate_measurements(v: &serde_json::Value, id: RequestId) -> Option<Response> {
    let Some(obj) = v.as_object() else {
        return Some(ApiError::response(
            "INVALID_MEASUREMENTS",
            StatusCode::UNPROCESSABLE_ENTITY,
            id,
        ));
    };
    for (k, val) in obj {
        let ok = val.as_f64().is_some_and(|n| n.is_finite() && n > 0.0);
        if !ok || k.trim().is_empty() || k.chars().count() > MAX_MEASUREMENT_KEY_CHARS {
            return Some(ApiError::response(
                "INVALID_MEASUREMENTS",
                StatusCode::UNPROCESSABLE_ENTITY,
                id,
            ));
        }
    }
    None
}

/// Catalog module: create a size variant under a listing.
#[utoipa::path(post, path = "/api/v1/admin/variants", request_body = VariantRequest, responses((status = 200)))]
pub async fn create_variant(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Json(body): Json<VariantRequest>,
) -> Response {
    if let Err(r) = require_permission(&state, user, "catalog.manage", None, None, id).await {
        return r;
    }
    if let Some(r) = validate_measurements(&body.measurements, id) {
        return r;
    }
    match admin_ops::create_variant(
        &state.pool,
        body.listing_id,
        &body.size_label,
        body.measurements,
        user.0,
    )
    .await
    {
        Ok(variant) => {
            Json(serde_json::json!({"variant_id":variant,"request_id":id.0})).into_response()
        }
        Err(e) => map(e, id),
    }
}

#[derive(Deserialize, ToSchema)]
pub struct UnitRequest {
    pub variant_id: Uuid,
    pub serial: String,
}

/// Catalog module: admit a physical garment unit under a variant.
#[utoipa::path(post, path = "/api/v1/admin/units", request_body = UnitRequest, responses((status = 200)))]
pub async fn create_unit(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Json(body): Json<UnitRequest>,
) -> Response {
    if let Err(r) = require_permission(&state, user, "catalog.manage", None, None, id).await {
        return r;
    }
    match admin_ops::create_unit(&state.pool, body.variant_id, &body.serial, user.0).await {
        Ok(unit) => Json(serde_json::json!({"unit_id":unit,"request_id":id.0})).into_response(),
        Err(e) => map(e, id),
    }
}

#[derive(Deserialize, ToSchema)]
pub struct UnitUpdate {
    pub readiness: Option<String>,
    pub custody: Option<String>,
}

/// Catalog module: admin readiness/custody override on a unit.
#[utoipa::path(patch, path = "/api/v1/admin/units/{id}", request_body = UnitUpdate, responses((status = 200)))]
pub async fn update_unit(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Path(unit): Path<Uuid>,
    Json(body): Json<UnitUpdate>,
) -> Response {
    if let Err(r) = require_permission(&state, user, "catalog.manage", None, None, id).await {
        return r;
    }
    match admin_ops::update_unit(
        &state.pool,
        unit,
        body.readiness.as_deref(),
        body.custody.as_deref(),
        user.0,
    )
    .await
    {
        Ok(()) => Json(serde_json::json!({"unit_id":unit,"request_id":id.0})).into_response(),
        Err(e) => map(e, id),
    }
}

#[derive(serde::Serialize, ToSchema)]
pub struct UnitDetailResponse {
    pub unit: admin_ops::UnitDetail,
    pub request_id: Uuid,
}

/// Catalog module: one unit with variant/listing and active occupancy.
#[utoipa::path(get, path = "/api/v1/admin/units/{id}", responses((status = 200, body = UnitDetailResponse)))]
pub async fn unit_detail(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Path(unit): Path<Uuid>,
) -> Response {
    if let Err(r) = require_permission(&state, user, "catalog.manage", None, None, id).await {
        return r;
    }
    match admin_ops::get_unit_detail(&state.pool, unit).await {
        Ok(Some(unit)) => Json(UnitDetailResponse {
            unit,
            request_id: id.0,
        })
        .into_response(),
        Ok(None) => err("NOT_FOUND", StatusCode::NOT_FOUND, id),
        Err(e) => map(e, id),
    }
}

#[derive(serde::Serialize, ToSchema)]
pub struct CitiesResponse {
    pub cities: Vec<admin_ops::CityRow>,
    pub request_id: Uuid,
}
#[derive(serde::Serialize, ToSchema)]
pub struct PincodesResponse {
    pub pincodes: Vec<admin_ops::PincodeRow>,
    pub request_id: Uuid,
}
#[derive(serde::Serialize, ToSchema)]
pub struct SlotTemplatesResponse {
    pub templates: Vec<admin_ops::SlotTemplateRow>,
    pub request_id: Uuid,
}
#[derive(serde::Serialize, ToSchema)]
pub struct SlotInstancesResponse {
    pub instances: Vec<admin_ops::SlotInstanceRow>,
    pub request_id: Uuid,
}

/// Planning: active cities (picker data).
#[utoipa::path(get, path = "/api/v1/admin/cities", responses((status = 200, body = CitiesResponse)))]
pub async fn cities_list(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
) -> Response {
    if let Err(r) = require_permission(&state, user, "policy.manage", None, None, id).await {
        return r;
    }
    match admin_ops::list_cities_admin(&state.pool).await {
        Ok(cities) => Json(CitiesResponse {
            cities,
            request_id: id.0,
        })
        .into_response(),
        Err(e) => map(e, id),
    }
}

/// Planning: serviceable pincodes by city.
#[utoipa::path(get, path = "/api/v1/admin/pincodes", responses((status = 200, body = PincodesResponse)))]
pub async fn pincodes_list(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
) -> Response {
    if let Err(r) = require_permission(&state, user, "policy.manage", None, None, id).await {
        return r;
    }
    match admin_ops::list_pincodes(&state.pool).await {
        Ok(pincodes) => Json(PincodesResponse {
            pincodes,
            request_id: id.0,
        })
        .into_response(),
        Err(e) => map(e, id),
    }
}

/// Planning: slot templates by city/kind.
#[utoipa::path(get, path = "/api/v1/admin/slot-templates", responses((status = 200, body = SlotTemplatesResponse)))]
pub async fn slot_templates_list(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
) -> Response {
    if let Err(r) = require_permission(&state, user, "calendar.manage", None, None, id).await {
        return r;
    }
    match admin_ops::list_slot_templates(&state.pool).await {
        Ok(templates) => Json(SlotTemplatesResponse {
            templates,
            request_id: id.0,
        })
        .into_response(),
        Err(e) => map(e, id),
    }
}

/// Planning: upcoming slot instances with capacity usage.
#[utoipa::path(get, path = "/api/v1/admin/slot-instances", responses((status = 200, body = SlotInstancesResponse)))]
pub async fn slot_instances_list(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
) -> Response {
    if let Err(r) = require_permission(&state, user, "calendar.manage", None, None, id).await {
        return r;
    }
    match admin_ops::list_slot_instances(&state.pool).await {
        Ok(instances) => Json(SlotInstancesResponse {
            instances,
            request_id: id.0,
        })
        .into_response(),
        Err(e) => map(e, id),
    }
}

#[derive(serde::Serialize, ToSchema)]
pub struct InspectionsResponse {
    pub inspections: Vec<admin_ops::InspectionRow>,
    pub request_id: Uuid,
}
#[derive(Deserialize)]
pub struct OutcomeFilter {
    pub outcome: Option<String>,
}

/// Assessment module: recorded inspections with deduction rollups.
#[utoipa::path(get, path = "/api/v1/admin/inspections", responses((status = 200, body = InspectionsResponse)))]
pub async fn inspections_list(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Query(f): Query<OutcomeFilter>,
) -> Response {
    if let Err(r) = require_permission(&state, user, "inspection.review", None, None, id).await {
        return r;
    }
    match admin_ops::list_inspections(&state.pool, f.outcome.as_deref()).await {
        Ok(inspections) => Json(InspectionsResponse {
            inspections,
            request_id: id.0,
        })
        .into_response(),
        Err(e) => map(e, id),
    }
}

#[derive(serde::Serialize, ToSchema)]
pub struct AgreementVersionsResponse {
    pub agreements: Vec<admin_ops::AgreementVersionRow>,
    pub request_id: Uuid,
}
#[derive(serde::Serialize, ToSchema)]
pub struct PolicyVersionsResponse {
    pub versions: Vec<admin_ops::PolicyVersionRow>,
    pub request_id: Uuid,
}
#[derive(serde::Serialize, ToSchema)]
pub struct RenewalsResponse {
    pub renewals: Vec<admin_ops::RenewalRow>,
    pub request_id: Uuid,
}

/// Agreements module: immutable accepted-terms versions.
#[utoipa::path(get, path = "/api/v1/admin/agreements", responses((status = 200, body = AgreementVersionsResponse)))]
pub async fn agreements_list(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
) -> Response {
    if let Err(r) = require_permission(&state, user, "policy.manage", None, None, id).await {
        return r;
    }
    match admin_ops::list_agreement_versions(&state.pool).await {
        Ok(agreements) => Json(AgreementVersionsResponse {
            agreements,
            request_id: id.0,
        })
        .into_response(),
        Err(e) => map(e, id),
    }
}

/// Rules module: policy version history incl. provisional rows.
#[utoipa::path(get, path = "/api/v1/admin/policy-versions", responses((status = 200, body = PolicyVersionsResponse)))]
pub async fn policy_versions_list(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
) -> Response {
    if let Err(r) = require_permission(&state, user, "policy.manage", None, None, id).await {
        return r;
    }
    match admin_ops::list_policy_versions(&state.pool).await {
        Ok(versions) => Json(PolicyVersionsResponse {
            versions,
            request_id: id.0,
        })
        .into_response(),
        Err(e) => map(e, id),
    }
}

/// Renewals module: commitment renewal requests.
#[utoipa::path(get, path = "/api/v1/admin/renewals", responses((status = 200, body = RenewalsResponse)))]
pub async fn renewals_list(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Query(f): Query<TaskFilter>,
) -> Response {
    if let Err(r) = require_permission(&state, user, "policy.manage", None, None, id).await {
        return r;
    }
    match admin_ops::list_renewals(&state.pool, f.state.as_deref()).await {
        Ok(renewals) => Json(RenewalsResponse {
            renewals,
            request_id: id.0,
        })
        .into_response(),
        Err(e) => map(e, id),
    }
}

#[derive(serde::Serialize, ToSchema)]
pub struct TryonSessionsResponse {
    pub sessions: Vec<admin_ops::TryonSessionRow>,
    pub request_id: Uuid,
}
#[derive(serde::Serialize, ToSchema)]
pub struct NotificationsResponse {
    pub notifications: Vec<admin_ops::NotificationRow>,
    pub request_id: Uuid,
}
#[derive(serde::Serialize, ToSchema)]
pub struct NotificationTemplatesResponse {
    pub templates: Vec<admin_ops::NotificationTemplateRow>,
    pub request_id: Uuid,
}

/// Try-on module: session queue (feature-flagged module).
#[utoipa::path(get, path = "/api/v1/admin/tryon-sessions", responses((status = 200, body = TryonSessionsResponse)))]
pub async fn tryon_sessions_list(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Query(f): Query<TaskFilter>,
) -> Response {
    if let Err(r) = require_permission(&state, user, "ops.assign", None, None, id).await {
        return r;
    }
    match admin_ops::list_tryon_sessions(&state.pool, f.state.as_deref()).await {
        Ok(sessions) => Json(TryonSessionsResponse {
            sessions,
            request_id: id.0,
        })
        .into_response(),
        Err(e) => map(e, id),
    }
}

/// Messaging module: outbound notification queue.
#[utoipa::path(get, path = "/api/v1/admin/notifications", responses((status = 200, body = NotificationsResponse)))]
pub async fn notifications_list(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Query(f): Query<TaskFilter>,
) -> Response {
    if let Err(r) = require_permission(&state, user, "ops.assign", None, None, id).await {
        return r;
    }
    match admin_ops::list_notifications(&state.pool, f.state.as_deref()).await {
        Ok(notifications) => Json(NotificationsResponse {
            notifications,
            request_id: id.0,
        })
        .into_response(),
        Err(e) => map(e, id),
    }
}

/// Messaging module: template registry.
#[utoipa::path(get, path = "/api/v1/admin/notification-templates", responses((status = 200, body = NotificationTemplatesResponse)))]
pub async fn notification_templates_list(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
) -> Response {
    if let Err(r) = require_permission(&state, user, "ops.assign", None, None, id).await {
        return r;
    }
    match admin_ops::list_notification_templates(&state.pool).await {
        Ok(templates) => Json(NotificationTemplatesResponse {
            templates,
            request_id: id.0,
        })
        .into_response(),
        Err(e) => map(e, id),
    }
}

#[derive(serde::Serialize, ToSchema)]
pub struct CategoriesResponse {
    pub categories: Vec<admin_ops::CategoryRow>,
    pub request_id: Uuid,
}
#[derive(serde::Serialize, ToSchema)]
pub struct DesignsResponse {
    pub designs: Vec<admin_ops::DesignRow>,
    pub request_id: Uuid,
}
#[derive(serde::Serialize, ToSchema)]
pub struct VariantsResponse {
    pub variants: Vec<admin_ops::VariantRow>,
    pub request_id: Uuid,
}

/// Content module: category taxonomy.
#[utoipa::path(get, path = "/api/v1/admin/categories", responses((status = 200, body = CategoriesResponse)))]
pub async fn categories_list(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
) -> Response {
    if let Err(r) = require_permission(&state, user, "publication.approve", None, None, id).await {
        return r;
    }
    match admin_ops::list_categories(&state.pool).await {
        Ok(categories) => Json(CategoriesResponse {
            categories,
            request_id: id.0,
        })
        .into_response(),
        Err(e) => map(e, id),
    }
}

/// Content module: named designs per category.
#[utoipa::path(get, path = "/api/v1/admin/designs", responses((status = 200, body = DesignsResponse)))]
pub async fn designs_list(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
) -> Response {
    if let Err(r) = require_permission(&state, user, "publication.approve", None, None, id).await {
        return r;
    }
    match admin_ops::list_designs(&state.pool).await {
        Ok(designs) => Json(DesignsResponse {
            designs,
            request_id: id.0,
        })
        .into_response(),
        Err(e) => map(e, id),
    }
}

/// Content module: listing size variants.
#[utoipa::path(get, path = "/api/v1/admin/variants", responses((status = 200, body = VariantsResponse)))]
pub async fn variants_list(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
) -> Response {
    if let Err(r) = require_permission(&state, user, "publication.approve", None, None, id).await {
        return r;
    }
    match admin_ops::list_variants(&state.pool).await {
        Ok(variants) => Json(VariantsResponse {
            variants,
            request_id: id.0,
        })
        .into_response(),
        Err(e) => map(e, id),
    }
}

#[derive(serde::Serialize, ToSchema)]
pub struct AdminUsersResponse {
    pub users: Vec<admin_ops::AdminUserRow>,
    pub request_id: Uuid,
}
#[derive(serde::Serialize, ToSchema)]
pub struct RoleBindingsResponse {
    pub bindings: Vec<admin_ops::RoleBindingRow>,
    pub request_id: Uuid,
}
#[derive(serde::Serialize, ToSchema)]
pub struct RolesResponse {
    pub roles: Vec<admin_ops::RoleRow>,
    pub request_id: Uuid,
}
#[derive(serde::Serialize, ToSchema)]
pub struct AuditEventsResponse {
    pub events: Vec<admin_ops::AuditEventRow>,
    pub request_id: Uuid,
}
#[derive(Deserialize)]
pub struct EventTypeFilter {
    pub event_type: Option<String>,
}

/// Security module: staff users (admin.access — secrets never leave DB).
#[utoipa::path(get, path = "/api/v1/admin/users", responses((status = 200, body = AdminUsersResponse)))]
pub async fn admin_users_list(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
) -> Response {
    if let Err(r) = require_permission(&state, user, "admin.access", None, None, id).await {
        return r;
    }
    match admin_ops::list_admin_users(&state.pool).await {
        Ok(users) => Json(AdminUsersResponse {
            users,
            request_id: id.0,
        })
        .into_response(),
        Err(e) => map(e, id),
    }
}

/// Security module: role grants with city/boutique scope.
#[utoipa::path(get, path = "/api/v1/admin/role-bindings", responses((status = 200, body = RoleBindingsResponse)))]
pub async fn role_bindings_list(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
) -> Response {
    if let Err(r) = require_permission(&state, user, "admin.access", None, None, id).await {
        return r;
    }
    match admin_ops::list_role_bindings(&state.pool).await {
        Ok(bindings) => Json(RoleBindingsResponse {
            bindings,
            request_id: id.0,
        })
        .into_response(),
        Err(e) => map(e, id),
    }
}

/// Security module: role catalog.
#[utoipa::path(get, path = "/api/v1/admin/roles", responses((status = 200, body = RolesResponse)))]
pub async fn roles_list(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
) -> Response {
    if let Err(r) = require_permission(&state, user, "admin.access", None, None, id).await {
        return r;
    }
    match admin_ops::list_roles(&state.pool).await {
        Ok(roles) => Json(RolesResponse {
            roles,
            request_id: id.0,
        })
        .into_response(),
        Err(e) => map(e, id),
    }
}

/// Security module: append-only audit trail (payload withheld).
#[utoipa::path(get, path = "/api/v1/admin/audit-events", responses((status = 200, body = AuditEventsResponse)))]
pub async fn audit_events_list(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Query(f): Query<EventTypeFilter>,
) -> Response {
    if let Err(r) = require_permission(&state, user, "admin.access", None, None, id).await {
        return r;
    }
    match admin_ops::list_audit_events(&state.pool, f.event_type.as_deref()).await {
        Ok(events) => Json(AuditEventsResponse {
            events,
            request_id: id.0,
        })
        .into_response(),
        Err(e) => map(e, id),
    }
}

/// P0-02: uncommitted idempotency reservations for manual reconciliation —
/// status metadata only; request bodies/responses are never exposed.
#[utoipa::path(get, path = "/api/v1/admin/idempotency-records", responses((status = 200)))]
pub async fn idempotency_records_list(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
) -> Response {
    if let Err(r) = require_permission(&state, user, "admin.access", None, None, id).await {
        return r;
    }
    match dr_persistence::idempotency::list_stale(&state.pool, 30).await {
        Ok(records) => Json(serde_json::json!({
            "records": records.iter().map(|r| serde_json::json!({
                "actor_id": r.actor_id,
                "operation": r.operation,
                "key": r.key,
                "status_code": r.status_code,
                "age_secs": r.age_secs,
            })).collect::<Vec<_>>(),
            "request_id": id.0,
        }))
        .into_response(),
        Err(_) => ApiError::response("DATABASE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id),
    }
}

#[cfg(test)]
mod measurement_tests {
    use super::*;
    use serde_json::json;

    fn id() -> RequestId {
        RequestId(Uuid::nil())
    }

    #[test]
    fn valid_positive_decimals_accepted() {
        assert!(validate_measurements(&json!({"bust": 92.5, "waist": 74}), id()).is_none());
        assert!(validate_measurements(&json!({}), id()).is_none());
    }

    #[test]
    fn zero_negative_nonfinite_rejected() {
        for v in [
            json!({"bust": 0}),
            json!({"bust": -5}),
            json!({"bust": "abc"}),
            json!({"bust": null}),
            json!({"bust": true}),
            json!({"bust": [90]}),
            json!({"bust": {"x": 1}}),
        ] {
            assert!(
                validate_measurements(&v, id()).is_some(),
                "should reject {v}"
            );
        }
    }

    #[test]
    fn malformed_shapes_rejected() {
        assert!(validate_measurements(&json!(null), id()).is_some());
        assert!(validate_measurements(&json!("bust"), id()).is_some());
        assert!(validate_measurements(&json!([1, 2]), id()).is_some());
    }

    #[test]
    fn bad_keys_rejected() {
        assert!(validate_measurements(&json!({"": 90}), id()).is_some());
        assert!(validate_measurements(&json!({"k".repeat(41): 90}), id()).is_some());
        // exactly 40 chars ok, 41 rejected — counted as chars not bytes
        assert!(validate_measurements(&json!({"é".repeat(40): 90}), id()).is_none());
        assert!(validate_measurements(&json!({"é".repeat(41): 90}), id()).is_some());
    }
}

#[cfg(test)]
mod policy_request_tests {
    use super::*;

    #[test]
    fn max_rental_days_distinguishes_absent_null_value() {
        // absent -> None (leave unchanged)
        let r: PolicyRequest = serde_json::from_str("{}").unwrap();
        assert!(r.max_rental_days.is_none());
        // explicit null -> Some(None) (clear)
        let r: PolicyRequest = serde_json::from_str(r#"{"max_rental_days":null}"#).unwrap();
        assert_eq!(r.max_rental_days, Some(None));
        // value -> Some(Some(v))
        let r: PolicyRequest = serde_json::from_str(r#"{"max_rental_days":30}"#).unwrap();
        assert_eq!(r.max_rental_days, Some(Some(30)));
    }
}
