#![cfg(feature = "db-tests")]
//! P0-02: idempotency crash-recovery lifecycle — tri-state + atomic claim.
mod common;
use common::*;
use dr_persistence::idempotency::{self, Reserve};
use uuid::Uuid;

const OP: &str = "test.operation";

async fn reserve(pool: &sqlx::PgPool, actor: Uuid, key: &str, body: &str) -> Reserve {
    idempotency::reserve(pool, actor, OP, key, body.as_bytes())
        .await
        .unwrap()
}

#[sqlx::test(migrations = "../../db/migrations")]
async fn duplicate_same_key_replays_receipt(pool: sqlx::PgPool) {
    let who = user(&pool).await;
    assert!(matches!(
        reserve(&pool, who, "k1", "b1").await,
        Reserve::Proceed
    ));
    idempotency::complete(&pool, who, OP, "k1", &serde_json::json!({"x":1}), 200)
        .await
        .unwrap();
    match reserve(&pool, who, "k1", "b1").await {
        Reserve::Replay(v, s) => {
            assert_eq!(v["x"], 1);
            assert_eq!(s, 200);
        }
        other => panic!("expected replay, got {other:?}"),
    }
}

#[sqlx::test(migrations = "../../db/migrations")]
async fn same_key_different_body_conflicts(pool: sqlx::PgPool) {
    let who = user(&pool).await;
    assert!(matches!(
        reserve(&pool, who, "k2", "b1").await,
        Reserve::Proceed
    ));
    assert!(matches!(
        reserve(&pool, who, "k2", "DIFFERENT").await,
        Reserve::Reused
    ));
}

#[sqlx::test(migrations = "../../db/migrations")]
async fn fresh_pending_blocks_replay(pool: sqlx::PgPool) {
    let who = user(&pool).await;
    assert!(matches!(
        reserve(&pool, who, "k3", "b").await,
        Reserve::Proceed
    ));
    // Still PENDING and fresh — second caller sees in-flight, not retry.
    assert!(matches!(
        reserve(&pool, who, "k3", "b").await,
        Reserve::InProgress
    ));
}

#[sqlx::test(migrations = "../../db/migrations")]
async fn stale_pending_single_claim_winner(pool: sqlx::PgPool) {
    let who = user(&pool).await;
    assert!(matches!(
        reserve(&pool, who, "k4", "b").await,
        Reserve::Proceed
    ));
    sqlx::query(
        "UPDATE idempotency_records SET created_at=now()-interval '2 minutes' WHERE actor_id=$1 AND operation=$2 AND key=$3",
    )
    .bind(who)
    .bind(OP)
    .bind("k4")
    .execute(&pool)
    .await
    .unwrap();
    // Exactly one concurrent reconciler wins the claim.
    let (a, b) = tokio::join!(
        idempotency::try_claim_pending(&pool, who, OP, "k4"),
        idempotency::try_claim_pending(&pool, who, OP, "k4"),
    );
    let wins = [a.unwrap(), b.unwrap()].iter().filter(|w| **w).count();
    assert_eq!(wins, 1, "only one reconciler may claim the pending record");
    // Claimed row is not a receipt — a new caller still sees in-flight.
    assert!(matches!(
        reserve(&pool, who, "k4", "b").await,
        Reserve::InProgress
    ));
}

#[sqlx::test(migrations = "../../db/migrations")]
async fn proven_rollback_marks_failed_and_reclaims(pool: sqlx::PgPool) {
    let who = user(&pool).await;
    assert!(matches!(
        reserve(&pool, who, "k5", "b").await,
        Reserve::Proceed
    ));
    idempotency::mark_failed(&pool, who, OP, "k5")
        .await
        .unwrap();
    // status -2 → audit kept, but the key can be reclaimed for a real retry.
    assert!(matches!(
        reserve(&pool, who, "k5", "b").await,
        Reserve::Proceed
    ));
}

#[sqlx::test(migrations = "../../db/migrations")]
async fn crash_before_effect_blocks_forever_until_stale(pool: sqlx::PgPool) {
    let who = user(&pool).await;
    assert!(matches!(
        reserve(&pool, who, "k6", "b").await,
        Reserve::Proceed
    ));
    // Crash after reserve, before effect: PENDING row, no receipt.
    let age = idempotency::pending_age_secs(&pool, who, OP, "k6")
        .await
        .unwrap();
    assert!(age.is_some(), "PENDING row must exist");
    assert!(matches!(
        reserve(&pool, who, "k6", "b").await,
        Reserve::InProgress
    ));
}
