//! CR-2-07 Phase C P2: financial-correctness acceptance tests.
#![cfg(feature = "db-tests")]
mod common;
use dr_persistence::checkout;
use sqlx::PgPool;

#[sqlx::test(migrations = "../../../db/migrations")]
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
#[sqlx::test(migrations = "../../../db/migrations")]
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
    // Exact equality: payment amount equals the sum of its allocations.
    let alloc: i64 = sqlx::query_scalar(
        "SELECT COALESCE(sum(allocated_paise),0)::bigint FROM payment_allocations WHERE payment_id=$1",
    )
    .bind(payment)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(alloc, amount, "payment must equal the allocation sum");
    // Both items belong to the SAME order.
    let orders: Vec<uuid::Uuid> =
        sqlx::query_scalar("SELECT order_id FROM order_items WHERE id=ANY($1)")
            .bind(&items)
            .fetch_all(&pool)
            .await
            .unwrap();
    assert!(
        orders.windows(2).all(|w| w[0] == w[1]),
        "items share one order"
    );
    // Independent RENT and DEPOSIT allocations per item.
    for it in &items {
        let comps: Vec<String> = sqlx::query_scalar(
            "SELECT component FROM payment_allocations WHERE order_item_id=$1 ORDER BY component",
        )
        .bind(it)
        .fetch_all(&pool)
        .await
        .unwrap();
        assert!(
            comps.contains(&"RENT".to_string()) && comps.contains(&"DEPOSIT".to_string()),
            "item {it} must have RENT and DEPOSIT allocations"
        );
    }
    // Independent occupied ranges per item (its own rental window).
    let ranges: Vec<String> = sqlx::query_scalar(
        "SELECT occupied_range::text FROM order_items WHERE id=ANY($1) ORDER BY id",
    )
    .bind(&items)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(ranges.len(), 2, "each item has its own occupied range");
    let _ = who;
}

/// AT-15 atomicity: a fault on the second item's reservation must roll
/// back the entire checkout — no partial occupancy, capacity or payment.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn at15_second_item_fault_rolls_back_checkout(pool: PgPool) {
    let who = common::user(&pool).await;
    // hold_resources_tx sorts units by UUID — the fault must target the
    // deterministically-LATER unit so the first item's mutation is attempted
    // before the injected failure.
    let a = common::unit(&pool).await;
    let b = common::unit(&pool).await;
    let (u1, u2) = if a < b { (a, b) } else { (b, a) };
    let d = common::slot(&pool, "DELIVERY", 5).await;
    let occ0: i64 = sqlx::query_scalar("SELECT count(*) FROM unit_occupancy WHERE state='HELD'")
        .fetch_one(&pool)
        .await
        .unwrap();
    // Fault on the SECOND item's unit_occupancy insert — a trigger that
    // fails on the unit_id of the second item.
    sqlx::query(
        &format!("CREATE OR REPLACE FUNCTION at15_fault() RETURNS trigger LANGUAGE plpgsql AS $f$ BEGIN IF NEW.unit_id='{u2}' THEN RAISE EXCEPTION 'at15_second_item_fault'; END IF; RETURN NEW; END; $f$"),
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("CREATE TRIGGER at15_fault BEFORE INSERT ON unit_occupancy FOR EACH ROW EXECUTE FUNCTION at15_fault()")
        .execute(&pool)
        .await
        .unwrap();
    let r = common::checkout_for(
        &pool,
        who,
        &[
            common::item(
                u1,
                &common::dt("2026-11-10"),
                &common::dt("2026-11-12"),
                Some((d, "v1")),
                None,
            ),
            common::item(
                u2,
                &common::dt("2026-11-10"),
                &common::dt("2026-11-12"),
                Some((d, "v1")),
                None,
            ),
        ],
    )
    .await;
    assert!(r.is_err(), "second-item fault must fail the whole checkout");
    // Nothing partial survived: no held occupancy beyond baseline.
    sqlx::query("DROP TRIGGER IF EXISTS at15_fault ON unit_occupancy")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DROP FUNCTION IF EXISTS at15_fault")
        .execute(&pool)
        .await
        .unwrap();
    let occ1: i64 = sqlx::query_scalar("SELECT count(*) FROM unit_occupancy WHERE state='HELD'")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(occ1, occ0, "atomic rollback: no partial occupancy left");
    let payments: i64 = sqlx::query_scalar("SELECT count(*) FROM payments")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(payments, 0, "no payment on rolled-back checkout");
}

/// AT-14: a pre-payment item that becomes unavailable cannot produce a
/// successful checkout/payment — the quote rejects it.
#[sqlx::test(migrations = "../../../db/migrations")]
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
            &common::dt("2026-11-10"),
            &common::dt("2026-11-12"),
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
            &common::dt("2026-11-10"),
            &common::dt("2026-11-12"),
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

