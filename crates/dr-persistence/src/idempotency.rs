//! C-2 client-supplied idempotency keys: (actor, operation, key) reservation.
//! PENDING placeholder prevents concurrent double-execution; complete()
//! stores the receipt for replays. Same key + different body → Reused.
use serde_json::Value;
use sqlx::{PgPool, Row};
use uuid::Uuid;

use crate::StoreError;

#[derive(Debug)]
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

/// Lifecycle states (status_code): 0 PENDING/RESERVED · -1 CLAIMED/EXECUTING ·
/// -2 FAILED_WITH_PROVEN_ROLLBACK (audit kept; key reusable) · >0 COMMITTED.
pub async fn reserve(
    pool: &PgPool,
    actor: Uuid,
    operation: &str,
    key: &str,
    request_hash: &[u8],
) -> Result<Reserve, StoreError> {
    // Re-arm only a verified rollback for the SAME payload. A different
    // request hash must retain the original record and return Reused.
    // Atomic UPDATE preserves audit history and admits one concurrent winner.
    let rearmed = sqlx::query(
        "UPDATE idempotency_records SET status_code=0,response='\"PENDING\"'::jsonb,created_at=now()
         WHERE actor_id=$1 AND operation=$2 AND key=$3 AND request_hash=$4 AND status_code=-2",
    )
    .bind(actor)
    .bind(operation)
    .bind(key)
    .bind(request_hash)
    .execute(pool)
    .await?
    .rows_affected() == 1;
    if rearmed {
        return Ok(Reserve::Proceed);
    }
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
    // 0 = PENDING (effect running or lost), <0 = CLAIMED by a reconciler —
    // neither may surface as a receipt; >0 is a real stored response.
    if status <= 0 {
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
    // A completed or explicitly failed reservation must not be overwritten
    // by a late worker/reconciler. Never turn a terminal receipt into another.
    let changed = sqlx::query(
        "UPDATE idempotency_records SET response=$4,status_code=$5
         WHERE actor_id=$1 AND operation=$2 AND key=$3 AND status_code IN (0,-1)",
    )
    .bind(actor)
    .bind(operation)
    .bind(key)
    .bind(response)
    .bind(status_code)
    .execute(pool)
    .await?
    .rows_affected();
    if changed != 1 {
        return Err(StoreError::Database(sqlx::Error::RowNotFound));
    }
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

/// A pending record's age alone does not prove that its effect stopped.
/// Reconciliation must independently determine whether the effect committed.
/// Absence of an audit row cannot safely authorize immediate re-execution.
pub async fn pending_age_secs(
    pool: &PgPool,
    actor: Uuid,
    operation: &str,
    key: &str,
) -> Result<Option<f64>, StoreError> {
    let age: Option<f64> = sqlx::query_scalar(
        "SELECT EXTRACT(EPOCH FROM (now()-created_at))::float8 FROM idempotency_records WHERE actor_id=$1 AND operation=$2 AND key=$3 AND status_code=0",
    )
    .bind(actor).bind(operation).bind(key).fetch_optional(pool).await?;
    Ok(age)
}

/// For EXPLICIT reconciliation only, after authoritative evidence proves that
/// no business side effect committed. A handler returning Err is NOT proof.
/// Retains the record for audit; `reserve()` rearms only the same request hash.
pub async fn mark_failed(
    pool: &PgPool,
    actor: Uuid,
    operation: &str,
    key: &str,
) -> Result<(), StoreError> {
    sqlx::query(
        "UPDATE idempotency_records SET status_code=-2 WHERE actor_id=$1 AND operation=$2 AND key=$3 AND status_code IN (0,-1)",
    )
    .bind(actor).bind(operation).bind(key).execute(pool).await?;
    Ok(())
}

/// Atomically converts a stale PENDING into a single claimed attempt
/// (status_code -1). Exactly one concurrent reconciler can win; losers get
/// false and must not run the effect.
pub async fn try_claim_pending(
    pool: &PgPool,
    actor: Uuid,
    operation: &str,
    key: &str,
) -> Result<bool, StoreError> {
    let n = sqlx::query(
        "UPDATE idempotency_records SET status_code=-1 WHERE actor_id=$1 AND operation=$2 AND key=$3 AND status_code=0",
    )
    .bind(actor).bind(operation).bind(key).execute(pool).await?.rows_affected();
    Ok(n == 1)
}

/// Reconciliation surface (P0-02): uncommitted reservations older than
/// `older_than_secs` — RESERVED/EXECUTING/UNKNOWN records an operator must
/// reconcile. Never returns request bodies or stored responses (privacy).
pub struct StaleRecord {
    pub actor_id: Uuid,
    pub operation: String,
    pub key: String,
    pub status_code: i32,
    pub age_secs: f64,
}

pub async fn list_stale(
    pool: &PgPool,
    older_than_secs: i64,
) -> Result<Vec<StaleRecord>, StoreError> {
    let rows = sqlx::query(
        "SELECT actor_id,operation,key,status_code,EXTRACT(EPOCH FROM (now()-created_at))::float8 AS age FROM idempotency_records WHERE status_code<=0 AND created_at < now()-(make_interval(secs=>$1)) ORDER BY created_at",
    )
    .bind(older_than_secs)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .iter()
        .map(|r| StaleRecord {
            actor_id: r.get("actor_id"),
            operation: r.get("operation"),
            key: r.get("key"),
            status_code: r.get("status_code"),
            age_secs: r.get("age"),
        })
        .collect())
}
