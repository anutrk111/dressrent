use sqlx::PgPool;
use uuid::Uuid;

#[derive(Debug, thiserror::Error)]
pub enum NotifyError {
    #[error("DATABASE_UNAVAILABLE")]
    Database(#[from] sqlx::Error),
    #[error("NOT_FOUND")]
    NotFound,
    #[error("QUOTA_EXCEEDED")]
    QuotaExceeded,
    #[error("TRYON_DISABLED")]
    TryonDisabled,
    #[error("CHANNEL_ERROR")]
    Channel,
}

/// Queue a WhatsApp/SMS notification through the outbox pattern (BR-58).
/// The worker drains queued rows through the WhatsApp adapter.
pub async fn queue_notification(
    pool: &PgPool,
    template: &str,
    recipient: Uuid,
    payload: serde_json::Value,
) -> Result<Uuid, NotifyError> {
    let mut tx = pool.begin().await?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO notification_queue (template_key,recipient_user_id,payload) VALUES ($1,$2,$3) RETURNING id",
    )
    .bind(template)
    .bind(recipient)
    .bind(&payload)
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query("INSERT INTO outbox_events (event_type,payload) VALUES ('notification.send',$1)")
        .bind(serde_json::json!({"notification_id": id, "payload": payload}))
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(id)
}

/// Try-on request: admin-controlled feature flag + per-user quota (O-13).
/// Source must be a finalized SELFIE owned by the user.
pub async fn request_tryon(
    pool: &PgPool,
    user: Uuid,
    source_media: Uuid,
    listing: Option<Uuid>,
    enabled: bool,
) -> Result<Uuid, NotifyError> {
    if !enabled {
        return Err(NotifyError::TryonDisabled);
    }
    // Try-on input must be the owner's finalized TRYON_INPUT media in the
    // PRIVATE classification — identity docs, listing evidence and other
    // purposes are rejected (review fix).
    let ok: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM media_assets WHERE id=$1 AND owner_user_id=$2 AND state='FINALIZED' AND purpose='TRYON_INPUT' AND classification='PRIVATE')",
    )
    .bind(source_media)
    .bind(user)
    .fetch_one(pool)
    .await?;
    if !ok {
        return Err(NotifyError::NotFound);
    }
    let mut tx = pool.begin().await?;
    // Atomic quota check-and-increment.
    sqlx::query("INSERT INTO tryon_quota (user_id) VALUES ($1) ON CONFLICT (user_id) DO NOTHING")
        .bind(user)
        .execute(&mut *tx)
        .await?;
    let bumped = sqlx::query(
        "UPDATE tryon_quota SET used=used+1 WHERE user_id=$1 AND used<limit_count RETURNING used",
    )
    .bind(user)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if bumped == 0 {
        return Err(NotifyError::QuotaExceeded);
    }
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO tryon_sessions (user_id,source_media_id,listing_id) VALUES ($1,$2,$3) RETURNING id",
    )
    .bind(user)
    .bind(source_media)
    .bind(listing)
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query("INSERT INTO outbox_events (event_type,payload) VALUES ('tryon.render',$1)")
        .bind(serde_json::json!({"tryon_session_id": id}))
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(id)
}

