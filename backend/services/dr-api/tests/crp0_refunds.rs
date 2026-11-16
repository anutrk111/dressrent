#![cfg(feature = "db-tests")]
//! CR-P0-04: provider refund commands, unknown outcomes, per-item limits.
mod common;
use common::*;
use dr_integrations::{MockProvider, Outcome};
use dr_persistence::checkout::{self, CheckoutError};
use sqlx::PgPool;
use uuid::Uuid;

async fn reserved(pool: &PgPool, scope: &str, id: Uuid) -> (i64, i64, i64) {
    sqlx::query_as("SELECT funded_paise,reserved_paise,completed_paise FROM money_balances WHERE scope_type=$1 AND scope_id=$2")
        .bind(scope)
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn alloc(pool: &PgPool, payment: Uuid, item: Uuid, component: &str) -> Uuid {
    sqlx::query_scalar("SELECT id FROM payment_allocations WHERE payment_id=$1 AND order_item_id=$2 AND component=$3")
        .bind(payment)
        .bind(item)
        .bind(component)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn refund_state(pool: &PgPool, id: Uuid) -> String {
    sqlx::query_scalar("SELECT state FROM refund_requests WHERE id=$1")
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn crp0_refund_same_key_same_body_replay(pool: PgPool) {
    let (payment, items, _) = captured_order(&pool, 1).await;
    let (a, replay_a) =
        checkout::reserve_refund(&pool, payment, 5000, "r-1", (items[0], "DEPOSIT"))
            .await
            .unwrap();
    let (b, replay_b) =
        checkout::reserve_refund(&pool, payment, 5000, "r-1", (items[0], "DEPOSIT"))
            .await
            .unwrap();
    assert_eq!((a, replay_a, replay_b), (b, false, true));
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM refund_requests WHERE business_ref='r-1'"
        )
        .await,
        1
    );
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM provider_commands WHERE business_ref='r-1'"
        )
        .await,
        1
    );
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM outbox_events WHERE event_type='refund.requested'"
        )
        .await,
        1
    );
    assert_eq!(
        reserved(&pool, "PAYMENT", payment).await.1,
        5000,
        "reserved once, not twice"
    );
    assert_system_invariants(&pool).await;
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn crp0_refund_same_key_changed_amount_409(pool: PgPool) {
    let (payment, items, _) = captured_order(&pool, 1).await;
    checkout::reserve_refund(&pool, payment, 5000, "r-2", (items[0], "DEPOSIT"))
        .await
        .unwrap();
    let again = checkout::reserve_refund(&pool, payment, 6000, "r-2", (items[0], "DEPOSIT")).await;
    assert!(
        matches!(again, Err(CheckoutError::IdempotencyConflict)),
        "{again:?}"
    );
    assert_eq!(reserved(&pool, "PAYMENT", payment).await.1, 5000);
    assert_eq!(
        count(&pool, "SELECT count(*) FROM refund_requests").await,
        1
    );
}

/// Racing reservations never exceed the item's funded deposit.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn crp0_parallel_refunds_never_exceed_capture(pool: PgPool) {
    let (payment, items, _) = captured_order(&pool, 1).await; // deposit 20000
    let mut tasks = Vec::new();
    for i in 0..10 {
        let pool = pool.clone();
        let item = items[0];
        tasks.push(tokio::spawn(async move {
            checkout::reserve_refund(&pool, payment, 5000, &format!("par-{i}"), (item, "DEPOSIT"))
                .await
                .is_ok()
        }));
    }
    let mut won = 0;
    for t in tasks {
        if t.await.unwrap() {
            won += 1;
        }
    }
    assert_eq!(won, 4, "20000 / 5000");
    let a = alloc(&pool, payment, items[0], "DEPOSIT").await;
    assert_eq!(reserved(&pool, "ALLOCATION", a).await, (20000, 20000, 0));
    let (funded, res, done) = reserved(&pool, "PAYMENT", payment).await;
    assert!(res + done <= funded);
    assert_system_invariants(&pool).await;
}

/// One item's deposit never subsidises another item's refund.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn crp0_item_deposit_isolation(pool: PgPool) {
    let (payment, items, _) = captured_order(&pool, 2).await;
    checkout::reserve_refund(&pool, payment, 20000, "iso-a", (items[0], "DEPOSIT"))
        .await
        .unwrap();
    // Item A's deposit is exhausted; the payment still has B's deposit funded.
    let over = checkout::reserve_refund(&pool, payment, 1, "iso-a2", (items[0], "DEPOSIT")).await;
    assert!(matches!(over, Err(CheckoutError::RefundCap)), "{over:?}");
    let b = alloc(&pool, payment, items[1], "DEPOSIT").await;
    assert_eq!(reserved(&pool, "ALLOCATION", b).await.1, 0, "B untouched");
    checkout::reserve_refund(&pool, payment, 20000, "iso-b", (items[1], "DEPOSIT"))
        .await
        .unwrap();
    assert_system_invariants(&pool).await;
}

