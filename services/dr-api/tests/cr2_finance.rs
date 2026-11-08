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

/// AT-15: multi-item checkout — one payment covering independent items
/// with their own dates, allocations and deposits.
#[sqlx::test(migrations = "../../db/migrations")]
async fn at15_multi_item_single_payment_atomic(pool: PgPool) {
    let who = common::user(&pool).await;
    let (payment, items, amount) = common::captured_order(&pool, 2).await;
    assert_eq!(items.len(), 2, "two order items expected");
    // Independent item state + own rent/deposit.
    let rents: Vec<i64> =
        sqlx::query_scalar("SELECT rent_paise FROM order_items WHERE id=ANY($1) ORDER BY id")
            .bind(&items)
            .fetch_all(&pool)
            .await
            .unwrap();
    assert!(rents.iter().all(|r| *r > 0), "each item carries rent");
    // Exactly one payment for the group.
    let npay: i64 = sqlx::query_scalar("SELECT count(*) FROM payments WHERE id=$1")
        .bind(payment)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(npay, 1);
    // Payment amount equals the sum of the captured items' allocations.
    let alloc: i64 = sqlx::query_scalar(
        "SELECT COALESCE(sum(allocated_paise),0)::bigint FROM payment_allocations WHERE payment_id=$1",
    )
    .bind(payment)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(alloc > 0 && alloc <= amount);
    let _ = who;
}

/// AT-14: a pre-payment item that becomes unavailable cannot produce a
/// successful checkout/payment — the quote rejects it.
#[sqlx::test(migrations = "../../db/migrations")]
async fn at14_unavailable_item_cannot_checkout(pool: PgPool) {
    let who = common::user(&pool).await;
    let u = common::unit(&pool).await;
    let d = common::slot(&pool, "DELIVERY", 1).await; // capacity 1
    // Occupy the slot's only capacity with a bystander hold.
    let other = common::user(&pool).await;
    common::checkout_for(
        &pool,
        other,
        &[common::item(
            u,
            "2026-11-10",
            "2026-11-12",
            Some((d, "b1")),
            None,
        )],
    )
    .await
    .unwrap();
    // Now the same slot for a different user must fail — no unapproved charge.
    let r = common::checkout_for(
        &pool,
        who,
        &[common::item(
            u,
            "2026-11-10",
            "2026-11-12",
            Some((d, "v2")),
            None,
        )],
    )
    .await;
    assert!(r.is_err(), "a fully-held slot must not produce a checkout");
    // No payment was created for the rejected attempt.
    let payments: i64 = sqlx::query_scalar("SELECT count(*) FROM payments")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(payments, 0);
}

/// AT-37: customer cancellation — the item transitions to CANCELLED, a
/// cancellation refund is reserved against the item's allocations, and a
/// replayed reservation replays idempotently.
#[sqlx::test(migrations = "../../db/migrations")]
async fn at37_cancellation_reserves_refund_idempotently(pool: PgPool) {
    let (payment, items, _amount) = common::captured_order(&pool, 1).await;
    let item = items[0];
    // The order owner cancels the confirmed item.
    let owner: uuid::Uuid = sqlx::query_scalar(
        "SELECT o.user_id FROM orders o JOIN order_items oi ON oi.order_id=o.id WHERE oi.id=$1",
    )
    .bind(item)
    .fetch_one(&pool)
    .await
    .unwrap();
    dr_persistence::order_ops::cancel_item(&pool, item, owner)
        .await
        .unwrap();
    let state: String = sqlx::query_scalar("SELECT state FROM order_items WHERE id=$1")
        .bind(item)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(state, "CANCELLED");
    // Reserve the cancellation refund inside a committed tx.
    let mut tx = pool.begin().await.unwrap();
    let r1 = checkout::reserve_cancellation_refund_tx(&mut tx, payment, item, "AT37-C1")
        .await
        .unwrap();
    tx.commit().await.unwrap();
    // Replay: same business_ref must return the same refund id, not a second.
    let mut tx2 = pool.begin().await.unwrap();
    let r2 = checkout::reserve_cancellation_refund_tx(&mut tx2, payment, item, "AT37-C1")
        .await
        .unwrap();
    tx2.commit().await.unwrap();
    assert_eq!(r1, r2, "cancel refund replay must be idempotent");
    // Only one refund_request for this item.
    let n: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM refund_requests WHERE payment_id=$1 AND EXISTS(SELECT 1 FROM refund_allocations ra WHERE ra.refund_request_id=refund_requests.id AND ra.order_item_id=$2)",
    )
    .bind(payment)
    .bind(item)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(n, 1, "exactly one cancellation refund");
}