/// AT-37: customer cancellation — cancel_item reserves the cancellation
/// refund atomically; a retry must not create additional refunds.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn at37_cancel_item_reserves_refund_once(pool: PgPool) {
    let (_payment, items, _amount) = common::captured_order(&pool, 1).await;
    let item = items[0];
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
    assert_eq!(
        sqlx::query_scalar::<_, String>("SELECT state FROM order_items WHERE id=$1")
            .bind(item)
            .fetch_one(&pool)
            .await
            .unwrap(),
        "CANCELLED"
    );
    // cancel_item reserves component-level refunds under refund-cancel:{item}
    // — total refunded equals the item's allocated payment.
    let alloc_total: i64 = sqlx::query_scalar(
        "SELECT COALESCE(sum(allocated_paise),0)::bigint FROM payment_allocations WHERE order_item_id=$1",
    )
    .bind(item)
    .fetch_one(&pool)
    .await
    .unwrap();
    let refunded: i64 = sqlx::query_scalar(
        "SELECT COALESCE(sum(ra.paise),0)::bigint FROM refund_allocations ra JOIN refund_requests r ON r.id=ra.refund_request_id WHERE ra.order_item_id=$1 AND r.reason='CUSTOMER_CANCELLATION'",
    )
    .bind(item)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        refunded, alloc_total,
        "cancellation refunds the item's paid amount"
    );
    // Retry via the real path is rejected (already CANCELLED) — no new refunds.
    assert!(
        dr_persistence::order_ops::cancel_item(&pool, item, owner)
            .await
            .is_err()
    );
    let refunded2: i64 = sqlx::query_scalar(
        "SELECT COALESCE(sum(ra.paise),0)::bigint FROM refund_allocations ra JOIN refund_requests r ON r.id=ra.refund_request_id WHERE ra.order_item_id=$1 AND r.reason='CUSTOMER_CANCELLATION'",
    )
    .bind(item)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        refunded2, refunded,
        "retry must not change the refunded total"
    );
}

/// AT-14: item unavailable before payment — original quote can't pay, a
/// revised quote must be created and explicitly accepted before payment.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn at14_requote_requires_explicit_acceptance(pool: PgPool) {
    let who = common::user(&pool).await;
    // Customer A's quote holds two units on two slots.
    let (u1, u2) = (common::unit(&pool).await, common::unit(&pool).await);
    let (d1, d2) = (
        common::slot(&pool, "DELIVERY", 1).await,
        common::slot(&pool, "DELIVERY", 1).await,
    );
    let q1 = dr_persistence::checkout::create_quote(
        &pool,
        who,
        &[
            common::item(
                u1,
                &common::dt("2026-11-10"),
                &common::dt("2026-11-12"),
                Some((d1, "v1")),
                None,
            ),
            common::item(
                u2,
                &common::dt("2026-11-10"),
                &common::dt("2026-11-12"),
                Some((d2, "v2")),
                None,
            ),
        ],
    )
    .await
    .unwrap();
    // Customer B takes u1 — it's now unavailable to A regardless of slot.
    let other = common::user(&pool).await;
    common::checkout_for(
        &pool,
        other,
        &[common::item(
            u1,
            &common::dt("2026-11-10"),
            &common::dt("2026-11-12"),
            Some((d1, "b1")),
            None,
        )],
    )
    .await
    .unwrap();
    let agreement: uuid::Uuid =
        sqlx::query_scalar("SELECT id FROM agreement_versions WHERE kind='CUSTOMER' LIMIT 1")
            .fetch_one(&pool)
            .await
            .unwrap();
    // Original quote (still contains unavailable u1) must fail.
    let orig = dr_persistence::checkout::create_checkout(&pool, who, q1, agreement).await;
    assert!(orig.is_err(), "quote with unavailable u1 must not checkout");
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM payments")
            .fetch_one(&pool)
            .await
            .unwrap(),
        0,
        "no payment on the rejected quote"
    );
    // Revised quote: only the still-available u2 — a genuinely different,
    // recalculated quote the customer must explicitly accept.
    let q2 = dr_persistence::checkout::create_quote(
        &pool,
        who,
        &[common::item(
            u2,
            &common::dt("2026-11-10"),
            &common::dt("2026-11-12"),
            Some((d2, "v2")),
            None,
        )],
    )
    .await
    .unwrap();
    let accepted = dr_persistence::checkout::create_checkout(&pool, who, q2, agreement).await;
    assert!(
        accepted.is_ok(),
        "revised quote must be payable on acceptance"
    );
    // Only the revised quote produced a checkout session for customer A.
    let sessions: i64 =
        sqlx::query_scalar("SELECT count(*) FROM checkout_sessions WHERE user_id=$1")
            .bind(who)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(
        sessions, 1,
        "only the accepted revised quote creates a session"
    );
    // Customer B's hold is unaffected.
    let b_sessions: i64 =
        sqlx::query_scalar("SELECT count(*) FROM checkout_sessions WHERE user_id=$1")
            .bind(other)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(b_sessions, 1, "bystander's hold is preserved");
    // A different customer cannot accept A's quote.
    let stranger = common::user(&pool).await;
    assert!(
        dr_persistence::checkout::create_checkout(&pool, stranger, q2, agreement)
            .await
            .is_err(),
        "another customer's quote must not be acceptable"
    );
}
