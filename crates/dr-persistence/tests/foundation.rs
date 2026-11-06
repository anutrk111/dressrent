#![cfg(feature = "db-tests")]
use dr_persistence::*;
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

#[sqlx::test(migrations = "../../db/migrations")]
async fn p0_idempotency_replay_and_conflict(pool: PgPool) {
    let actor = Uuid::new_v4();
    let body = json!({"value":1});
    assert_eq!(echo_once(&pool, actor, "key", &body).await.unwrap(), body);
    assert_eq!(echo_once(&pool, actor, "key", &body).await.unwrap(), body);
    assert!(matches!(
        echo_once(&pool, actor, "key", &json!({"value":2})).await,
        Err(StoreError::KeyReused)
    ));
    let count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM audit_events WHERE event_type='foundation.echo'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(count, 1);
}
#[sqlx::test(migrations = "../../db/migrations")]
async fn p0_outbox_crash_recovery(pool: PgPool) {
    let id = enqueue(&pool, "foundation.noop", &json!({})).await.unwrap();
    let first = claim(&pool).await.unwrap().unwrap();
    // Crash after effect, before acknowledgement. Simulate abandoned process by expiring lease.
    consume_noop(&pool, &first).await.unwrap();
    sqlx::query("UPDATE outbox_events SET lease_until=now()-interval '1 second' WHERE id=$1")
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();
    let second = claim(&pool).await.unwrap().unwrap();
    assert!(consume_noop(&pool, &first).await.is_err());
    consume_noop(&pool, &second).await.unwrap();
    ack(&pool, &second).await.unwrap();
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM audit_events WHERE aggregate_id=$1")
        .bind(id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 1);
    // Crash before effect: new lease can perform it once.
    enqueue(&pool, "foundation.noop", &json!({})).await.unwrap();
    let abandoned = claim(&pool).await.unwrap().unwrap();
    sqlx::query("UPDATE outbox_events SET lease_until=now()-interval '1 second' WHERE id=$1")
        .bind(abandoned.id)
        .execute(&pool)
        .await
        .unwrap();
    let recovered = claim(&pool).await.unwrap().unwrap();
    consume_noop(&pool, &recovered).await.unwrap();
    ack(&pool, &recovered).await.unwrap();
}
#[sqlx::test(migrations = "../../db/migrations")]
async fn p0_audit_append_only(pool: PgPool) {
    sqlx::query("INSERT INTO audit_events(event_type) VALUES ('test')")
        .execute(&pool)
        .await
        .unwrap();
    for sql in [
        "UPDATE audit_events SET event_type='changed'",
        "DELETE FROM audit_events",
        "TRUNCATE audit_events",
    ] {
        assert!(sqlx::query(sql).execute(&pool).await.is_err());
    }
}
#[sqlx::test(migrations = "../../db/migrations")]
async fn p0_migrate_idempotent(pool: PgPool) {
    let before: i64 = sqlx::query_scalar("SELECT count(*) FROM _sqlx_migrations")
        .fetch_one(&pool)
        .await
        .unwrap();
    migrate(&pool).await.unwrap();
    migrate(&pool).await.unwrap();
    let after: i64 = sqlx::query_scalar("SELECT count(*) FROM _sqlx_migrations")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(before, after);
}
#[sqlx::test(migrations = "../../db/migrations")]
async fn p0_decisions_proposed(pool: PgPool) {
    let count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM decision_records WHERE status='PROPOSED'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(count, 13);
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM policy_versions WHERE provisional")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 13);
}
