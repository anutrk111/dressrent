pub mod access;
pub mod admin_ops;
pub mod analytics;
pub mod availability;
pub mod catalog;
pub mod checkout;
pub mod crypto;
pub mod dress_bookings;
pub mod idempotency;
pub mod identity;
pub mod integrations;
pub mod invariants;
pub mod listing_requests;
pub mod media;
pub mod notifications;
pub mod ops;
pub mod order_ops;
pub mod settlement;
pub mod user_admin;

use serde_json::Value;
use sha2::{Digest, Sha256};
use sqlx::{PgPool, Row, postgres::PgPoolOptions};
use std::time::Duration;
use uuid::Uuid;

pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("../../../db/migrations");
pub async fn connect(url: &str) -> Result<PgPool, sqlx::Error> {
    PgPoolOptions::new()
        .max_connections(10)
        .acquire_timeout(Duration::from_secs(5))
        .connect(url)
        .await
}
pub async fn migrate(pool: &PgPool) -> Result<(), sqlx::migrate::MigrateError> {
    MIGRATOR.run(pool).await
}
#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("DATABASE_UNAVAILABLE")]
    Database(#[from] sqlx::Error),
    #[error("IDEMPOTENCY_KEY_REUSED")]
    KeyReused,
}

/// Foundation-only operation. Demonstrates atomic replay and effect; not a booking route.
pub async fn echo_once(
    pool: &PgPool,
    actor: Uuid,
    key: &str,
    body: &Value,
) -> Result<Value, StoreError> {
    let hash = Sha256::digest(serde_json::to_vec(body).expect("JSON serializes")).to_vec();
    let mut tx = pool.begin().await?;
    let inserted = sqlx::query("INSERT INTO idempotency_records (actor_id,operation,key,request_hash,response,status_code) VALUES ($1,'foundation.echo',$2,$3,$4,200) ON CONFLICT DO NOTHING")
        .bind(actor).bind(key).bind(&hash).bind(body).execute(&mut *tx).await?.rows_affected() == 1;
    let row = sqlx::query("SELECT request_hash,response FROM idempotency_records WHERE actor_id=$1 AND operation='foundation.echo' AND key=$2")
        .bind(actor).bind(key).fetch_one(&mut *tx).await?;
    let stored_hash: Vec<u8> = row.get("request_hash");
    if stored_hash != hash {
        return Err(StoreError::KeyReused);
    }
    if inserted {
        sqlx::query("INSERT INTO audit_events (actor_id,event_type) VALUES ($1,'foundation.echo')")
            .bind(actor)
            .execute(&mut *tx)
            .await?;
    }
    let response = row.get("response");
    tx.commit().await?;
    Ok(response)
}

