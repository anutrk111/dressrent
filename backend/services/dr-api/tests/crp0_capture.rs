#![cfg(feature = "db-tests")]
//! CR-P0-02: atomic verified capture, late-capture recheck, idempotency and
//! fault injection against real PostgreSQL.
mod common;
use common::*;
use dr_persistence::availability;
use dr_persistence::checkout::{self, CheckoutError};
use sqlx::PgPool;
use uuid::Uuid;

async fn one_item_session(pool: &PgPool) -> (Uuid, Uuid, i64, Uuid, Uuid, Uuid) {
    let (u, d, p) = (
        unit(pool).await,
        slot(pool, "DELIVERY", 5).await,
        slot(pool, "PICKUP", 5).await,
    );
    let who = user(pool).await;
    let (session, payment, amount) = paid_session(
        pool,
        who,
        &[item(
            u,
            &dt("2026-11-10"),
            &dt("2026-11-12"),
            Some((d, "home")),
            Some((p, "home")),
        )],
    )
    .await;
    (session, payment, amount, u, d, p)
}

/// Fresh hold: everything commits together and the invariants hold.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn crp0_capture_confirms_atomically(pool: PgPool) {
    let (session, _, amount, u, d, p) = one_item_session(&pool).await;
    let out = checkout::process_capture(&pool, &evidence(session, amount))
        .await
        .unwrap();
    assert_eq!(out, "CONFIRMED");
    assert_eq!(slot_counts(&pool, d).await, (0, 1));
    assert_eq!(slot_counts(&pool, p).await, (0, 1));
    assert_eq!(
        count(
            &pool,
            &format!(
                "SELECT count(*) FROM unit_occupancy WHERE unit_id='{u}' AND state='CONFIRMED'"
            )
        )
        .await,
        1
    );
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM outbox_events WHERE event_type='order.confirmed'"
        )
        .await,
        1
    );
    assert_system_invariants(&pool).await;
}

/// Fault after the capacity update: whole capture rolls back, replay succeeds.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn crp0_capture_rollback_after_capacity_update(pool: PgPool) {
    let (session, _, amount, u, d, _) = one_item_session(&pool).await;
    inject_fault(
        &pool,
        "cap",
        "slot_instances",
        "UPDATE",
        "WHEN (NEW.confirmed_count > OLD.confirmed_count)",
    )
    .await;
    let ev = evidence(session, amount);
    assert!(checkout::process_capture(&pool, &ev).await.is_err());
    // Nothing leaked: unit still HELD, counters reserved, no order, payment untouched.
    assert_eq!(
        count(
            &pool,
            &format!("SELECT count(*) FROM unit_occupancy WHERE unit_id='{u}' AND state='HELD'")
        )
        .await,
        1
    );
    assert_eq!(slot_counts(&pool, d).await, (1, 0));
    assert_eq!(count(&pool, "SELECT count(*) FROM orders").await, 0);
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM payments WHERE state='CAPTURED'"
        )
        .await,
        0
    );
    assert_system_invariants(&pool).await;
    clear_fault(&pool, "cap", "slot_instances").await;
    assert_eq!(
        checkout::process_capture(&pool, &ev).await.unwrap(),
        "CONFIRMED"
    );
    assert_system_invariants(&pool).await;
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn crp0_capture_rollback_after_order_write(pool: PgPool) {
    let (session, _, amount, u, _, _) = one_item_session(&pool).await;
    inject_fault(&pool, "ord", "order_items", "INSERT", "").await;
    let ev = evidence(session, amount);
    assert!(checkout::process_capture(&pool, &ev).await.is_err());
    assert_eq!(
        count(
            &pool,
            &format!(
                "SELECT count(*) FROM unit_occupancy WHERE unit_id='{u}' AND state='CONFIRMED'"
            )
        )
        .await,
        0
    );
    assert_eq!(count(&pool, "SELECT count(*) FROM orders").await, 0);
    assert_system_invariants(&pool).await;
    clear_fault(&pool, "ord", "order_items").await;
    assert_eq!(
        checkout::process_capture(&pool, &ev).await.unwrap(),
        "CONFIRMED"
    );
    assert_system_invariants(&pool).await;
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn crp0_capture_rollback_after_ledger_write(pool: PgPool) {
    let (session, _, amount, u, d, _) = one_item_session(&pool).await;
    inject_fault(&pool, "led", "ledger_entries", "INSERT", "").await;
    let ev = evidence(session, amount);
    assert!(checkout::process_capture(&pool, &ev).await.is_err());
    assert_eq!(
        count(
            &pool,
            &format!(
                "SELECT count(*) FROM unit_occupancy WHERE unit_id='{u}' AND state='CONFIRMED'"
            )
        )
        .await,
        0
    );
    assert_eq!(count(&pool, "SELECT count(*) FROM orders").await, 0);
    assert_eq!(
        count(&pool, "SELECT count(*) FROM ledger_transactions").await,
        0
    );
    assert_eq!(slot_counts(&pool, d).await, (1, 0));
    assert_system_invariants(&pool).await;
    clear_fault(&pool, "led", "ledger_entries").await;
    assert_eq!(
        checkout::process_capture(&pool, &ev).await.unwrap(),
        "CONFIRMED"
    );
    assert_system_invariants(&pool).await;
}

/// Replaying the same capture (new event id) causes no second effect.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn crp0_capture_idempotent_replay(pool: PgPool) {
    let (session, _, amount, _, _, _) = one_item_session(&pool).await;
    assert_eq!(
        checkout::process_capture(&pool, &evidence(session, amount))
            .await
            .unwrap(),
        "CONFIRMED"
    );
    for _ in 0..3 {
        assert_eq!(
            checkout::process_capture(&pool, &evidence(session, amount))
                .await
                .unwrap(),
            "ALREADY_CONFIRMED"
        );
    }
    assert_eq!(count(&pool, "SELECT count(*) FROM orders").await, 1);
    assert_eq!(
        count(&pool, "SELECT count(*) FROM ledger_transactions").await,
        1
    );
    assert_eq!(
        count(&pool, "SELECT count(*) FROM payment_allocations").await,
        2
    );
    assert_system_invariants(&pool).await;
}

