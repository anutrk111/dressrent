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

/// Probe: committed iff an audit/decision row exists for the aggregate —
/// the audit insert lives in the SAME tx as the effect, so its presence is
/// provable COMMITTED and its absence provable NOT_COMMITTED.
pub fn audit_done(event: &'static str, aggregate: Uuid, receipt: Value) -> Probe {
    Box::new(move |p| {
        Box::pin(async move {
            let done: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM audit_events WHERE event_type=$1 AND aggregate_id=$2)",
            )
            .bind(event)
            .bind(aggregate)
            .fetch_one(p)
            .await?;
            Ok(if done { Some(receipt) } else { None })
        })
    })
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
            // A stale PENDING outcome is UNKNOWN. Never retry an effect unless
            // a separate authoritative, transactional recovery proves safety.
            let stale = matches!(
                idempotency::pending_age_secs(&state.pool, actor, operation, key).await,
                Ok(Some(age)) if age >= 30.0
            );
            if stale {
                if let Some(p) = probe {
                    match p(&state.pool).await {
                        // COMMITTED — recover + persist the receipt, no re-run.
                        Ok(Some(mut receipt)) => {
                            if let Err(e) = idempotency::complete(
                                &state.pool,
                                actor,
                                operation,
                                key,
                                &receipt,
                                200,
                            )
                            .await
                            {
                                tracing::warn!(operation, error = %e, "receipt recovery failed");
                                return ApiError::response(
                                    "IDEMPOTENCY_UNKNOWN",
                                    StatusCode::CONFLICT,
                                    id,
                                );
                            }
                            receipt.as_object_mut().map(|m| {
                                m.insert("request_id".into(), Value::String(id.0.to_string()))
                            });
                            return (StatusCode::OK, Json(receipt)).into_response();
                        }
                        // NOT_COMMITTED — atomic claim: exactly one reconciler
                        // may execute; losers stay UNKNOWN.
                        Ok(None) => {
                            match idempotency::try_claim_pending(&state.pool, actor, operation, key)
                                .await
                            {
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
                                            tracing::warn!(operation, error = %e, "idempotency receipt persistence failed");
                                            return ApiError::response(
                                                "IDEMPOTENCY_UNKNOWN",
                                                StatusCode::SERVICE_UNAVAILABLE,
                                                id,
                                            );
                                        }
                                        v.as_object_mut().map(|m| {
                                            m.insert(
                                                "request_id".into(),
                                                Value::String(id.0.to_string()),
                                            )
                                        });
                                        return (status, Json(v)).into_response();
                                    }
                                    Err(r) => {
                                        if let Err(e) = idempotency::mark_failed(
                                            &state.pool,
                                            actor,
                                            operation,
                                            key,
                                        )
                                        .await
                                        {
                                            tracing::warn!(operation, error = %e, "idempotency mark_failed failed");
                                        }
                                        return r;
                                    }
                                },
                                _ => {}
                            }
                        }
                        Err(_) => {}
                    }
                }
            }
            ApiError::response("IDEMPOTENCY_UNKNOWN", StatusCode::CONFLICT, id)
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
                    tracing::warn!(operation, error = %e, "idempotency receipt persistence failed");
                    return ApiError::response(
                        "IDEMPOTENCY_UNKNOWN",
                        StatusCode::SERVICE_UNAVAILABLE,
                        id,
                    );
                }
                v.as_object_mut()
                    .map(|m| m.insert("request_id".into(), Value::String(id.0.to_string())));
                (status, Json(v)).into_response()
            }
            Err(r) => {
                // An error response does not prove the business transaction rolled back.
                tracing::warn!(
                    operation,
                    "idempotency effect error; reservation retained for reconciliation"
                );
                r
            }
        },
    }
}
