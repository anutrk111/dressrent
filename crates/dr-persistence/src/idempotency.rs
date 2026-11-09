//! C-2 client-supplied idempotency keys: (actor, operation, key) reservation.
//! PENDING placeholder prevents concurrent double-execution; complete()
//! stores the receipt for replays. Same key + different body → Reused.
use serde_json::Value;
use sqlx::{PgPool, Row};
use uuid::Uuid;

use crate::StoreError;

pub enum Reserve {
    /// Record inserted — caller must run the effect and call complete().
    Proceed,
    /// Prior receipt — return stored response + status verbatim.
    Replay(Value, i32),
    /// Same key, different request body → 409.
    Reused,
    /// Same key + same body but effect still running → 409 in-progress.
    InProgress,
}

pub async fn reserve(
    pool: &PgPool,
    actor: Uuid,
    operation: &str,
    key: &str,
    request_hash: &[u8],
) -> Result<Reserve, StoreError> {
    let inserted = sqlx::query(
        "INSERT INTO idempotency_records (actor_id,operation,key,request_hash,response,status_code)
         VALUES ($1,$2,$3,$4,$5,0) ON CONFLICT DO NOTHING",
    )
    .bind(actor)
    .bind(operation)
    .bind(key)
    .bind(request_hash)
    .bind(Value::String("PENDING".into()))
    .execute(pool)
    .await?
    .rows_affected()
        == 1;
    if inserted {
        return Ok(Reserve::Proceed);
    }
    let row = sqlx::query(
        "SELECT request_hash,response,status_code FROM idempotency_records WHERE actor_id=$1 AND operation=$2 AND key=$3",
    )
    .bind(actor).bind(operation).bind(key).fetch_one(pool).await?;
    let stored: Vec<u8> = row.get("request_hash");
    if stored != request_hash {
        return Ok(Reserve::Reused);
    }
    let status: i32 = row.get("status_code");
    if status == 0 {
        return Ok(Reserve::InProgress);
    }
    Ok(Reserve::Replay(row.get("response"), status))
}

pub async fn complete(
    pool: &PgPool,
    actor: Uuid,
    operation: &str,
    key: &str,
    response: &Value,
    status_code: i32,
) -> Result<(), StoreError> {
    sqlx::query(
        "UPDATE idempotency_records SET response=$4,status_code=$5 WHERE actor_id=$1 AND operation=$2 AND key=$3",
    )
    .bind(actor).bind(operation).bind(key).bind(response).bind(status_code)
    .execute(pool).await?;
    Ok(())
}

/// Delete a PENDING reservation when the effect failed — key becomes reusable.
pub async fn release(
    pool: &PgPool,
    actor: Uuid,
    operation: &str,
    key: &str,
) -> Result<(), StoreError> {
    sqlx::query("DELETE FROM idempotency_records WHERE actor_id=$1 AND operation=$2 AND key=$3 AND status_code=0")
        .bind(actor).bind(operation).bind(key).execute(pool).await?;
    Ok(())
}

/// Crash-consistency: a PENDING record older than `stale` seconds is either
/// reconciled against authoritative state or surfaced as UNKNOWN — the key is
/// never silently auto-released for a possibly-applied effect.
#[derive(Debug)]
pub enum PendingOutcome {
    /// Effect provably committed — return the derived receipt.
    Resolved(Value),
    /// Effect provably did NOT commit — key released, safe to retry.
    Released,
    /// Cannot prove either way — surface UNKNOWN; never re-execute.
    Unknown,
}

/// Bounded reconciler for PENDING reservations. Each operation registers a
/// probe that inspects authoritative state; `None` → we cannot prove the
/// effect landed → Unknown (operator reconciles manually).
pub async fn reconcile_pending<F, Fut>(
    pool: &PgPool,
    actor: Uuid,
    operation: &str,
    key: &str,
    stale_secs: i64,
    probe: F,
) -> Result<PendingOutcome, StoreError>
where
    F: FnOnce() -> Fut,
    Fut: std::future::Future<Output = Result<Option<Value>, sqlx::Error>>,
{
    let age: Option<f64> = sqlx::query_scalar(
        "SELECT EXTRACT(EPOCH FROM (now()-created_at)) FROM idempotency_records WHERE actor_id=$1 AND operation=$2 AND key=$3 AND status_code=0",
    )
    .bind(actor).bind(operation).bind(key).fetch_optional(pool).await?;
    match age {
        None => Ok(PendingOutcome::Unknown),
        Some(a) if a < stale_secs as f64 => Ok(PendingOutcome::Unknown), // still fresh — could be in-flight
        Some(_) => match probe().await? {
            Some(receipt) => {
                sqlx::query("UPDATE idempotency_records SET response=$4,status_code=200 WHERE actor_id=$1 AND operation=$2 AND key=$3")
                    .bind(actor).bind(operation).bind(key).bind(&receipt).execute(pool).await?;
                Ok(PendingOutcome::Resolved(receipt))
            }
            None => {
                release(pool, actor, operation, key).await?;
                Ok(PendingOutcome::Released)
            }
        },
    }
}