/// Wrong amount / currency / reused provider ref are rejected with no effect.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn crp0_capture_wrong_amount_rejected(pool: PgPool) {
    let (session, _, amount, _, _, _) = one_item_session(&pool).await;
    let mut bad = evidence(session, amount - 1);
    assert!(matches!(
        checkout::process_capture(&pool, &bad).await,
        Err(CheckoutError::PaymentMismatch)
    ));
    bad = evidence(session, amount);
    bad.currency = "USD".into();
    assert!(matches!(
        checkout::process_capture(&pool, &bad).await,
        Err(CheckoutError::PaymentMismatch)
    ));
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM payments WHERE state='CAPTURED'"
        )
        .await,
        0
    );
    assert_eq!(count(&pool, "SELECT count(*) FROM orders").await, 0);
    assert_system_invariants(&pool).await;
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn crp0_capture_reused_provider_ref_rejected(pool: PgPool) {
    let (s1, _, a1, _, _, _) = one_item_session(&pool).await;
    let first = evidence(s1, a1);
    checkout::process_capture(&pool, &first).await.unwrap();
    let (s2, _, a2, _, _, _) = one_item_session(&pool).await;
    let mut second = evidence(s2, a2);
    second.provider_payment_id = first.provider_payment_id.clone();
    assert!(matches!(
        checkout::process_capture(&pool, &second).await,
        Err(CheckoutError::PaymentMismatch)
    ));
    assert_eq!(count(&pool, "SELECT count(*) FROM orders").await, 1);
    assert_system_invariants(&pool).await;
}

/// Capture before the payment order exists: no effect; works once it exists.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn crp0_capture_out_of_order_no_double_effect(pool: PgPool) {
    let (u, d) = (unit(&pool).await, slot(&pool, "DELIVERY", 5).await);
    let who = user(&pool).await;
    let session = checkout_for(
        &pool,
        who,
        &[item(
            u,
            &dt("2026-11-10"),
            &dt("2026-11-12"),
            Some((d, "h")),
            None,
        )],
    )
    .await
    .unwrap();
    assert!(matches!(
        checkout::process_capture(&pool, &evidence(session, 40000)).await,
        Err(CheckoutError::NotFound)
    ));
    assert_eq!(count(&pool, "SELECT count(*) FROM orders").await, 0);
    let (_, amount) = checkout::create_payment_order(&pool, who, session)
        .await
        .unwrap();
    assert_eq!(
        checkout::process_capture(&pool, &evidence(session, amount))
            .await
            .unwrap(),
        "CONFIRMED"
    );
    assert_system_invariants(&pool).await;
}

