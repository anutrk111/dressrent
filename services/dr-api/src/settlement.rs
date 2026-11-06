use crate::{
    ApiError, AppState, RequestId,
    access::{AuthUser, require_permission},
};
use axum::{
    Extension, Json,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use dr_persistence::settlement::{self, SettlementError};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

fn err(code: &str, status: StatusCode, id: RequestId) -> Response {
    ApiError::response(code, status, id)
}
fn map(e: SettlementError, id: RequestId) -> Response {
    match e {
        SettlementError::NotFound => err("NOT_FOUND", StatusCode::NOT_FOUND, id),
        SettlementError::InvalidState => err("STATE_CONFLICT", StatusCode::CONFLICT, id),
        SettlementError::DeductionCap => err("DEDUCTION_EXCEEDS_DEPOSIT", StatusCode::CONFLICT, id),
        SettlementError::PayoutCap => err("PAYOUT_CAP_EXCEEDED", StatusCode::CONFLICT, id),
        SettlementError::Provider => err("PROVIDER_ERROR", StatusCode::BAD_GATEWAY, id),
        SettlementError::Database(_) => {
            err("DATABASE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id)
        }
    }
}
fn ok(v: serde_json::Value, id: RequestId) -> Response {
    let mut v = v;
    v["request_id"] = serde_json::json!(id.0);
    Json(v).into_response()
}

#[derive(Deserialize, ToSchema)]
pub struct DeductionInput {
    pub component: String,
    pub paise: i64,
}
#[derive(Deserialize, ToSchema)]
pub struct InspectionRequest {
    pub outcome: String,
    pub evidence: Vec<Uuid>,
    pub deductions: Vec<DeductionInput>,
}
#[derive(Deserialize, ToSchema)]
pub struct PayoutRequest {
    pub amount_paise: i64,
    pub business_ref: String,
}
#[derive(Serialize, ToSchema)]
pub struct InspectionResponse {
    pub inspection_id: Uuid,
    pub request_id: Uuid,
}
#[derive(Serialize, ToSchema)]
pub struct SettlementResponse {
    pub settlement_id: Uuid,
    pub request_id: Uuid,
}

/// Return inspection + deductions, capped at the funded deposit (BR-51).
#[utoipa::path(post, path = "/api/v1/order-items/{id}/inspections", request_body = InspectionRequest, responses((status = 200, body = InspectionResponse)))]
pub async fn record_inspection(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Path(item): Path<Uuid>,
    Json(body): Json<InspectionRequest>,
) -> Response {
    if let Err(r) = require_permission(&state, user, "inspection.review", None, None, id).await {
        return r;
    }
    let deductions: Vec<(&str, i64)> = body
        .deductions
        .iter()
        .map(|d| (d.component.as_str(), d.paise))
        .collect();
    match settlement::record_inspection(
        &state.pool,
        item,
        user.0,
        &body.outcome,
        &body.evidence,
        &deductions,
    )
    .await
    {
        Ok(inspection) => Json(InspectionResponse {
            inspection_id: inspection,
            request_id: id.0,
        })
        .into_response(),
        Err(e) => map(e, id),
    }
}

/// Settle an inspected item: owner share + deposit return ledger (BR-51).
#[utoipa::path(post, path = "/api/v1/order-items/{id}/settlement", responses((status = 200, body = SettlementResponse)))]
pub async fn create_settlement(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Path(item): Path<Uuid>,
) -> Response {
    if let Err(r) = require_permission(&state, user, "inspection.review", None, None, id).await {
        return r;
    }
    match settlement::create_settlement(&state.pool, item).await {
        Ok(settlement) => Json(SettlementResponse {
            settlement_id: settlement,
            request_id: id.0,
        })
        .into_response(),
        Err(e) => map(e, id),
    }
}

/// Reserve an owner payout — the provider call follows with business_ref as
/// the X-Payout-Idempotency key (docs/10 9.4).
#[utoipa::path(post, path = "/api/v1/settlements/{id}/payouts", request_body = PayoutRequest)]
pub async fn reserve_payout(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Path(settlement): Path<Uuid>,
    Json(body): Json<PayoutRequest>,
) -> Response {
    if let Err(r) = require_permission(&state, user, "payout.execute", None, None, id).await {
        return r;
    }
    match settlement::reserve_payout(
        &state.pool,
        settlement,
        body.amount_paise,
        &body.business_ref,
    )
    .await
    {
        Ok(payout) => ok(
            serde_json::json!({"payout_id":payout,"state":"RESERVED"}),
            id,
        ),
        Err(e) => map(e, id),
    }
}
