use crate::{
    ApiError, AppState, RequestId,
    access::{AuthUser, require_permission},
    idem,
};
use axum::{
    Extension, Json,
    extract::{Path, State},
    http::HeaderMap,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use dr_persistence::ops::{self, OpsError};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

fn err(code: &str, status: StatusCode, id: RequestId) -> Response {
    ApiError::response(code, status, id)
}
fn map(e: OpsError, id: RequestId) -> Response {
    match e {
        OpsError::NotFound => err("NOT_FOUND", StatusCode::NOT_FOUND, id),
        OpsError::Forbidden => err("FORBIDDEN", StatusCode::FORBIDDEN, id),
        OpsError::InvalidTransition => err("INVALID_TRANSITION", StatusCode::CONFLICT, id),
        OpsError::InvalidState => err("STATE_CONFLICT", StatusCode::CONFLICT, id),
        OpsError::IdentityRequired => err("CUSTOMER_IDENTITY_REQUIRED", StatusCode::CONFLICT, id),
        OpsError::OtpRequired => err("OTP_REQUIRED", StatusCode::UNPROCESSABLE_ENTITY, id),
        OpsError::OtpInvalid => err("OTP_INVALID", StatusCode::UNPROCESSABLE_ENTITY, id),
        OpsError::OtpLocked => err("OTP_LOCKED", StatusCode::TOO_MANY_REQUESTS, id),
        OpsError::OtpManifest => err(
            "OTP_MANIFEST_MISMATCH",
            StatusCode::UNPROCESSABLE_ENTITY,
            id,
        ),
        OpsError::Database(_) => err("DATABASE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id),
    }
}

#[derive(Deserialize, Serialize, ToSchema)]
pub struct TaskRequest {
    pub kind: String,
    pub order_item_id: Option<Uuid>,
    pub unit_id: Option<Uuid>,
    pub visit_id: Option<Uuid>,
    pub assigned_to: Uuid,
}
#[derive(Deserialize, ToSchema)]
pub struct TaskCompleteRequest {
    pub to_custody: String,
    pub otp_challenge_id: Option<Uuid>,
    pub otp_code: Option<String>,
}
#[derive(Deserialize, ToSchema)]
pub struct TransferOtpRequest {
    pub to_custody: String,
}
#[derive(Deserialize, ToSchema)]
pub struct CleaningRequest {
    pub cleaner_name: String,
    pub unit_ids: Vec<Uuid>,
}
#[derive(Serialize, ToSchema)]
pub struct TaskResponse {
    pub task_id: Uuid,
    pub request_id: Uuid,
}
#[derive(Serialize, ToSchema)]
pub struct CustodyEventView {
    pub from_custody: String,
    pub to_custody: String,
    pub actor_id: Uuid,
}
#[derive(Serialize, ToSchema)]
pub struct CustodyChainResponse {
    pub events: Vec<CustodyEventView>,
    pub request_id: Uuid,
}

#[utoipa::path(post, path = "/api/v1/staff-tasks", request_body = TaskRequest, responses((status = 200, body = TaskResponse)))]
pub async fn assign_task(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    headers: HeaderMap,
    Json(body): Json<TaskRequest>,
) -> Response {
    if let Err(r) = require_permission(&state, user, "ops.assign", None, None, id).await {
        return r;
    }
    let bj = serde_json::to_value(&body).unwrap_or_default();
    idem::wrap(
        &state,
        user.0,
        "ops.assign_task",
        &headers,
        &bj,
        id,
        || async {
            match ops::assign_task(
                &state.pool,
                user.0,
                &body.kind,
                body.order_item_id,
                body.unit_id,
                body.visit_id,
                body.assigned_to,
            )
            .await
            {
                Ok(task) => Ok((StatusCode::OK, serde_json::json!({"task_id":task}))),
                Err(e) => Err(map(e, id)),
            }
        },
    )
    .await
}

#[utoipa::path(post, path = "/api/v1/staff-tasks/{id}/complete", request_body = TaskCompleteRequest)]
pub async fn complete_task(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Path(task): Path<Uuid>,
    Json(body): Json<TaskCompleteRequest>,
) -> Response {
    let otp = match (body.otp_challenge_id, body.otp_code.as_deref()) {
        (Some(c), Some(code)) => Some((c, code)),
        _ => None,
    };
    match ops::complete_task(
        &state.pool,
        task,
        user.0,
        &body.to_custody,
        otp,
        &state.signing_key,
    )
    .await
    {
        Ok(()) => Json(serde_json::json!({"task_id":task,"completed":true,"request_id":id.0}))
            .into_response(),
        Err(e) => map(e, id),
    }
}

#[utoipa::path(post, path = "/api/v1/staff-tasks/{id}/transfer-otp", request_body = TransferOtpRequest)]
/// Issue a manifest-bound transfer OTP to the counterparty (customer or
/// owner). The code is sent to the recipient — never returned here.
pub async fn transfer_otp(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Path(task): Path<Uuid>,
    Json(body): Json<TransferOtpRequest>,
) -> Response {
    let code = state
        .otp_fixed_code
        .clone()
        .unwrap_or_else(dr_persistence::crypto::random_otp);
    match ops::request_transfer_otp(
        &state.pool,
        task,
        user.0,
        &body.to_custody,
        &code,
        600,
        &state.signing_key,
    )
    .await
    {
        Ok((challenge, expires, created, mobile)) => {
            // Send only when this request created the challenge — a repeat
            // returns the live challenge whose code we no longer know.
            if created {
                if state.waha_transfer_otp {
                    let Some(waha) = &state.waha else {
                        let _ = ops::mark_transfer_delivery(&state.pool, challenge, false).await;
                        return err("DELIVERY_FAILED", StatusCode::SERVICE_UNAVAILABLE, id);
                    };
                    let digits: String = mobile.chars().filter(|c| c.is_ascii_digit()).collect();
                    let e164 = if digits.len() == 10 {
                        format!("91{digits}")
                    } else {
                        digits
                    };
                    let body = dr_persistence::whatsapp_outbound::transfer_otp_message(&code);
                    let idem = format!("transfer-otp:{challenge}");
                    let ctx = serde_json::json!({ "challenge_id": challenge });
                    match dr_persistence::whatsapp_outbound::enqueue(
                        &state.pool,
                        &idem,
                        &waha.session,
                        &e164,
                        &body,
                        "TRANSFER_OTP",
                        ctx,
                    )
                    .await
                    {
                        Ok(_) => {
                            let _ =
                                dr_persistence::whatsapp_outbound::mark_transfer_delivery_queued(
                                    &state.pool,
                                    challenge,
                                )
                                .await;
                        }
                        Err(_) => {
                            let _ =
                                ops::mark_transfer_delivery(&state.pool, challenge, false).await;
                            return err("DELIVERY_FAILED", StatusCode::SERVICE_UNAVAILABLE, id);
                        }
                    }
                } else {
                    match state.otp.send(&mobile, &code).await {
                        Ok(()) => {
                            let _ = ops::mark_transfer_delivery(&state.pool, challenge, true).await;
                        }
                        Err(_) => {
                            let _ =
                                ops::mark_transfer_delivery(&state.pool, challenge, false).await;
                            return err("DELIVERY_FAILED", StatusCode::SERVICE_UNAVAILABLE, id);
                        }
                    }
                }
            }
            Json(serde_json::json!({"challenge_id":challenge,"expires_at":expires.to_rfc3339(),"request_id":id.0}))
                .into_response()
        }
        Err(e) => map(e, id),
    }
}

#[utoipa::path(post, path = "/api/v1/cleaning-jobs", request_body = CleaningRequest)]
pub async fn dispatch_cleaning(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Json(body): Json<CleaningRequest>,
) -> Response {
    if let Err(r) = require_permission(&state, user, "ops.assign", None, None, id).await {
        return r;
    }
    match ops::dispatch_cleaning(&state.pool, user.0, &body.cleaner_name, &body.unit_ids).await {
        Ok(job) => Json(serde_json::json!({"job_id":job,"request_id":id.0})).into_response(),
        Err(e) => map(e, id),
    }
}

#[utoipa::path(post, path = "/api/v1/cleaning-jobs/{id}/return")]
pub async fn return_cleaning(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Path(job): Path<Uuid>,
) -> Response {
    if let Err(r) = require_permission(&state, user, "ops.execute", None, None, id).await {
        return r;
    }
    match ops::return_cleaning(&state.pool, job, user.0).await {
        Ok(()) => Json(serde_json::json!({"job_id":job,"returned":true,"request_id":id.0}))
            .into_response(),
        Err(e) => map(e, id),
    }
}

#[utoipa::path(get, path = "/api/v1/units/{id}/custody", responses((status = 200, body = CustodyChainResponse)))]
pub async fn custody_chain(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Path(unit): Path<Uuid>,
) -> Response {
    // Staff can view any unit's chain; partners see their own units.
    let owned: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM garment_units u JOIN variants v ON v.id=u.variant_id JOIN listings l ON l.id=v.listing_id JOIN partner_profiles p ON p.id=l.partner_profile_id WHERE u.id=$1 AND p.owner_user_id=$2)",
    )
    .bind(unit)
    .bind(user.0)
    .fetch_one(&state.pool)
    .await
    .unwrap_or(false);
    if !owned && let Err(r) = require_permission(&state, user, "order.view", None, None, id).await {
        return r;
    }
    match ops::custody_chain(&state.pool, unit).await {
        Ok(events) => Json(CustodyChainResponse {
            events: events
                .into_iter()
                .map(|(from_custody, to_custody, actor_id)| CustodyEventView {
                    from_custody,
                    to_custody,
                    actor_id,
                })
                .collect(),
            request_id: id.0,
        })
        .into_response(),
        Err(e) => map(e, id),
    }
}

/// Staff Mode: tasks assigned to the caller only.
#[utoipa::path(get, path = "/api/v1/me/staff-tasks")]
pub async fn my_tasks(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
) -> Response {
    match dr_persistence::order_ops::my_tasks(&state.pool, user.0).await {
        Ok(tasks) => Json(serde_json::json!({"tasks":tasks,"request_id":id.0})).into_response(),
        Err(_) => err("DATABASE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id),
    }
}
