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
    let ok: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM media_assets WHERE id=$1 AND owner_user_id=$2 AND state='FINALIZED')",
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

/// Retention: mark expired sessions DELETED (worker runs this; the render
/// media's signed URL becomes invalid once deleted).
pub async fn expire_tryons(pool: &PgPool) -> Result<u64, NotifyError> {
    sqlx::query(
        "UPDATE tryon_sessions SET state='DELETED' WHERE state IN ('QUEUED','RENDERED','EXPIRED') AND retention_until<=now()",
    )
    .execute(pool)
    .await
    .map(|r| r.rows_affected())
    .map_err(NotifyError::Database)
}