/// Provider executes the refund but the response is lost: UNKNOWN, reservation
/// kept, reconciled by lookup - the provider never sees a second refund.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn crp0_lost_refund_response_no_duplicate(pool: PgPool) {
    let gw = MockProvider::default();
    let (payment, items, _) = captured_order(&pool, 1).await;
    let (refund, _) =
        checkout::reserve_refund(&pool, payment, 20000, "lost-1", (items[0], "DEPOSIT"))
            .await
            .unwrap();
    gw.lose_response_for("refund", "lost-1");
    checkout::dispatch_refund(&pool, &gw, refund).await.unwrap();
    assert_eq!(refund_state(&pool, refund).await, "UNKNOWN");
    assert_eq!(
        reserved(&pool, "PAYMENT", payment).await.1,
        20000,
        "reservation retained"
    );
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM finance_reconciliation_queue WHERE kind='REFUND'"
        )
        .await,
        1
    );
    checkout::dispatch_refund(&pool, &gw, refund).await.unwrap(); // reconcile by lookup
    assert_eq!(refund_state(&pool, refund).await, "COMPLETED");
    checkout::dispatch_refund(&pool, &gw, refund).await.unwrap(); // replay is a no-op
    assert_eq!(gw.command_count("refund"), 1, "single provider-side refund");
    assert_eq!(
        gw.call_count("refund", "lost-1"),
        1,
        "reconcile used lookup, not a resend"
    );
    assert_eq!(reserved(&pool, "PAYMENT", payment).await, (40000, 0, 20000));
    assert_system_invariants(&pool).await;
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn crp0_unknown_keeps_reservation(pool: PgPool) {
    let gw = MockProvider::default();
    let (payment, items, _) = captured_order(&pool, 1).await;
    let (refund, _) =
        checkout::reserve_refund(&pool, payment, 20000, "unk-1", (items[0], "DEPOSIT"))
            .await
            .unwrap();
    checkout::dispatch_refund(&pool, &gw, refund).await.unwrap(); // accepted, Pending
    assert_eq!(refund_state(&pool, refund).await, "EXECUTING");
    gw.set_outcome("refund:unk-1", Outcome::Unknown).unwrap();
    for _ in 0..3 {
        checkout::dispatch_refund(&pool, &gw, refund).await.unwrap();
        assert_eq!(refund_state(&pool, refund).await, "UNKNOWN");
        assert_eq!(
            reserved(&pool, "PAYMENT", payment).await.1,
            20000,
            "kept until reconciled"
        );
    }
    assert_eq!(gw.call_count("refund", "unk-1"), 1, "never blindly resent");
    assert_eq!(count(&pool, "SELECT count(*) FROM finance_reconciliation_queue WHERE kind='REFUND' AND state='UNKNOWN'").await, 1);
    assert_system_invariants(&pool).await;
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn crp0_definitive_failure_releases_once(pool: PgPool) {
    let gw = MockProvider::default();
    let (payment, items, _) = captured_order(&pool, 1).await;
    let (refund, _) =
        checkout::reserve_refund(&pool, payment, 20000, "fail-1", (items[0], "DEPOSIT"))
            .await
            .unwrap();
    checkout::dispatch_refund(&pool, &gw, refund).await.unwrap();
    gw.set_outcome("refund:fail-1", Outcome::Failed).unwrap();
    checkout::dispatch_refund(&pool, &gw, refund).await.unwrap();
    assert_eq!(refund_state(&pool, refund).await, "FAILED");
    checkout::dispatch_refund(&pool, &gw, refund).await.unwrap(); // second pass: no double release
    let a = alloc(&pool, payment, items[0], "DEPOSIT").await;
    assert_eq!(reserved(&pool, "PAYMENT", payment).await, (40000, 0, 0));
    assert_eq!(reserved(&pool, "ALLOCATION", a).await, (20000, 0, 0));
    // Funds are available again under a NEW business reference.
    checkout::reserve_refund(&pool, payment, 20000, "fail-1-retry", (items[0], "DEPOSIT"))
        .await
        .unwrap();
    assert_system_invariants(&pool).await;
}

/// Late capture full refund: reserved once, executed once, cash fully unwound.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn crp0_full_refund_once_after_late_capture(pool: PgPool) {
    let gw = MockProvider::default();
    let (u, d, p) = (
        unit(&pool).await,
        slot(&pool, "DELIVERY", 1).await,
        slot(&pool, "PICKUP", 1).await,
    );
    let who = user(&pool).await;
    let (session, payment, amount) = paid_session(
        &pool,
        who,
        &[item(
            u,
            &dt("2026-11-10"),
            &dt("2026-11-12"),
            Some((d, "m")),
            Some((p, "m")),
        )],
    )
    .await;
    make_stale(&pool, session).await;
    sweep(&pool).await;
    dr_persistence::availability::hold_resources(
        &pool,
        &[],
        &[(p, "thief".into())],
        "[2026-12-01,2026-12-02)",
        "[2026-12-01,2026-12-02)",
        Uuid::new_v4(),
        600,
    )
    .await
    .unwrap();
    assert_eq!(
        checkout::process_capture(&pool, &evidence(session, amount))
            .await
            .unwrap(),
        "FULL_REFUND"
    );
    drain_outbox_with(&pool, &gw).await; // worker submits; provider says Pending
    let refund: Uuid = sqlx::query_scalar("SELECT id FROM refund_requests")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(refund_state(&pool, refund).await, "EXECUTING");
    gw.set_outcome(&format!("refund:refund:{payment}:full"), Outcome::Succeeded)
        .unwrap();
    sqlx::query(
        "UPDATE outbox_events SET next_attempt_at=now() WHERE event_type='refund.requested'",
    )
    .execute(&pool)
    .await
    .unwrap();
    drain_outbox_with(&pool, &gw).await;
    assert_eq!(refund_state(&pool, refund).await, "COMPLETED");
    sqlx::query("UPDATE outbox_events SET next_attempt_at=now()")
        .execute(&pool)
        .await
        .unwrap();
    drain_outbox_with(&pool, &gw).await; // extra passes change nothing
    assert_eq!(gw.command_count("refund"), 1);
    assert_eq!(
        reserved(&pool, "PAYMENT", payment).await,
        (amount, 0, amount)
    );
    let gateway_net = count(&pool, "SELECT COALESCE(SUM(debit_paise-credit_paise),0)::bigint FROM ledger_entries WHERE account_key='GATEWAY_CLEARING'").await;
    let payable_net = count(&pool, "SELECT COALESCE(SUM(credit_paise-debit_paise),0)::bigint FROM ledger_entries WHERE account_key='CUSTOMER_REFUND_PAYABLE'").await;
    assert_eq!(
        (gateway_net, payable_net),
        (0, 0),
        "cash and obligation fully unwound"
    );
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM payments WHERE state='REFUNDED'"
        )
        .await,
        1
    );
    assert_system_invariants(&pool).await;
}

