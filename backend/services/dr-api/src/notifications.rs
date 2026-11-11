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
use dr_persistence::notifications::{self, NotifyError};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use utoipa::ToSchema;
use uuid::Uuid;

fn err(code: &str, status: StatusCode, id: RequestId) -> Response {
    ApiError::response(code, status, id)
}
fn map(e: NotifyError, id: RequestId) -> Response {
    match e {
        NotifyError::NotFound => err("NOT_FOUND", StatusCode::NOT_FOUND, id),
        NotifyError::QuotaExceeded => err("QUOTA_EXCEEDED", StatusCode::CONFLICT, id),
        NotifyError::TryonDisabled => err("TRYON_DISABLED", StatusCode::FORBIDDEN, id),
        NotifyError::Channel => err("CHANNEL_ERROR", StatusCode::BAD_GATEWAY, id),
        NotifyError::Database(_) => {
            err("DATABASE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id)
        }
    }
}

#[derive(Deserialize, Serialize, ToSchema)]
pub struct NotifyRequest {
    pub template_key: String,
    pub recipient_user_id: Uuid,
    pub payload: serde_json::Value,
}
#[derive(Deserialize, Serialize, ToSchema)]
pub struct TryonRequest {
    pub source_media_id: Uuid,
    pub listing_id: Option<Uuid>,
}
#[derive(Serialize, ToSchema)]
pub struct TryonResponse {
    pub session_id: Uuid,
    pub state: String,
    pub request_id: Uuid,
}

#[utoipa::path(post, path = "/api/v1/notifications", request_body = NotifyRequest)]
pub async fn queue_notification(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    headers: HeaderMap,
    Json(body): Json<NotifyRequest>,
) -> Response {
    // Internal/staff only — customers never trigger arbitrary templates.
    if let Err(r) = require_permission(&state, user, "ops.assign", None, None, id).await {
        return r;
    }
    let bj = serde_json::to_value(&body).unwrap_or_default();
    idem::wrap(
        &state,
        user.0,
        "notifications.queue",
        &headers,
        &bj,
        id,
        || async {
            match notifications::queue_notification(
                &state.pool,
                &body.template_key,
                body.recipient_user_id,
                body.payload,
            )
            .await
            {
                Ok(n) => Ok((
                    StatusCode::OK,
                    serde_json::json!({"notification_id":n,"state":"QUEUED"}),
                )),
                Err(e) => Err(map(e, id)),
            }
        },
    )
    .await
}

#[utoipa::path(post, path = "/api/v1/tryon", request_body = TryonRequest, responses((status = 200, body = TryonResponse)))]
pub async fn request_tryon(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    headers: HeaderMap,
    Json(body): Json<TryonRequest>,
) -> Response {
    let enabled = std::env::var("FEATURE_TRYON")
        .map(|v| v == "true")
        .unwrap_or(false);
    let bj = serde_json::to_value(&body).unwrap_or_default();
    idem::wrap(
        &state,
        user.0,
        "tryon.request",
        &headers,
        &bj,
        id,
        || async {
            match notifications::request_tryon(
                &state.pool,
                user.0,
                body.source_media_id,
                body.listing_id,
                enabled,
            )
            .await
            {
                Ok(session) => Ok((
                    StatusCode::OK,
                    serde_json::json!({"session_id":session,"state":"QUEUED"}),
                )),
                Err(e) => Err(map(e, id)),
            }
        },
    )
    .await
}

#[utoipa::path(get, path = "/api/v1/tryon/{id}", responses((status = 200, body = TryonResponse)))]
pub async fn get_tryon(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Path(session): Path<Uuid>,
) -> Response {
    let row = sqlx::query("SELECT state,user_id FROM tryon_sessions WHERE id=$1")
        .bind(session)
        .fetch_optional(&state.pool)
        .await;
    match row {
        Ok(Some(r)) => {
            let owner: Uuid = r.get("user_id");
            if owner != user.0
                && let Err(resp) =
                    require_permission(&state, user, "order.view", None, None, id).await
            {
                return resp;
            }
            Json(TryonResponse {
                session_id: session,
                state: r.get("state"),
                request_id: id.0,
            })
            .into_response()
        }
        Ok(None) => err("NOT_FOUND", StatusCode::NOT_FOUND, id),
        Err(_) => err("DATABASE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id),
    }
}
