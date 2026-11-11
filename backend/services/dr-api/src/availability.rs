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
use dr_persistence::availability::{self, AvailabilityError};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

fn err(code: &str, status: StatusCode, id: RequestId) -> Response {
    ApiError::response(code, status, id)
}

#[derive(Deserialize, ToSchema)]
pub struct BlockRequest {
    pub range: String,
    pub reason: String,
}
#[derive(Serialize, ToSchema)]
pub struct AvailabilityResponse {
    pub unit_id: Uuid,
    pub bookable: bool,
    pub request_id: Uuid,
}

#[utoipa::path(post, path = "/api/v1/units/{id}/blocks", request_body = BlockRequest)]
pub async fn create_block(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Path(unit): Path<Uuid>,
    Json(body): Json<BlockRequest>,
) -> Response {
    if let Err(r) = require_permission(&state, user, "calendar.manage", None, None, id).await {
        return r;
    }
    match availability::create_block(&state.pool, unit, &body.range, user.0, &body.reason).await {
        Ok(()) => Json(serde_json::json!({"unit_id":unit,"blocked":true,"request_id":id.0}))
            .into_response(),
        Err(AvailabilityError::BlockException) => err(
            "BOOKING_PRESERVED_EXCEPTION_RECORDED",
            StatusCode::CONFLICT,
            id,
        ),
        Err(AvailabilityError::UnitConflict) => err("UNIT_UNAVAILABLE", StatusCode::CONFLICT, id),
        Err(_) => err("DATABASE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id),
    }
}

#[utoipa::path(get, path = "/api/v1/units/{id}/availability", responses((status = 200, body = AvailabilityResponse)))]
pub async fn check_availability(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    Path(unit): Path<Uuid>,
) -> Response {
    let now = chrono::Utc::now();
    let end = now + chrono::Duration::days(2);
    match availability::bookable(&state.pool, unit, &now.to_rfc3339(), &end.to_rfc3339()).await {
        Ok(bookable) => Json(AvailabilityResponse {
            unit_id: unit,
            bookable,
            request_id: id.0,
        })
        .into_response(),
        Err(_) => err("DATABASE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id),
    }
}

#[derive(Deserialize)]
pub struct SlotQuery {
    pub kind: String,
    pub days: Option<i64>,
}

/// Bookable delivery/pickup slots with remaining capacity (customer site).
#[utoipa::path(get, path = "/api/v1/slots")]
pub async fn list_slots(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    _user: AuthUser,
    Query(q): Query<SlotQuery>,
) -> Response {
    if !matches!(q.kind.as_str(), "DELIVERY" | "PICKUP") {
        return err("VALIDATION_FAILED", StatusCode::UNPROCESSABLE_ENTITY, id);
    }
    match availability::open_slots(&state.pool, &q.kind, q.days.unwrap_or(14)).await {
        Ok(slots) => Json(serde_json::json!({"slots":slots,"request_id":id.0})).into_response(),
        Err(_) => err("DATABASE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id),
    }
}
