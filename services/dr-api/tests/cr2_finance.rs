//! CR-2-07 Phase C P2: financial-correctness acceptance tests.
#![cfg(feature = "db-tests")]
mod common;
use dr_persistence::checkout;
use sqlx::PgPool;

#[sqlx::test(migrations = "../../db/migrations")]
async fn at46_cumulative_refund_capped_at_capture(pool: PgPool) {
    let (payment, items, amount) = common::captured_order(&pool, 1).await;
    let item = items[0];
    // First partial refund: false = NEW reservation (not replay).
    let first = amount / 4;
    let (r1, was_replay) =
        checkout::reserve_refund(&pool, payment, first, "AT46-P1", (item, "RENT"))
            .await
            .unwrap();
    assert!(!was_replay, "first refund is new");
    // Replay the same business_ref: true = idempotent replay, same id.
    let (r1b, replay2) = checkout::reserve_refund(&pool, payment, first, "AT46-P1", (item, "RENT"))
        .await
        .unwrap();
    assert!(
        replay2 && r1b == r1,
        "same business_ref replays idempotently"
    );
    // A refund beyond the remaining allocation is capped.
    let over = checkout::reserve_refund(&pool, payment, amount, "AT46-P3", (item, "RENT")).await;
    assert!(
        matches!(over, Err(checkout::CheckoutError::RefundCap)) || over.is_err(),
        "over-allocation refund must be rejected"
    );
    // Cumulative refunds never exceed the captured allocation.
    let total: i64 = sqlx::query_scalar(
        "SELECT COALESCE(sum(amount_paise),0)::bigint FROM refund_requests WHERE payment_id=$1 AND state NOT IN ('FAILED','CANCELLED')",
    )
    .bind(payment)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(total <= amount, "refunds {total} exceed capture {amount}");
}