/// Late capture, everything still free: reacquire units AND both slots (INV-02).
#[sqlx::test(migrations = "../../../db/migrations")]
async fn crp0_late_capture_reacquires_all_when_free(pool: PgPool) {
    let (session, _, amount, u, d, p) = one_item_session(&pool).await;
    make_stale(&pool, session).await;
    sweep(&pool).await;
    assert_eq!(slot_counts(&pool, d).await, (0, 0));
    assert_eq!(
        checkout::process_capture(&pool, &evidence(session, amount))
            .await
            .unwrap(),
        "CONFIRMED"
    );
    assert_eq!(slot_counts(&pool, d).await, (0, 1));
    assert_eq!(slot_counts(&pool, p).await, (0, 1));
    assert_eq!(
        count(
            &pool,
            &format!(
                "SELECT count(*) FROM unit_occupancy WHERE unit_id='{u}' AND state='CONFIRMED'"
            )
        )
        .await,
        1
    );
    assert_system_invariants(&pool).await;
}

/// Late capture: PICKUP capacity gone though units are free -> full refund.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn crp0_late_capture_rechecks_pickup_and_delivery(pool: PgPool) {
    for full_kind in ["PICKUP", "DELIVERY"] {
        let (u, d, p) = (
            unit(&pool).await,
            slot(&pool, "DELIVERY", 1).await,
            slot(&pool, "PICKUP", 1).await,
        );
        let who = user(&pool).await;
        let (session, _, amount) = paid_session(
            &pool,
            who,
            &[item(
                u,
                &dt("2026-11-10"),
                &dt("2026-11-12"),
                Some((d, "mine")),
                Some((p, "mine")),
            )],
        )
        .await;
        make_stale(&pool, session).await;
        sweep(&pool).await;
        // Someone else takes the only seat in one slot while payment was in flight.
        let taken = if full_kind == "PICKUP" { p } else { d };
        availability::hold_resources(
            &pool,
            &[],
            &[(taken, "thief".into())],
            "[2026-12-01,2026-12-02)",
            "[2026-12-01,2026-12-02)",
            Uuid::new_v4(),
            600,
        )
        .await
        .unwrap();
        let out = checkout::process_capture(&pool, &evidence(session, amount))
            .await
            .unwrap();
        assert_eq!(out, "FULL_REFUND", "{full_kind} full");
        // Units were NOT left confirmed, and the other slot did not leak a seat.
        assert_eq!(count(&pool, &format!("SELECT count(*) FROM unit_occupancy WHERE unit_id='{u}' AND state IN ('HELD','CONFIRMED')")).await, 0);
        let other = if full_kind == "PICKUP" { d } else { p };
        assert_eq!(
            slot_counts(&pool, other).await,
            (0, 0),
            "no leaked {full_kind} partner slot"
        );
        assert_eq!(count(&pool, &format!("SELECT count(*) FROM checkout_sessions WHERE id='{session}' AND state='REFUND_PENDING'")).await, 1);
        assert_system_invariants(&pool).await;
    }
    assert_eq!(
        count(&pool, "SELECT count(*) FROM refund_requests").await,
        2
    );
}

