//! CR-2-07 Phase C P2: financial-correctness acceptance tests.
#![cfg(feature = "db-tests")]
mod common;
use dr_persistence::checkout;
use sqlx::PgPool;

#[sqlx::test(migrations = "../../db/migrations")]
async fn at46_cumulative_refund_capped_at_capture(pool: PgPool) {
    let (payment, items, amount) = common::captured_order(&pool, 1).await;
    let item = items[0];
    // The refundable ceiling is the item's RENT allocation, not the full
    // captured amount (which also covers DEPOSIT).
    let rent_alloc: i64 = sqlx::query_scalar(
        "SELECT allocated_paise::bigint FROM payment_allocations WHERE payment_id=$1 AND order_item_id=$2 AND component='RENT'",
    )
    .bind(payment)
    .bind(item)
    .fetch_one(&pool)
    .await
    .unwrap();
    let first = rent_alloc / 4;
    // First partial refund: false = NEW reservation.
    let (r1, replay) = checkout::reserve_refund(&pool, payment, first, "AT46-P1", (item, "RENT"))
        .await
        .unwrap();
    assert!(!replay, "first refund is new");
    // Same business_ref replays: true, same id — no new ledger/provider work.
    let (r1b, replay2) = checkout::reserve_refund(&pool, payment, first, "AT46-P1", (item, "RENT"))
        .await
        .unwrap();
    assert!(
        replay2 && r1b == r1,
        "same business_ref replays idempotently"
    );
    // Reserve the exact remaining refundable balance.
    let remaining = rent_alloc - first;
    let (_r2, replay3) =
        checkout::reserve_refund(&pool, payment, remaining, "AT46-P2", (item, "RENT"))
            .await
            .unwrap();
    assert!(!replay3, "remaining refund is new");
    // Any further refund must fail with exactly RefundCap.
    let over = checkout::reserve_refund(&pool, payment, 1, "AT46-P3", (item, "RENT")).await;
    assert!(
        matches!(over, Err(checkout::CheckoutError::RefundCap)),
        "further refund must be RefundCap, got {over:?}"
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
