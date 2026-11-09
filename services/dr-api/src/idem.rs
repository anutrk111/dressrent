//! C-2: opt-in client idempotency on dup-risk mutations.
//! Valid `Idempotency-Key` → reserve → run → store receipt; replays return
//! the stored body (request_id stripped, fresh one injected). Reused key
//! with different body or in-flight PENDING → 409.
use axum::{
    Json,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use dr_persistence::idempotency::{self, PendingOutcome, Reserve};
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
            // Crash-consistency: a stale PENDING may mean the effect committed
            // but the receipt never landed. Probe authoritative state; never
            // silently re-run when the outcome is uncertain.
            match idempotency::reconcile_pending(&state.pool, actor, operation, key, 30, || async {
                match probe {
                    Some(p) => p(&state.pool).await,
                    None => Ok(None),
                }
            })
            .await
            {
                Ok(PendingOutcome::Resolved(mut v)) => {
                    v.as_object_mut()
                        .map(|m| m.insert("request_id".into(), Value::String(id.0.to_string())));
                    (StatusCode::OK, Json(v)).into_response()
                }
                Ok(PendingOutcome::Released) => match run().await {
                    Ok((status, mut v)) => {
                        v.as_object_mut().map(|m| {
                            m.insert("request_id".into(), Value::String(id.0.to_string()))
                        });
                        (status, Json(v)).into_response()
                    }
                    Err(r) => r,
                },
                Ok(PendingOutcome::Unknown) | Err(_) => {
                    ApiError::response("IDEMPOTENCY_IN_PROGRESS", StatusCode::CONFLICT, id)
                }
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
