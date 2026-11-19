//! WAHA-backed WhatsApp outbound queue with per-session pacing.
use chrono::{DateTime, Utc};
use dr_integrations::drivers::waha::WahaClient;
use sqlx::{PgPool, Row};
use uuid::Uuid;

pub fn transfer_otp_message(code: &str) -> String {
    format!(
        "Your Outfixx garment pickup verification code is {code}. Valid for 5 minutes. Share it only when your garments have been checked and you agree to the handover. If you did not request this pickup, do not share the code."
    )
}

pub async fn enqueue(
    pool: &PgPool,
    idempotency_key: &str,
    session_name: &str,
    recipient_e164: &str,
    body: &str,
    purpose: &str,
    context: serde_json::Value,
) -> Result<Uuid, sqlx::Error> {
    if let Some(row) = sqlx::query(
        "INSERT INTO whatsapp_outbound_messages (idempotency_key,session_name,recipient_e164,body,purpose,context) \
         VALUES ($1,$2,$3,$4,$5,$6) ON CONFLICT (idempotency_key) DO NOTHING RETURNING id",
    )
    .bind(idempotency_key)
    .bind(session_name)
    .bind(recipient_e164)
    .bind(body)
    .bind(purpose)
    .bind(context)
    .fetch_optional(pool)
    .await?
    {
        return Ok(row.get("id"));
    }
    let row = sqlx::query("SELECT id FROM whatsapp_outbound_messages WHERE idempotency_key=$1")
        .bind(idempotency_key)
        .fetch_one(pool)
        .await?;
    Ok(row.get("id"))
}

pub async fn mark_transfer_delivery_queued(
    pool: &PgPool,
    challenge: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE otp_challenges SET delivery_state='QUEUED' WHERE id=$1 AND purpose='TRANSFER' AND consumed_at IS NULL",
    )
    .bind(challenge)
    .execute(pool)
    .await?;
    Ok(())
}

fn pacing_delay_ms() -> i64 {
    let (min, max) = WahaClient::delay_bounds_ms();
    let span = max.saturating_sub(min);
    let jitter = (Utc::now().timestamp_subsec_nanos() as u64) % (span + 1);
    (min + jitter) as i64
}

async fn session_ready(pool: &PgPool, waha: &WahaClient) -> Result<bool, sqlx::Error> {
    let paused = sqlx::query_scalar::<_, Option<DateTime<Utc>>>(
        "SELECT paused_until FROM whatsapp_session_pacing WHERE session_name=$1",
    )
    .bind(&waha.session)
    .fetch_optional(pool)
    .await?
    .flatten();
    if let Some(until) = paused
        && until > Utc::now()
    {
        return Ok(false);
    }
    match waha.session_status().await {
        Ok(s) if s == "WORKING" => Ok(true),
        Ok(_) => Ok(false),
        Err(_) => {
            let _ = sqlx::query(
                "UPDATE whatsapp_session_pacing SET paused_until=now()+make_interval(secs=>60),updated_at=now() WHERE session_name=$1",
            )
            .bind(&waha.session)
            .execute(pool)
            .await;
            Ok(false)
        }
    }
}

/// Process at most one due message. Returns true if work was attempted.
pub async fn run_once(pool: &PgPool, waha: &WahaClient) -> Result<bool, sqlx::Error> {
    if !session_ready(pool, waha).await? {
        return Ok(false);
    }
    let mut tx = pool.begin().await?;
    let row = sqlx::query(
        "SELECT id,recipient_e164,body,attempts,max_attempts,context FROM whatsapp_outbound_messages \
         WHERE session_name=$1 AND state IN ('QUEUED','PAUSED') AND next_attempt_at<=now() \
         ORDER BY next_attempt_at FOR UPDATE SKIP LOCKED LIMIT 1",
    )
    .bind(&waha.session)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(row) = row else {
        tx.commit().await?;
        return Ok(false);
    };
    let id: Uuid = row.get("id");
    let recipient: String = row.get("recipient_e164");
    let body: String = row.get("body");
    let attempts: i32 = row.get("attempts");
    let max_attempts: i32 = row.get("max_attempts");
    let context: serde_json::Value = row.get("context");
    let last_sent = sqlx::query_scalar::<_, Option<DateTime<Utc>>>(
        "SELECT last_sent_at FROM whatsapp_session_pacing WHERE session_name=$1 FOR UPDATE",
    )
    .bind(&waha.session)
    .fetch_optional(&mut *tx)
    .await?
    .flatten();
    if let Some(last) = last_sent {
        let delay = pacing_delay_ms();
        let earliest = last + chrono::Duration::milliseconds(delay);
        if Utc::now() < earliest {
            sqlx::query(
                "UPDATE whatsapp_outbound_messages SET next_attempt_at=$2,state='PAUSED' WHERE id=$1",
            )
            .bind(id)
            .bind(earliest)
            .execute(&mut *tx)
            .await?;
            tx.commit().await?;
            return Ok(true);
        }
    }
    sqlx::query(
        "UPDATE whatsapp_outbound_messages SET state='SENDING',attempts=attempts+1 WHERE id=$1",
    )
    .bind(id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    let chat_id = WahaClient::chat_id(&recipient);
    let send = waha.send_text(&chat_id, &body).await;
    match send {
        Ok(provider_id) => {
            sqlx::query(
                "UPDATE whatsapp_outbound_messages SET state='SENT',sent_at=now(),provider_message_id=$2,last_error=NULL WHERE id=$1",
            )
            .bind(id)
            .bind(provider_id)
            .execute(pool)
            .await?;
            sqlx::query(
                "INSERT INTO whatsapp_session_pacing (session_name,last_sent_at,updated_at) VALUES ($1,now(),now()) \
                 ON CONFLICT (session_name) DO UPDATE SET last_sent_at=now(),updated_at=now()",
            )
            .bind(&waha.session)
            .execute(pool)
            .await?;
            if let Some(ch) = context.get("challenge_id").and_then(|v| v.as_str())
                && let Ok(cid) = Uuid::parse_str(ch)
            {
                let _ = sqlx::query(
                    "UPDATE otp_challenges SET delivery_state='SENT' WHERE id=$1 AND purpose='TRANSFER'",
                )
                .bind(cid)
                .execute(pool)
                .await;
            }
        }
        Err(_) => {
            let backoff = std::cmp::min(300, 2_i64.pow(attempts.min(8) as u32));
            let dead = attempts >= max_attempts;
            sqlx::query(
                "UPDATE whatsapp_outbound_messages SET state=$2,last_error='SEND_FAILED',next_attempt_at=now()+make_interval(secs=>$3) WHERE id=$1",
            )
            .bind(id)
            .bind(if dead { "FAILED" } else { "QUEUED" })
            .bind(if dead { 0 } else { backoff })
            .execute(pool)
            .await?;
            if dead
                && let Some(ch) = context.get("challenge_id").and_then(|v| v.as_str())
                && let Ok(cid) = Uuid::parse_str(ch)
            {
                let _ = sqlx::query(
                    "UPDATE otp_challenges SET delivery_state='FAILED',consumed_at=now() WHERE id=$1 AND consumed_at IS NULL",
                )
                .bind(cid)
                .execute(pool)
                .await;
            }
        }
    }
    Ok(true)
}
