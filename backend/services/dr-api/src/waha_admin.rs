use crate::{ApiError, AppState, RequestId, access::AuthUser, access::require_permission};
use axum::{
    Extension, Json,
    body::Body,
    extract::State,
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

#[derive(Deserialize, ToSchema)]
pub struct WahaTestBody {
    pub mobile: String,
    #[serde(default)]
    pub text: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub struct WahaStatusResponse {
    pub session: String,
    pub status: String,
    pub request_id: Uuid,
}

async fn waha_status_inner(
    waha: &dr_integrations::drivers::waha::WahaClient,
    id: RequestId,
) -> WahaStatusResponse {
    let status = match waha.session_status().await {
        Ok(s) => s,
        Err(_) => "UNREACHABLE".into(),
    };
    WahaStatusResponse {
        session: waha.session.clone(),
        status,
        request_id: id.0,
    }
}

#[utoipa::path(
    get,
    path = "/api/v1/admin/waha/status",
    responses(
        (status = 200, body = WahaStatusResponse),
        (status = 403, body = ApiError),
        (status = 503, body = ApiError),
    )
)]
pub async fn status(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
) -> Response {
    if let Err(r) = require_permission(&state, user, "integrations.manage", None, None, id).await {
        return r;
    }
    let Some(waha) = &state.waha else {
        return ApiError::response("WAHA_NOT_CONFIGURED", StatusCode::SERVICE_UNAVAILABLE, id);
    };
    Json(waha_status_inner(waha, id).await).into_response()
}

#[utoipa::path(
    post,
    path = "/api/v1/admin/waha/start",
    responses(
        (status = 200, body = WahaStatusResponse),
        (status = 403, body = ApiError),
        (status = 503, body = ApiError),
    )
)]
pub async fn start(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
) -> Response {
    if let Err(r) = require_permission(&state, user, "integrations.manage", None, None, id).await {
        return r;
    }
    let Some(waha) = &state.waha else {
        return ApiError::response("WAHA_NOT_CONFIGURED", StatusCode::SERVICE_UNAVAILABLE, id);
    };
    match waha.ensure_session_started().await {
        Ok(_) => Json(waha_status_inner(waha, id).await).into_response(),
        Err(_) => ApiError::response("WAHA_UNREACHABLE", StatusCode::SERVICE_UNAVAILABLE, id),
    }
}

#[utoipa::path(
    get,
    path = "/api/v1/admin/waha/qr",
    responses(
        (status = 200, description = "PNG pairing QR", content_type = "image/png"),
        (status = 409, body = ApiError),
        (status = 403, body = ApiError),
        (status = 503, body = ApiError),
    )
)]
pub async fn qr(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
) -> Response {
    if let Err(r) = require_permission(&state, user, "integrations.manage", None, None, id).await {
        return r;
    }
    let Some(waha) = &state.waha else {
        return ApiError::response("WAHA_NOT_CONFIGURED", StatusCode::SERVICE_UNAVAILABLE, id);
    };
    let status = match waha.session_status().await {
        Ok(s) => s,
        Err(_) => {
            return ApiError::response("WAHA_UNREACHABLE", StatusCode::SERVICE_UNAVAILABLE, id);
        }
    };
    if status != "SCAN_QR_CODE" {
        return ApiError::response("WAHA_QR_NOT_AVAILABLE", StatusCode::CONFLICT, id);
    }
    match waha.auth_qr_png().await {
        Ok(bytes) => Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, "image/png")
            .header(header::CACHE_CONTROL, "private, no-store")
            .body(Body::from(bytes))
            .unwrap()
            .into_response(),
        Err(_) => ApiError::response("WAHA_UNREACHABLE", StatusCode::SERVICE_UNAVAILABLE, id),
    }
}

#[utoipa::path(
    post,
    path = "/api/v1/admin/waha/test",
    request_body = WahaTestBody,
    responses(
        (status = 200, body = serde_json::Value),
        (status = 400, body = ApiError),
        (status = 403, body = ApiError),
        (status = 503, body = ApiError),
    )
)]
pub async fn test_message(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Json(body): Json<WahaTestBody>,
) -> Response {
    if let Err(r) = require_permission(&state, user, "integrations.manage", None, None, id).await {
        return r;
    }
    let Some(waha) = &state.waha else {
        return ApiError::response("WAHA_NOT_CONFIGURED", StatusCode::SERVICE_UNAVAILABLE, id);
    };
    let digits: String = body.mobile.chars().filter(|c| c.is_ascii_digit()).collect();
    if !(10..=15).contains(&digits.len()) {
        return ApiError::response("INVALID_REQUEST", StatusCode::BAD_REQUEST, id);
    }
    let text = body
        .text
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| "Outfixx WAHA administrator test — safe to ignore.".into());
    let key = format!("admin-test:{}", Uuid::new_v4());
    match dr_persistence::whatsapp_outbound::enqueue(
        &state.pool,
        &key,
        &waha.session,
        &digits,
        &text,
        "TEST",
        serde_json::json!({"requested_by": user.0}),
    )
    .await
    {
        Ok(msg_id) => Json(serde_json::json!({
            "queued": true,
            "message_id": msg_id,
            "request_id": id.0
        }))
        .into_response(),
        Err(_) => ApiError::response("DATABASE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id),
    }
}