/// All-or-nothing across items: one conflicting item refunds the whole order.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn crp0_late_capture_slot_full_refunds_all(pool: PgPool) {
    let (a, b) = (unit(&pool).await, unit(&pool).await);
    let who = user(&pool).await;
    let (session, _, amount) = paid_session(
        &pool,
        who,
        &[
            item(a, &dt("2026-11-10"), &dt("2026-11-12"), None, None),
            item(b, &dt("2026-11-20"), &dt("2026-11-22"), None, None),
        ],
    )
    .await;
    make_stale(&pool, session).await;
    sweep(&pool).await;
    // Unit B gets booked by someone else for an overlapping window.
    checkout_for(
        &pool,
        user(&pool).await,
        &[item(b, &dt("2026-11-21"), &dt("2026-11-23"), None, None)],
    )
    .await
    .unwrap();
    assert_eq!(
        checkout::process_capture(&pool, &evidence(session, amount))
            .await
            .unwrap(),
        "FULL_REFUND"
    );
    assert_eq!(count(&pool, &format!("SELECT count(*) FROM unit_occupancy WHERE unit_id='{a}' AND state IN ('HELD','CONFIRMED')")).await, 0, "item A not left partially booked");
    assert_eq!(count(&pool, "SELECT count(*) FROM orders").await, 0);
    // Obligation is a CREDIT on refund payable equal to the captured amount, once.
    assert_eq!(count(&pool, "SELECT COALESCE(SUM(credit_paise-debit_paise),0)::bigint FROM ledger_entries WHERE account_key='CUSTOMER_REFUND_PAYABLE'").await, amount);
    assert_eq!(
        checkout::process_capture(&pool, &evidence(session, amount))
            .await
            .unwrap(),
        "ALREADY_FULL_REFUND"
    );
    assert_eq!(
        count(&pool, "SELECT count(*) FROM refund_requests").await,
        1
    );
    assert_system_invariants(&pool).await;
}

/// Two owners, two dates, one payment: item windows and allocations preserved.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn crp0_multi_owner_multi_date_one_payment(pool: PgPool) {
    let (a, b) = (unit(&pool).await, unit(&pool).await); // each unit has its own owner
    let who = user(&pool).await;
    let (session, _, amount) = paid_session(
        &pool,
        who,
        &[
            item(a, &dt("2026-11-10"), &dt("2026-11-12"), None, None),
            item(b, &dt("2026-11-27"), &dt("2026-11-30"), None, None),
        ],
    )
    .await;
    assert_eq!(
        checkout::process_capture(&pool, &evidence(session, amount))
            .await
            .unwrap(),
        "CONFIRMED"
    );
    assert_eq!(count(&pool, "SELECT count(*) FROM order_items").await, 2);
    assert_eq!(
        count(
            &pool,
            "SELECT COALESCE(SUM(allocated_paise),0)::bigint FROM payment_allocations"
        )
        .await,
        amount
    );
    let ra: String = sqlx::query_scalar(&format!(
        "SELECT rental_range::text FROM order_items WHERE unit_id='{a}'"
    ))
    .fetch_one(&pool)
    .await
    .unwrap();
    let rb: String = sqlx::query_scalar(&format!(
        "SELECT rental_range::text FROM order_items WHERE unit_id='{b}'"
    ))
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(
        ra.contains(&dt("2026-11-10")) && !ra.contains(&dt("2026-11-27")),
        "{ra}"
    );
    assert!(
        rb.contains(&dt("2026-11-27")) && rb.contains(&dt("2026-11-30")),
        "{rb}"
    );
    assert_system_invariants(&pool).await;
}

/// Capture racing capture and expiry: exactly one order, all invariants hold.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn crp0_concurrent_capture_and_expiry(pool: PgPool) {
    let (session, _, amount, _, _, _) = one_item_session(&pool).await;
    make_stale(&pool, session).await;
    let mut tasks = Vec::new();
    for i in 0..6 {
        let pool = pool.clone();
        tasks.push(tokio::spawn(async move {
            if i % 3 == 0 {
                sweep(&pool).await;
                "sweep".to_owned()
            } else {
                match checkout::process_capture(&pool, &evidence(session, amount)).await {
                    Ok(o) => o,
                    Err(e) => format!("ERR:{e}"),
                }
            }
        }));
    }
    let mut results = Vec::new();
    for t in tasks {
        results.push(t.await.unwrap());
    }
    assert!(
        results.iter().filter(|r| *r == "CONFIRMED").count() <= 1,
        "{results:?}"
    );
    assert_eq!(
        count(&pool, "SELECT count(*) FROM orders").await,
        1,
        "{results:?}"
    );
    assert_eq!(
        count(&pool, "SELECT count(*) FROM ledger_transactions").await,
        1
    );
    assert_system_invariants(&pool).await;
}
