use dr_persistence::whatsapp_outbound;

#[test]
fn transfer_otp_message_template() {
    let body = whatsapp_outbound::transfer_otp_message("123456");
    assert!(body.contains("123456"));
    assert!(!body.contains("{{"));
    assert!(body.to_lowercase().contains("outfixx"));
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
}
