use dr_persistence::whatsapp_outbound;

#[test]
fn transfer_otp_message_template() {
    let body = whatsapp_outbound::transfer_otp_message("123456");
    assert!(body.contains("123456"));
    assert!(!body.contains("{{"));
    assert!(body.to_lowercase().contains("outfixx"));
}

#[test]
fn pacing_delay_within_configured_bounds() {
    unsafe {
        std::env::set_var("WAHA_MESSAGE_DELAY_MIN_MS", "5000");
        std::env::set_var("WAHA_MESSAGE_DELAY_MAX_MS", "7000");
    }
    for _ in 0..50 {
        let d = whatsapp_outbound::pacing_delay_ms();
        assert!((5000..=7000).contains(&d), "delay {d} out of bounds");
    }
}

#[test]
fn sleep_for_wake_respects_minimum_idle() {
    use std::time::Duration;
    let idle = whatsapp_outbound::sleep_for_wake(None);
    assert_eq!(idle, Duration::from_secs(2));
    let now = chrono::Utc::now() - chrono::Duration::seconds(1);
    let min = whatsapp_outbound::sleep_for_wake(Some(now));
    assert_eq!(min, Duration::from_millis(50));
}

#[cfg(feature = "db-tests")]
mod db {
    use super::*;
    use sqlx::PgPool;

    #[sqlx::test(migrations = "../../../db/migrations")]
    async fn whatsapp_enqueue_idempotent(pool: PgPool) {
        let k = "test:idempotency:1";
        let a = whatsapp_outbound::enqueue(
            &pool,
            k,
            "outfixx-main",
            "919999999999",
            "body",
            "TEST",
            serde_json::json!({}),
        )
        .await
        .expect("first");
        let b = whatsapp_outbound::enqueue(
            &pool,
            k,
            "outfixx-main",
            "919999999999",
            "other",
            "TEST",
            serde_json::json!({}),
        )
        .await
        .expect("second");
        assert_eq!(a, b);
        let n: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM whatsapp_outbound_messages WHERE idempotency_key=$1",
        )
        .bind(k)
        .fetch_one(&pool)
        .await
        .expect("count");
        assert_eq!(n, 1);
    }

    #[sqlx::test(migrations = "../../../db/migrations")]
    async fn whatsapp_next_wake_at_pacing_gate(pool: PgPool) {
        let future = chrono::Utc::now() + chrono::Duration::seconds(30);
        sqlx::query(
            "INSERT INTO whatsapp_session_pacing (session_name, next_send_after) VALUES ('outfixx-main', $1) \
             ON CONFLICT (session_name) DO UPDATE SET next_send_after = $1",
        )
        .bind(future)
        .execute(&pool)
        .await
        .expect("pacing");
        let wake = whatsapp_outbound::next_wake_at(&pool, "outfixx-main")
            .await
            .expect("wake")
            .expect("some");
        assert_eq!(wake.timestamp(), future.timestamp());
    }
}
