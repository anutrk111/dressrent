#![cfg(feature = "db-tests")]
//! CR-P0-06: the operational invariant monitors must be silent on a healthy
//! system and fire on each injected corruption.
mod common;
use common::*;
use dr_persistence::{checkout, invariants};
use sqlx::PgPool;
use uuid::Uuid;

async fn codes(pool: &PgPool) -> Vec<&'static str> {
    invariants::check(pool)
        .await
        .unwrap()
        .violations
        .into_iter()
        .map(|(c, _)| c)
        .collect()
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn crp0_invariants_clean_after_healthy_flow(pool: PgPool) {
    let report = invariants::check(&pool).await.unwrap();
    assert!(report.violations.is_empty(), "{:?}", report.violations);
    assert!(
        report.postgres_version.starts_with("16"),
        "{}",
        report.postgres_version
    );
    assert!(
        report.migration_version >= 807,
        "{}",
        report.migration_version
    );
    let (payment, items, _) = captured_order(&pool, 2).await;
    checkout::reserve_refund(&pool, payment, 5000, "inv-1", (items[0], "DEPOSIT"))
        .await
        .unwrap();
    assert!(codes(&pool).await.is_empty(), "{:?}", codes(&pool).await);
    // After the worker runs (provider says Pending) it is still tracked, not orphaned.
    drain_outbox(&pool).await;
    assert!(codes(&pool).await.is_empty(), "{:?}", codes(&pool).await);
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn crp0_invariants_detect_each_corruption(pool: PgPool) {
    let (payment, items, _) = captured_order(&pool, 1).await;
    let (refund, _) =
        checkout::reserve_refund(&pool, payment, 5000, "inv-2", (items[0], "DEPOSIT"))
            .await
            .unwrap();

    // Unbalanced ledger transaction.
    let txn: Uuid = sqlx::query_scalar(
        "INSERT INTO ledger_transactions (business_ref) VALUES ('corrupt') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO ledger_entries (transaction_id,account_key,debit_paise,credit_paise) VALUES ($1,'GATEWAY_CLEARING',10,0)").bind(txn).execute(&pool).await.unwrap();
    assert!(
        codes(&pool)
            .await
            .contains(&"UNBALANCED_LEDGER_TRANSACTION")
    );
    sqlx::query("DELETE FROM ledger_entries WHERE transaction_id=$1")
        .bind(txn)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM ledger_transactions WHERE id=$1")
        .bind(txn)
        .execute(&pool)
        .await
        .unwrap();

    // Orphan refund command: its work item is gone.
    sqlx::query("DELETE FROM outbox_events WHERE event_type='refund.requested'")
        .execute(&pool)
        .await
        .unwrap();
    assert!(codes(&pool).await.contains(&"ORPHAN_REFUND_COMMAND"));

    // Payment balance disagrees with refunds.
    sqlx::query("UPDATE money_balances SET reserved_paise=reserved_paise+1 WHERE scope_type='PAYMENT' AND scope_id=$1").bind(payment).execute(&pool).await.unwrap();
    assert!(
        codes(&pool)
            .await
            .contains(&"PAYMENT_BALANCE_DISAGREES_WITH_REFUNDS")
    );
    sqlx::query("UPDATE money_balances SET reserved_paise=reserved_paise-1 WHERE scope_type='PAYMENT' AND scope_id=$1").bind(payment).execute(&pool).await.unwrap();

    // Unknown money must be on the reconciliation queue (it is, by view).
    sqlx::query("UPDATE refund_requests SET state='UNKNOWN' WHERE id=$1")
        .bind(refund)
        .execute(&pool)
        .await
        .unwrap();
    assert!(
        !codes(&pool)
            .await
            .contains(&"UNKNOWN_MONEY_OUTSIDE_RECONCILIATION")
    );

    // Abandoned inbox event: stored, unprocessed, nothing queued.
    sqlx::query("INSERT INTO provider_events (provider,event_id,event_type,payload_hash,payload,status) VALUES ('gateway','lost','payment.captured','\\x00','{}','RECEIVED')").execute(&pool).await.unwrap();
    assert!(codes(&pool).await.contains(&"ABANDONED_PAYMENT_EVENT"));

    // Slot counter drift.
    let slot = slot(&pool, "DELIVERY", 3).await;
    sqlx::query("UPDATE slot_instances SET reserved_count=2 WHERE id=$1")
        .bind(slot)
        .execute(&pool)
        .await
        .unwrap();
    assert!(codes(&pool).await.contains(&"SLOT_COUNTER_DRIFT"));

    // Captured payment without a disposition.
    sqlx::query("UPDATE payments SET disposition=NULL WHERE id=$1")
        .bind(payment)
        .execute(&pool)
        .await
        .unwrap();
    assert!(
        codes(&pool)
            .await
            .contains(&"CAPTURED_PAYMENT_WITHOUT_DISPOSITION")
    );

    // Terminal session still holding inventory.
    sqlx::query("UPDATE checkout_sessions SET state='EXPIRED'")
        .execute(&pool)
        .await
        .unwrap();
    assert!(
        codes(&pool)
            .await
            .contains(&"TERMINAL_SESSION_WITH_LIVE_HOLDS")
    );
}

/// Plan name: two items with different windows are priced and held separately.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn crp0_two_items_different_ranges(pool: PgPool) {
    let (a, b) = (unit(&pool).await, unit(&pool).await);
    let who = user(&pool).await;
    let quote = checkout::create_quote(
        &pool,
        who,
        &[
            item(a, &dt("2026-11-10"), &dt("2026-11-12"), None, None),
            item(b, &dt("2026-11-20"), &dt("2026-11-23"), None, None),
        ],
    )
    .await
    .unwrap();
    let periods: Vec<i64> = sqlx::query_scalar("SELECT (e->>'periods')::bigint FROM quotes, jsonb_array_elements(items) e WHERE id=$1 ORDER BY e->>'rental_start'").bind(quote).fetch_all(&pool).await.unwrap();
    assert_eq!(periods, vec![2, 3]);
    let rent: i64 = sqlx::query_scalar("SELECT total_rent_paise FROM quotes WHERE id=$1")
        .bind(quote)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(rent, 5 * 10000);
}
