//! C-2: opt-in client idempotency on dup-risk mutations.
//! Valid `Idempotency-Key` → reserve → run → store receipt; replays return
//! the stored body (request_id stripped, fresh one injected). Reused key
//! with different body or in-flight PENDING → 409.
use axum::{
    Json,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use dr_persistence::idempotency::{self, Reserve};
use serde_json::Value;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::{ApiError, AppState, RequestId};

pub enum Key<'a> {
    Absent,
    Invalid,
    Valid(&'a str),
}

pub fn key<'a>(headers: &'a HeaderMap) -> Key<'a> {
    match headers.get("idempotency-key").and_then(|v| v.to_str().ok()) {
        None => Key::Absent,
        Some(v) if v.is_empty() || v.len() > 128 => Key::Invalid,
        Some(v) => Key::Valid(v),
    }
}

/// Crash-recovery probe: inspects authoritative state and returns the receipt
/// when the effect provably committed, `None` when it provably didn't.
pub type Probe = Box<
    dyn for<'a> FnOnce(
            &'a sqlx::PgPool,
        ) -> std::pin::Pin<
            Box<dyn std::future::Future<Output = Result<Option<Value>, sqlx::Error>> + Send + 'a>,
        > + Send,
>;

/// Runs `run` under the key contract. `run` yields (status, JSON body without
/// request_id — the wrapper injects it) or an error Response.
pub async fn wrap<F, Fut>(
    state: &AppState,
    actor: Uuid,
    operation: &str,
    headers: &HeaderMap,
    body: &Value,
    id: RequestId,
    run: F,
) -> Response
where
    F: FnOnce() -> Fut,
    Fut: std::future::Future<Output = Result<(StatusCode, Value), Response>>,
{
    wrap_p(state, actor, operation, headers, body, id, run, None).await
}

/// Same contract as `wrap`, plus a crash-recovery `probe` for stale PENDING
/// records (effect committed but receipt never landed).
pub async fn wrap_p<F, Fut>(
    state: &AppState,
    actor: Uuid,
    operation: &str,
    headers: &HeaderMap,
    body: &Value,
    id: RequestId,
    run: F,
    probe: Option<Probe>,
) -> Response
where
    F: FnOnce() -> Fut,
    Fut: std::future::Future<Output = Result<(StatusCode, Value), Response>>,
{
    let Key::Valid(key) = key(headers) else {
        return match key(headers) {
            Key::Invalid => ApiError::response(
                "INVALID_IDEMPOTENCY_KEY",
                StatusCode::UNPROCESSABLE_ENTITY,
                id,
            ),
            _ => match run().await {
                Ok((status, mut v)) => {
                    v.as_object_mut()
                        .map(|m| m.insert("request_id".into(), Value::String(id.0.to_string())));
                    (status, Json(v)).into_response()
                }
                Err(r) => r,
            },
        };
    };
    let hash = Sha256::digest(serde_json::to_vec(body).unwrap_or_default()).to_vec();
    match idempotency::reserve(&state.pool, actor, operation, key, &hash).await {
        Err(_) => ApiError::response("DATABASE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id),
        Ok(Reserve::Reused) => {
            ApiError::response("IDEMPOTENCY_KEY_REUSED", StatusCode::CONFLICT, id)
        }
        Ok(Reserve::InProgress) => {
            // Tri-state contract:
            //   probe Some(receipt) → COMMITTED → persist + replay receipt
            //   probe Ok(None)      → NOT_COMMITTED → atomic claim → run once
            //   missing/err probe   → UNKNOWN → preserve reservation + 409
            let unknown = || {
                Json(serde_json::json!({
                    "code": "IDEMPOTENCY_UNKNOWN",
                    "operation": operation,
                    "resolution": "manual_reconcile_required"
                }))
                .into_response()
            };
            let stale =
                match idempotency::pending_age_secs(&state.pool, actor, operation, key).await {
                    Ok(Some(a)) => a >= 30.0,
                    _ => false, // row gone or unreadable → UNKNOWN
                };
            if !stale {
                return (StatusCode::CONFLICT, unknown()).into_response();
            }
            let Some(p) = probe else {
                return (StatusCode::CONFLICT, unknown()).into_response();
            };
            match p(&state.pool).await {
                Ok(Some(receipt)) => {
                    if let Err(e) =
                        idempotency::complete(&state.pool, actor, operation, key, &receipt, 200)
                            .await
                    {
                        tracing::warn!(operation, error = %e, "idempotency receipt persist failed");
                    }
                    let mut v = receipt;
                    v.as_object_mut()
                        .map(|m| m.insert("request_id".into(), Value::String(id.0.to_string())));
                    (StatusCode::OK, Json(v)).into_response()
                }
                Ok(None) => {
                    // NOT_COMMITTED → exactly one reconciler may proceed.
                    match idempotency::try_claim_pending(&state.pool, actor, operation, key).await {
                        Ok(true) => match run().await {
                            Ok((status, mut v)) => {
                                if let Err(e) = idempotency::complete(
                                    &state.pool,
                                    actor,
                                    operation,
                                    key,
                                    &v,
                                    i32::from(status.as_u16()),
                                )
                                .await
                                {
                                    tracing::warn!(operation, error = %e, "idempotency receipt persist failed");
                                }
                                v.as_object_mut().map(|m| {
                                    m.insert("request_id".into(), Value::String(id.0.to_string()))
                                });
                                (status, Json(v)).into_response()
                            }
                            // Handler-level error → effect provably never
                            // committed (its own tx rolled back) → release.
                            Err(r) => {
                                let _ =
                                    idempotency::release(&state.pool, actor, operation, key).await;
                                r
                            }
                        },
                        _ => (StatusCode::CONFLICT, unknown()).into_response(),
                    }
                }
                Err(_) => (StatusCode::CONFLICT, unknown()).into_response(),
            }
        }
        Ok(Reserve::Replay(v, status)) => {
            let mut v = v;
            v.as_object_mut()
                .map(|m| m.insert("request_id".into(), Value::String(id.0.to_string())));
            (
                StatusCode::from_u16(status as u16).unwrap_or(StatusCode::OK),
                Json(v),
            )
                .into_response()
        }
        Ok(Reserve::Proceed) => match run().await {
            Ok((status, mut v)) => {
                v.as_object_mut().map(|m| {
                    m.remove("request_id");
                });
                let _ = idempotency::complete(
                    &state.pool,
                    actor,
                    operation,
                    key,
                    &v,
                    i32::from(status.as_u16()),
                )
                .await;
                v.as_object_mut()
                    .map(|m| m.insert("request_id".into(), Value::String(id.0.to_string())));
                (status, Json(v)).into_response()
            }
            Err(r) => {
                let _ = idempotency::release(&state.pool, actor, operation, key).await;
                r
            }
        },
    }
}
