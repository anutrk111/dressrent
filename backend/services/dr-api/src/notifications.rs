use crate::{
    ApiError, AppState, RequestId,
    access::{AuthUser, require_permission},
    idem,
};
use axum::{
    Extension, Json,
    body::Bytes,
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

/// WhatsApp delivery-status webhook: verifies X-Hub-Signature-256 =
/// "sha256=" + hex HMAC-SHA256(app_secret, raw body) BEFORE parsing, then
/// stores the event durably. Fails closed when unconfigured. Meta retries
/// are deduplicated by payload hash downstream.
#[utoipa::path(post, path = "/api/v1/integrations/whatsapp/webhook")]
pub async fn whatsapp_webhook(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if body.len() > 256 * 1024 {
        return err("PAYLOAD_TOO_LARGE", StatusCode::PAYLOAD_TOO_LARGE, id);
    }
    let stored = match dr_persistence::integrations::get(&state.pool, "WHATSAPP").await {
        Ok(Some(c)) if c.provider == "meta_whatsapp" => c,
        _ => {
            return err(
                "WEBHOOK_NOT_CONFIGURED",
                StatusCode::SERVICE_UNAVAILABLE,
                id,
            );
        }
    };
    let Some(keyring) = state.integrations.keyring.as_ref() else {
        return err(
            "ENCRYPTION_KEY_UNAVAILABLE",
            StatusCode::SERVICE_UNAVAILABLE,
            id,
        );
    };
    let secrets = match keyring.open_map(
        stored.key_id.as_deref(),
        stored.secret_nonce.as_deref(),
        stored.secret_ciphertext.as_deref(),
        &dr_integrations::secret_box::aad("WHATSAPP", "meta_whatsapp", &stored.environment),
    ) {
        Ok(m) => m,
        Err(_) => {
            return err(
                "INTEGRATION_SECRET_UNREADABLE",
                StatusCode::SERVICE_UNAVAILABLE,
                id,
            );
        }
    };
    let Some(app_secret) = secrets.get("app_secret") else {
        return err(
            "WEBHOOK_NOT_CONFIGURED",
            StatusCode::SERVICE_UNAVAILABLE,
            id,
        );
    };
    let supplied = headers
        .get("x-hub-signature-256")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    let expected = format!(
        "sha256={}",
        dr_persistence::crypto::to_hex(&dr_persistence::crypto::hmac_sha256(
            app_secret.as_bytes(),
            &body
        ))
    );
    if supplied.is_empty()
        || !dr_persistence::crypto::ct_eq(supplied.as_bytes(), expected.as_bytes())
    {
        return err("INVALID_SIGNATURE", StatusCode::UNAUTHORIZED, id);
    }
    // Store durably for the worker; dedupe by payload hash.
    let digest = dr_persistence::crypto::to_hex(&dr_persistence::crypto::sha256(&body));
    let event_id = format!("wa:{digest}");
    let payload: serde_json::Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(_) => return err("INVALID_EVENT", StatusCode::UNPROCESSABLE_ENTITY, id),
    };
    let normalized = serde_json::json!({
        "event_id": event_id,
        "event_type": "whatsapp.status",
        "provider": "meta_whatsapp",
        "raw": payload,
    });
    let bytes = serde_json::to_vec(&normalized).unwrap_or_default();
    match dr_persistence::checkout::receive_event(&state.pool, &bytes).await {
        Ok(_) => Json(serde_json::json!({"accepted":true})).into_response(),
        Err(dr_persistence::checkout::CheckoutError::InvalidEvent) => {
            err("INVALID_EVENT", StatusCode::UNPROCESSABLE_ENTITY, id)
        }
        Err(_) => err("DATABASE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id),
    }
}
