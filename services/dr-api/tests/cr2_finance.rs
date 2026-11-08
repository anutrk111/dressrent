//! CR-2-07 Phase C P2: financial-correctness acceptance tests.
#![cfg(feature = "db-tests")]
mod common;
use dr_persistence::checkout;
use sqlx::PgPool;

#[sqlx::test(migrations = "../../db/migrations")]
async fn at46_cumulative_refund_capped_at_capture(pool: PgPool) {
    let (payment, items, amount) = common::captured_order(&pool, 1).await;
    let item = items[0];
    // Per-component allocations — the refundable ceilings are per component.
    let rent_alloc: i64 = sqlx::query_scalar(
        "SELECT allocated_paise::bigint FROM payment_allocations WHERE payment_id=$1 AND order_item_id=$2 AND component='RENT'",
    )
    .bind(payment).bind(item).fetch_one(&pool).await.unwrap();
    let dep_alloc: i64 = sqlx::query_scalar(
        "SELECT allocated_paise::bigint FROM payment_allocations WHERE payment_id=$1 AND order_item_id=$2 AND component='DEPOSIT'",
    )
    .bind(payment).bind(item).fetch_one(&pool).await.unwrap();

    // 1. Partial RENT refund: false = NEW reservation.
    let p1 = rent_alloc / 4;
    let (r1, replay) = checkout::reserve_refund(&pool, payment, p1, "AT46-R1", (item, "RENT"))
        .await
        .unwrap();
    assert!(!replay);
    // 2. Same business_ref replays: true, same id — no new ledger/provider row.
    let cmd_before: i64 = sqlx::query_scalar("SELECT count(*) FROM provider_commands")
        .fetch_one(&pool)
        .await
        .unwrap();
    let (r1b, replay2) = checkout::reserve_refund(&pool, payment, p1, "AT46-R1", (item, "RENT"))
        .await
        .unwrap();
    assert!(replay2 && r1b == r1, "replay returns same refund id");
    let cmd_after: i64 = sqlx::query_scalar("SELECT count(*) FROM provider_commands")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(
        cmd_after, cmd_before,
        "idempotent replay creates no provider command"
    );
    // 3. Exact remaining RENT refundable succeeds.
    let rem = rent_alloc - p1;
    let (_r2, replay3) = checkout::reserve_refund(&pool, payment, rem, "AT46-R2", (item, "RENT"))
        .await
        .unwrap();
    assert!(!replay3, "remaining RENT refund is new");
    // 4. Any further RENT refund → exactly RefundCap.
    let over = checkout::reserve_refund(&pool, payment, 1, "AT46-R3", (item, "RENT")).await;
    assert!(
        matches!(over, Err(checkout::CheckoutError::RefundCap)),
        "got {over:?}"
    );
    // 5. DEPOSIT is an independent ceiling — its allocation is untouched by RENT refunds.
    let (_r3, _) =
        checkout::reserve_refund(&pool, payment, dep_alloc, "AT46-D1", (item, "DEPOSIT"))
            .await
            .unwrap();
    let over_dep = checkout::reserve_refund(&pool, payment, 1, "AT46-D2", (item, "DEPOSIT")).await;
    assert!(
        matches!(over_dep, Err(checkout::CheckoutError::RefundCap)),
        "DEPOSIT cap independent, got {over_dep:?}"
    );
    // 6. Cumulative refunds ≤ captured amount at payment level.
    let total: i64 = sqlx::query_scalar(
        "SELECT COALESCE(sum(amount_paise),0)::bigint FROM refund_requests WHERE payment_id=$1 AND state NOT IN ('FAILED','CANCELLED')",
    )
    .bind(payment).fetch_one(&pool).await.unwrap();
    assert!(total <= amount, "refunds {total} exceed capture {amount}");
    // 7. Concurrent over-refund attempts cannot exceed the ceiling.
    let (a, b) = tokio::join!(
        checkout::reserve_refund(&pool, payment, 1, "AT46-C1", (item, "RENT")),
        checkout::reserve_refund(&pool, payment, 1, "AT46-C2", (item, "RENT")),
    );
    assert!(
        a.is_err() && b.is_err(),
        "concurrent over-refund both capped ({a:?},{b:?})"
    );
    let total2: i64 = sqlx::query_scalar(
        "SELECT COALESCE(sum(amount_paise),0)::bigint FROM refund_requests WHERE payment_id=$1 AND state NOT IN ('FAILED','CANCELLED')",
    )
    .bind(payment).fetch_one(&pool).await.unwrap();
    assert!(
        total2 <= amount,
        "post-concurrency total {total2} exceeds capture"
    );
}
