use crate::{ApiError, AppState, RequestId, access::AuthUser, access::require_permission};
use axum::{
    Extension, Json,
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use uuid::Uuid;

#[derive(Deserialize)]
pub struct WahaTestBody {
    pub mobile: String,
    #[serde(default)]
    pub text: Option<String>,
}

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
    let status = match waha.session_status().await {
        Ok(s) => s,
        Err(_) => "UNREACHABLE".into(),
    };
    Json(serde_json::json!({
        "session": waha.session,
        "status": status,
        "request_id": id.0
    }))
    .into_response()
}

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