/// Retention sweep (worker calls this each tick): expired sessions become
/// DELETED and every transitioned row gets a durable tryon.delete work item
/// so a provider-side render is erased too (AT-41).
pub async fn expire_tryons(pool: &PgPool) -> Result<u64, NotifyError> {
    let mut tx = pool.begin().await?;
    // Pause-aware: lock the 'tryon_sweep' control row (review fix).
    let paused: Option<bool> = sqlx::query_scalar(
        "SELECT paused FROM worker_controls WHERE scope='tryon_sweep' FOR UPDATE",
    )
    .fetch_optional(&mut *tx)
    .await?;
    if paused.unwrap_or(false) {
        tx.commit().await?;
        return Ok(0);
    }
    let ids: Vec<Uuid> = sqlx::query_scalar(
        "UPDATE tryon_sessions SET state='DELETED' WHERE state IN ('QUEUED','RENDERED','EXPIRED','FAILED') AND retention_until<=now() RETURNING id",
    )
    .fetch_all(&mut *tx)
    .await?;
    for id in &ids {
        sqlx::query("INSERT INTO outbox_events (event_type,payload) VALUES ('tryon.delete',$1)")
            .bind(serde_json::json!({"tryon_session_id": id}))
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(ids.len() as u64)
}

/// Worker: send a queued notification through the channel adapter (BR-58).
/// At-least-once: a transient channel fault leaves the row QUEUED and the
/// outbox retries then dead-letters (AT-43); permanent faults are marked
/// FAILED so the event acknowledges instead of retrying forever.
pub async fn dispatch_notification(
    pool: &PgPool,
    whatsapp: &dyn dr_integrations::WhatsAppSender,
    notification: Uuid,
) -> Result<(), NotifyError> {
    let Some((state, template, recipient, channel, active)): Option<(
        String,
        String,
        Uuid,
        String,
        bool,
    )> = sqlx::query_as(
        "SELECT n.state,n.template_key,n.recipient_user_id,t.channel,t.active FROM notification_queue n JOIN notification_templates t ON t.key=n.template_key WHERE n.id=$1",
    )
    .bind(notification)
    .fetch_optional(pool)
    .await?
    else {
        return Err(NotifyError::NotFound);
    };
    if state != "QUEUED" {
        return Ok(());
    }
    if !active || channel != "WHATSAPP" {
        sqlx::query("UPDATE notification_queue SET state='FAILED',last_error=$2 WHERE id=$1")
            .bind(notification)
            .bind(if !active {
                "TEMPLATE_INACTIVE"
            } else {
                "CHANNEL_UNSUPPORTED"
            })
            .execute(pool)
            .await?;
        return Ok(());
    }
    let mobile: String = sqlx::query_scalar("SELECT mobile FROM users WHERE id=$1")
        .bind(recipient)
        .fetch_one(pool)
        .await?;
    match whatsapp.send_template(&mobile, &template).await {
        Ok(()) => {
            sqlx::query("UPDATE notification_queue SET state='SENT',sent_at=now() WHERE id=$1 AND state='QUEUED'")
                .bind(notification)
                .execute(pool)
                .await?;
            Ok(())
        }
        Err(_) => {
            sqlx::query("UPDATE notification_queue SET attempts=attempts+1,last_error='CHANNEL_ERROR' WHERE id=$1")
                .bind(notification)
                .execute(pool)
                .await?;
            Err(NotifyError::Channel)
        }
    }
}

/// Worker: render a queued try-on session through the provider adapter.
/// When the provider advertises lookup, reconcile by input first so a render
/// accepted provider-side while its response was lost is found instead of
/// rendered twice. A session deleted while the provider rendered keeps the
/// reference and gets a durable tryon.delete work item (AT-41).
pub async fn dispatch_tryon(
    pool: &PgPool,
    provider: &dyn dr_integrations::TryOnProvider,
    session: Uuid,
) -> Result<(), NotifyError> {
    use dr_integrations::Outcome;
    let Some(state): Option<String> =
        sqlx::query_scalar("SELECT state FROM tryon_sessions WHERE id=$1")
            .bind(session)
            .fetch_optional(pool)
            .await?
    else {
        return Err(NotifyError::NotFound);
    };
    if state != "QUEUED" {
        return Ok(());
    }
    let input: String = sqlx::query_scalar(
        "SELECT m.storage_key FROM tryon_sessions t JOIN media_assets m ON m.id=t.source_media_id WHERE t.id=$1",
    )
    .bind(session)
    .fetch_one(pool)
    .await?;
    let known = if provider.capabilities().lookup {
        provider.lookup(&input).await.ok()
    } else {
        None
    };
    let receipt = match known {
        Some(r) => r,
        None => {
            sqlx::query("UPDATE tryon_sessions SET attempts=attempts+1 WHERE id=$1")
                .bind(session)
                .execute(pool)
                .await?;
            provider
                .render(&input)
                .await
                .map_err(|_| NotifyError::Channel)?
        }
    };
    match receipt.outcome {
        Outcome::Succeeded => {
            let mut tx = pool.begin().await?;
            let landed: Option<String> = sqlx::query_scalar(
                "UPDATE tryon_sessions SET state=CASE WHEN state='QUEUED' THEN 'RENDERED' ELSE state END,provider_reference=$2 WHERE id=$1 RETURNING state",
            )
            .bind(session)
            .bind(&receipt.reference)
            .fetch_optional(&mut *tx)
            .await?;
            match landed.as_deref() {
                Some("RENDERED") => {
                    tx.commit().await?;
                }
                Some("DELETED") | Some("EXPIRED") => {
                    sqlx::query(
                        "INSERT INTO outbox_events (event_type,payload) VALUES ('tryon.delete',$1)",
                    )
                    .bind(serde_json::json!({"tryon_session_id": session}))
                    .execute(&mut *tx)
                    .await?;
                    tx.commit().await?;
                }
                _ => {
                    tx.rollback().await?;
                }
            }
            Ok(())
        }
        Outcome::Pending | Outcome::Unknown => reschedule_tryon(pool, session, 60).await,
        Outcome::Failed => {
            sqlx::query("UPDATE tryon_sessions SET state='FAILED' WHERE id=$1")
                .bind(session)
                .execute(pool)
                .await?;
            Ok(())
        }
    }
}

/// Worker: erase the provider-side render of a deleted session. Uses the
/// stored reference, or reconciles by input when the response was lost and
/// the provider advertises lookup. Best-effort only when neither is possible.
pub async fn delete_tryon_render(
    pool: &PgPool,
    provider: &dyn dr_integrations::TryOnProvider,
    session: Uuid,
) -> Result<(), NotifyError> {
    let Some((reference, source)): Option<(Option<String>, Uuid)> =
        sqlx::query_as("SELECT provider_reference,source_media_id FROM tryon_sessions WHERE id=$1")
            .bind(session)
            .fetch_optional(pool)
            .await?
    else {
        return Err(NotifyError::NotFound);
    };
    let reference = match reference {
        Some(r) => Some(r),
        None if provider.capabilities().lookup => {
            let input: String =
                sqlx::query_scalar("SELECT storage_key FROM media_assets WHERE id=$1")
                    .bind(source)
                    .fetch_one(pool)
                    .await?;
            provider.lookup(&input).await.ok().map(|r| r.reference)
        }
        None => None,
    };
    if let Some(reference) = reference {
        provider
            .delete(&reference)
            .await
            .map_err(|_| NotifyError::Channel)?;
        sqlx::query("UPDATE tryon_sessions SET provider_reference=$2 WHERE id=$1")
            .bind(session)
            .bind(reference)
            .execute(pool)
            .await?;
    }
    sqlx::query("UPDATE tryon_sessions SET state='DELETED' WHERE id=$1")
        .bind(session)
        .execute(pool)
        .await?;
    Ok(())
}

async fn reschedule_tryon(pool: &PgPool, session: Uuid, secs: i64) -> Result<(), NotifyError> {
    sqlx::query("INSERT INTO outbox_events (event_type,payload,next_attempt_at) VALUES ('tryon.render',$1,now()+make_interval(secs=>$2))")
        .bind(serde_json::json!({"tryon_session_id": session}))
        .bind(secs as f64)
        .execute(pool)
        .await?;
    Ok(())
}

/// order.confirmed fan-out: queue one booking.confirmed notification per
/// order (deduplicated by the partial unique index) plus its send work item.
pub async fn fan_out_order_confirmed(pool: &PgPool, order: Uuid) -> Result<bool, NotifyError> {
    let mut tx = pool.begin().await?;
    let id: Option<Uuid> = sqlx::query_scalar(
        "INSERT INTO notification_queue (template_key,recipient_user_id,payload) SELECT 'booking.confirmed',o.user_id,jsonb_build_object('order_id',o.id) FROM orders o WHERE o.id=$1 AND NOT EXISTS (SELECT 1 FROM notification_queue n WHERE n.template_key='booking.confirmed' AND n.recipient_user_id=o.user_id AND n.payload->>'order_id'=$1::text) RETURNING id",
    )
    .bind(order)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some(id) = id {
        sqlx::query(
            "INSERT INTO outbox_events (event_type,payload) VALUES ('notification.send',$1)",
        )
        .bind(serde_json::json!({"notification_id": id}))
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(id.is_some())
}