/// Cancelling one item reserves only that item's allocations (BR-27/50/55).
#[sqlx::test(migrations = "../../../db/migrations")]
async fn crp0_cancel_reserves_only_that_item(pool: PgPool) {
    let (payment, items, _) = captured_order(&pool, 2).await;
    let owner: Uuid = sqlx::query_scalar(
        "SELECT o.user_id FROM orders o JOIN order_items i ON i.order_id=o.id WHERE i.id=$1",
    )
    .bind(items[0])
    .fetch_one(&pool)
    .await
    .unwrap();
    dr_persistence::order_ops::cancel_item(&pool, items[0], owner)
        .await
        .unwrap();
    let (a_rent, a_dep) = (
        alloc(&pool, payment, items[0], "RENT").await,
        alloc(&pool, payment, items[0], "DEPOSIT").await,
    );
    let (b_rent, b_dep) = (
        alloc(&pool, payment, items[1], "RENT").await,
        alloc(&pool, payment, items[1], "DEPOSIT").await,
    );
    assert_eq!(reserved(&pool, "ALLOCATION", a_rent).await.1, 20000);
    assert_eq!(reserved(&pool, "ALLOCATION", a_dep).await.1, 20000);
    assert_eq!(reserved(&pool, "ALLOCATION", b_rent).await.1, 0);
    assert_eq!(reserved(&pool, "ALLOCATION", b_dep).await.1, 0);
    assert_eq!(reserved(&pool, "PAYMENT", payment).await.1, 40000);
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM provider_commands WHERE operation='refund'"
        )
        .await,
        1
    );
    assert_system_invariants(&pool).await;
}