#[derive(Debug)]
pub struct Event {
    pub id: Uuid,
    pub kind: String,
    pub payload: Value,
    pub token: Uuid,
}
pub async fn enqueue(pool: &PgPool, kind: &str, payload: &Value) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar("INSERT INTO outbox_events (event_type,payload) VALUES ($1,$2) RETURNING id")
        .bind(kind)
        .bind(payload)
        .fetch_one(pool)
        .await
}
/// Pause-aware outbox claim: locks the 'outbox' control row FOR UPDATE in
/// the same transaction as the claim, serializing against pause/resume.
/// A committed pause blocks all subsequent claims; a claim already holding
/// the lock finishes (documented: in-flight work may complete).
/// Control-row read errors propagate — callers must fail closed.
pub async fn claim(pool: &PgPool) -> Result<Option<Event>, sqlx::Error> {
    let token = Uuid::new_v4();
    let mut tx = pool.begin().await?;
    let paused: Option<bool> =
        sqlx::query_scalar("SELECT paused FROM worker_controls WHERE scope='outbox' FOR UPDATE")
            .fetch_optional(&mut *tx)
            .await?;
    if paused.unwrap_or(false) {
        tx.commit().await?;
        return Ok(None);
    }
    let row = sqlx::query("WITH candidate AS (SELECT id FROM outbox_events WHERE (state='PENDING' AND next_attempt_at<=now()) OR (state='PROCESSING' AND lease_until<=now()) ORDER BY created_at FOR UPDATE SKIP LOCKED LIMIT 1) UPDATE outbox_events e SET state='PROCESSING',attempts=attempts+1,lease_token=$1,lease_until=now()+interval '30 seconds' FROM candidate c WHERE e.id=c.id RETURNING e.id,e.event_type,e.payload")
        .bind(token).fetch_optional(&mut *tx).await?;
    tx.commit().await?;
    Ok(row.map(|r| Event {
        id: r.get("id"),
        kind: r.get("event_type"),
        payload: r.get("payload"),
        token,
    }))
}
/// A local durable consumer whose dedupe marker and effect share a transaction.
/// Real external providers must use provider_commands and independent reconciliation.
pub async fn consume_noop(pool: &PgPool, event: &Event) -> Result<(), sqlx::Error> {
    let mut tx = pool.begin().await?;
    let owned: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM outbox_events WHERE id=$1 AND lease_token=$2 AND state='PROCESSING')")
        .bind(event.id).bind(event.token).fetch_one(&mut *tx).await?;
    if !owned {
        return Err(sqlx::Error::RowNotFound);
    }
    let inserted=sqlx::query("INSERT INTO processed_events (consumer,event_id) VALUES ('foundation.noop',$1) ON CONFLICT DO NOTHING")
        .bind(event.id).execute(&mut *tx).await?.rows_affected()==1;
    if inserted {
        sqlx::query(
            "INSERT INTO audit_events (event_type,aggregate_id) VALUES ('foundation.noop',$1)",
        )
        .bind(event.id)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await
}
pub async fn ack(pool: &PgPool, event: &Event) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE outbox_events SET state='DONE',lease_until=NULL,lease_token=NULL WHERE id=$1 AND lease_token=$2 AND state='PROCESSING'")
        .bind(event.id).bind(event.token).execute(pool).await?;
    Ok(())
}
pub async fn fail(pool: &PgPool, event: &Event) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE outbox_events SET state=CASE WHEN attempts>=5 THEN 'DEAD' ELSE 'PENDING' END,next_attempt_at=now()+make_interval(secs=>LEAST(300,power(2,LEAST(attempts,8))::integer)),lease_until=NULL,lease_token=NULL WHERE id=$1 AND lease_token=$2 AND state='PROCESSING'")
        .bind(event.id).bind(event.token).execute(pool).await?;
    Ok(())
}
/// Claim and run ONE outbox item through its registered handler (shared by
/// the worker loop and deterministic tests). Returns the kind handled, or None
/// when idle. Unregistered kinds fail visibly and dead-letter after retries.
pub async fn run_outbox_once(
    pool: &PgPool,
    providers: &dr_integrations::Providers,
) -> Result<Option<(String, bool)>, sqlx::Error> {
    let Some(event) = claim(pool).await? else {
        return Ok(None);
    };
    let key = |k: &str| {
        event.payload[k]
            .as_str()
            .and_then(|s| s.parse::<Uuid>().ok())
    };
    let ok = match event.kind.as_str() {
        "foundation.noop" => consume_noop(pool, &event).await.is_ok(),
        "payment.event" => match key("provider_event_row") {
            Some(row) => checkout::handle_payment_event(pool, row).await.is_ok(),
            None => false,
        },
        "refund.requested" => match key("refund_id") {
            Some(id) => checkout::dispatch_refund(pool, providers.payment.as_ref(), id)
                .await
                .is_ok(),
            None => false,
        },
        "payout.requested" => match key("payout_id") {
            Some(id) => settlement::dispatch_payout(pool, providers.payout.as_ref(), id)
                .await
                .is_ok(),
            None => false,
        },
        "notification.send" => match key("notification_id") {
            Some(id) => notifications::dispatch_notification(pool, providers.whatsapp.as_ref(), id)
                .await
                .is_ok(),
            None => false,
        },
        "tryon.render" => match key("tryon_session_id") {
            Some(id) => notifications::dispatch_tryon(pool, providers.tryon.as_ref(), id)
                .await
                .is_ok(),
            None => false,
        },
        "tryon.delete" => match key("tryon_session_id") {
            Some(id) => notifications::delete_tryon_render(pool, providers.tryon.as_ref(), id)
                .await
                .is_ok(),
            None => false,
        },
        // Confirmed orders fan out to the customer once (deduplicated).
        "order.confirmed" => match key("order_id") {
            Some(id) => notifications::fan_out_order_confirmed(pool, id)
                .await
                .is_ok(),
            None => false,
        },
        _ => false,
    };
    if ok {
        ack(pool, &event).await?;
    } else {
        fail(pool, &event).await?;
    }
    Ok(Some((event.kind, ok)))
}
/// Worker heartbeat upsert (megaplan P3).
pub async fn worker_heartbeat(
    pool: &PgPool,
    worker_id: &str,
    loop_kind: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query("INSERT INTO worker_heartbeats (worker_id,loop_kind,last_tick_at) VALUES ($1,$2,now()) ON CONFLICT (worker_id,loop_kind) DO UPDATE SET last_tick_at=now()")
        .bind(worker_id).bind(loop_kind).execute(pool).await?;
    Ok(())
}

/// Pause check for the worker loop — public wrapper over admin_ops.
pub async fn worker_scope_paused_pub(pool: &PgPool, scope: &str) -> Result<bool, sqlx::Error> {
    let p: Option<bool> = sqlx::query_scalar("SELECT paused FROM worker_controls WHERE scope=$1")
        .bind(scope)
        .fetch_optional(pool)
        .await?;
    Ok(p.unwrap_or(false))
}

pub async fn dispatch_scheduled(pool: &PgPool) -> Result<(), sqlx::Error> {
    let mut tx = pool.begin().await?;
    // Pause-aware: lock the 'scheduled' control row — a committed pause
    // blocks dispatch; read errors propagate (fail closed upstream).
    let paused: Option<bool> =
        sqlx::query_scalar("SELECT paused FROM worker_controls WHERE scope='scheduled' FOR UPDATE")
            .fetch_optional(&mut *tx)
            .await?;
    if paused.unwrap_or(false) {
        tx.commit().await?;
        return Ok(());
    }
    let rows=sqlx::query("SELECT id,kind,payload FROM scheduled_commands WHERE state='PENDING' AND due_at<=now() ORDER BY due_at FOR UPDATE SKIP LOCKED LIMIT 20")
        .fetch_all(&mut *tx).await?;
    for row in rows {
        let id: Uuid = row.get("id");
        let kind: String = row.get("kind");
        let payload: Value = row.get("payload");
        let event: Uuid = sqlx::query_scalar(
            "INSERT INTO outbox_events (event_type,payload) VALUES ($1,$2) RETURNING id",
        )
        .bind(kind)
        .bind(payload)
        .fetch_one(&mut *tx)
        .await?;
        sqlx::query(
            "UPDATE scheduled_commands SET state='DISPATCHED',outbox_event_id=$2 WHERE id=$1",
        )
        .bind(id)
        .bind(event)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await
}
