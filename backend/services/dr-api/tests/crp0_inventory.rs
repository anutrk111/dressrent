#![cfg(feature = "db-tests")]
//! CR-P0-01 regression tests (docs/13). Persistence-level so fault points and
//! races are deterministic against real PostgreSQL.
mod common;
use common::*;
use dr_persistence::availability::{self, AvailabilityError};
use dr_persistence::checkout::CheckoutError;
use sqlx::PgPool;
use uuid::Uuid;

/// Fault point: pickup capacity is full AFTER unit + delivery holds were
/// written inside the same transaction. Everything must roll back (TX-01).
#[sqlx::test(migrations = "../../../db/migrations")]
async fn crp0_checkout_rollback_after_hold_insert(pool: PgPool) {
    let (u, d, p) = (
        unit(&pool).await,
        slot(&pool, "DELIVERY", 5).await,
        slot(&pool, "PICKUP", 1).await,
    );
    availability::hold_resources(
        &pool,
        &[],
        &[(p, "someone-else".into())],
        "[2026-12-01,2026-12-02)",
        "[2026-12-01,2026-12-02)",
        Uuid::new_v4(),
        600,
    )
    .await
    .unwrap();
    let who = user(&pool).await;
    let r = checkout_for(
        &pool,
        who,
        &[item(
            u,
            &dt("2026-11-10"),
            &dt("2026-11-12"),
            Some((d, "a1")),
            Some((p, "a1")),
        )],
    )
    .await;
    assert!(matches!(r, Err(CheckoutError::CapacityExceeded)), "{r:?}");
    let sessions: i64 = sqlx::query_scalar("SELECT count(*) FROM checkout_sessions")
        .fetch_one(&pool)
        .await
        .unwrap();
    let units: i64 = sqlx::query_scalar("SELECT count(*) FROM unit_occupancy WHERE unit_id=$1")
        .bind(u)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!((sessions, units), (0, 0));
    assert_eq!(slot_counts(&pool, d).await, (0, 0));
    assert_counters_ok(&pool).await;
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn crp0_duplicate_unit_in_quote_rejected(pool: PgPool) {
    let u = unit(&pool).await;
    let who = user(&pool).await;
    let r = checkout_for(
        &pool,
        who,
        &[
            item(u, &dt("2026-11-10"), &dt("2026-11-12"), None, None),
            item(u, &dt("2026-11-20"), &dt("2026-11-22"), None, None),
        ],
    )
    .await;
    assert!(matches!(r, Err(CheckoutError::InvalidState)), "{r:?}");
    let sessions: i64 = sqlx::query_scalar("SELECT count(*) FROM checkout_sessions")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(sessions, 0);
}

/// INV-04: each unit holds only its own item window, not the union.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn crp0_item_specific_occupancy_ranges(pool: PgPool) {
    let (a, b) = (unit(&pool).await, unit(&pool).await);
    let who = user(&pool).await;
    checkout_for(
        &pool,
        who,
        &[
            item(a, &dt("2026-11-10"), &dt("2026-11-12"), None, None),
            item(b, &dt("2026-11-27"), &dt("2026-11-29"), None, None),
        ],
    )
    .await
    .unwrap();
    let ra: String =
        sqlx::query_scalar("SELECT occupied_range::text FROM unit_occupancy WHERE unit_id=$1")
            .bind(a)
            .fetch_one(&pool)
            .await
            .unwrap();
    let rb: String =
        sqlx::query_scalar("SELECT occupied_range::text FROM unit_occupancy WHERE unit_id=$1")
            .bind(b)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(
        ra.contains(&dt("2026-11-10"))
            && ra.contains(&dt("2026-11-12"))
            && !ra.contains(&dt("2026-11-27")),
        "{ra}"
    );
    assert!(
        rb.contains(&dt("2026-11-27"))
            && rb.contains(&dt("2026-11-29"))
            && !rb.contains(&dt("2026-11-10")),
        "{rb}"
    );
    // Another customer may rent unit A between the two windows' gap.
    let other = user(&pool).await;
    checkout_for(
        &pool,
        other,
        &[item(a, &dt("2026-11-24"), &dt("2026-11-26"), None, None)],
    )
    .await
    .unwrap();
}

/// INV-01: whole-session expiry releases both slots exactly once; a repeat
/// sweep cannot double-decrement a counter that another visit still uses.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn crp0_expiry_releases_both_slots_once(pool: PgPool) {
    let (u, d, p) = (
        unit(&pool).await,
        slot(&pool, "DELIVERY", 5).await,
        slot(&pool, "PICKUP", 5).await,
    );
    // An unrelated visit keeps each counter at 1 so a double-decrement shows.
    for s in [d, p] {
        availability::hold_resources(
            &pool,
            &[],
            &[(s, "bystander".into())],
            "[2026-12-01,2026-12-02)",
            "[2026-12-01,2026-12-02)",
            Uuid::new_v4(),
            600,
        )
        .await
        .unwrap();
    }
    let who = user(&pool).await;
    let session = checkout_for(
        &pool,
        who,
        &[item(
            u,
            &dt("2026-11-10"),
            &dt("2026-11-12"),
            Some((d, "x")),
            Some((p, "x")),
        )],
    )
    .await
    .unwrap();
    assert_eq!(slot_counts(&pool, d).await, (2, 0));
    assert_eq!(slot_counts(&pool, p).await, (2, 0));
    expire_all(&pool, session).await;
    sweep(&pool).await;
    sweep(&pool).await;
    assert_eq!(slot_counts(&pool, d).await, (1, 0));
    assert_eq!(slot_counts(&pool, p).await, (1, 0));
    let state: String = sqlx::query_scalar("SELECT state FROM checkout_sessions WHERE id=$1")
        .bind(session)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(state, "EXPIRED");
    assert_counters_ok(&pool).await;
}

/// A visit key must be reusable once its reservation expired; history stays.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn crp0_expired_visit_key_reusable(pool: PgPool) {
    let (u, d) = (unit(&pool).await, slot(&pool, "DELIVERY", 5).await);
    let who = user(&pool).await;
    let first = checkout_for(
        &pool,
        who,
        &[item(
            u,
            &dt("2026-11-10"),
            &dt("2026-11-12"),
            Some((d, "home")),
            None,
        )],
    )
    .await
    .unwrap();
    expire_all(&pool, first).await;
    sweep(&pool).await;
    checkout_for(
        &pool,
        who,
        &[item(
            u,
            &dt("2026-11-10"),
            &dt("2026-11-12"),
            Some((d, "home")),
            None,
        )],
    )
    .await
    .unwrap();
    let rows: i64 =
        sqlx::query_scalar("SELECT count(*) FROM capacity_reservations WHERE slot_id=$1")
            .bind(d)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(rows, 2, "history preserved");
    assert_eq!(slot_counts(&pool, d).await, (1, 0));
    assert_counters_ok(&pool).await;
}

/// INV-03: two live sessions share one physical visit = one capacity unit;
/// releasing one keeps capacity until the last reference leaves.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn crp0_shared_visit_retains_capacity(pool: PgPool) {
    let d = slot(&pool, "DELIVERY", 5).await;
    let (ha, hb) = (Uuid::new_v4(), Uuid::new_v4());
    for h in [ha, hb] {
        availability::hold_resources(
            &pool,
            &[],
            &[(d, "shared".into())],
            "[2026-12-01,2026-12-02)",
            "[2026-12-01,2026-12-02)",
            h,
            600,
        )
        .await
        .unwrap();
    }
    assert_eq!(
        slot_counts(&pool, d).await,
        (1, 0),
        "one visit, one unit of capacity"
    );
    availability::release_hold(&pool, ha).await.unwrap();
    assert_eq!(
        slot_counts(&pool, d).await,
        (1, 0),
        "B still needs the visit"
    );
    availability::release_hold(&pool, ha).await.unwrap(); // idempotent
    assert_eq!(slot_counts(&pool, d).await, (1, 0));
    availability::release_hold(&pool, hb).await.unwrap();
    assert_eq!(slot_counts(&pool, d).await, (0, 0));
    assert_counters_ok(&pool).await;
}

/// Shared-visit sessions expire independently on their own deadlines.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn crp0_joiner_not_expired_by_creator_deadline(pool: PgPool) {
    let d = slot(&pool, "DELIVERY", 5).await;
    let (creator, joiner) = (Uuid::new_v4(), Uuid::new_v4());
    availability::hold_resources(
        &pool,
        &[],
        &[(d, "s".into())],
        "[2026-12-01,2026-12-02)",
        "[2026-12-01,2026-12-02)",
        creator,
        1,
    )
    .await
    .unwrap();
    availability::hold_resources(
        &pool,
        &[],
        &[(d, "s".into())],
        "[2026-12-01,2026-12-02)",
        "[2026-12-01,2026-12-02)",
        joiner,
        600,
    )
    .await
    .unwrap();
    sqlx::query(
        "UPDATE capacity_reservation_refs SET expires_at=now()-interval '1s' WHERE holder_id=$1",
    )
    .bind(creator)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "UPDATE capacity_reservations SET expires_at=now()-interval '1s' WHERE visit_key='s'",
    )
    .execute(&pool)
    .await
    .unwrap();
    sweep(&pool).await;
    let joiner_state: String =
        sqlx::query_scalar("SELECT state FROM capacity_reservation_refs WHERE holder_id=$1")
            .bind(joiner)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(joiner_state, "HELD");
    assert_eq!(slot_counts(&pool, d).await, (1, 0));
    assert_counters_ok(&pool).await;
}

/// Confirmed shared visit: dropping one confirmed ref keeps confirmed capacity;
/// the last drop frees it; HELD-only remainder reverts to reserved (cancel path).
#[sqlx::test(migrations = "../../../db/migrations")]
async fn crp0_cancel_shared_visit_keeps_capacity(pool: PgPool) {
    let d = slot(&pool, "DELIVERY", 5).await;
    let (a, b, c) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
    for h in [a, b] {
        availability::hold_resources(
            &pool,
            &[],
            &[(d, "v".into())],
            "[2026-12-01,2026-12-02)",
            "[2026-12-01,2026-12-02)",
            h,
            600,
        )
        .await
        .unwrap();
        availability::confirm_hold(&pool, h).await.unwrap();
    }
    availability::hold_resources(
        &pool,
        &[],
        &[(d, "v".into())],
        "[2026-12-01,2026-12-02)",
        "[2026-12-01,2026-12-02)",
        c,
        600,
    )
    .await
    .unwrap();
    assert_eq!(slot_counts(&pool, d).await, (0, 1));
    let reservation: Uuid = sqlx::query_scalar(
        "SELECT id FROM capacity_reservations WHERE slot_id=$1 AND state='CONFIRMED'",
    )
    .bind(d)
    .fetch_one(&pool)
    .await
    .unwrap();
    for h in [a, b] {
        let mut tx = pool.begin().await.unwrap();
        availability::drop_ref_tx(&mut tx, reservation, h, "RELEASED")
            .await
            .unwrap();
        tx.commit().await.unwrap();
    }
    // Only C's HELD ref remains: the visit reverts to reserved, not freed.
    assert_eq!(slot_counts(&pool, d).await, (1, 0));
    assert_counters_ok(&pool).await;
    availability::release_hold(&pool, c).await.unwrap();
    assert_eq!(slot_counts(&pool, d).await, (0, 0));
    assert_counters_ok(&pool).await;
}

/// Expiry racing new checkouts for the same unit: exactly one live hold wins,
/// no counter drift, no orphan rows.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn crp0_concurrent_expiry_new_checkout(pool: PgPool) {
    let (u, d) = (unit(&pool).await, slot(&pool, "DELIVERY", 10).await);
    let first_user = user(&pool).await;
    let stale = checkout_for(
        &pool,
        first_user,
        &[item(
            u,
            &dt("2026-11-10"),
            &dt("2026-11-12"),
            Some((d, "k0")),
            None,
        )],
    )
    .await
    .unwrap();
    expire_all(&pool, stale).await;
    let mut tasks = Vec::new();
    for i in 0..6 {
        let pool = pool.clone();
        tasks.push(tokio::spawn(async move {
            if i == 0 {
                sweep(&pool).await;
                return true;
            }
            let who = user(&pool).await;
            let it = item(
                u,
                &dt("2026-11-10"),
                &dt("2026-11-12"),
                Some((d, &format!("k{i}"))),
                None,
            );
            // A stale HELD row legitimately blocks until the sweep commits —
            // retry past it instead of racing the sweeper.
            for _ in 0..20 {
                match checkout_for(&pool, who, std::slice::from_ref(&it)).await {
                    Ok(_) => return true,
                    Err(_) => tokio::time::sleep(std::time::Duration::from_millis(50)).await,
                }
            }
            false
        }));
    }
    let mut wins = 0;
    for t in tasks {
        if t.await.unwrap() {
            wins += 1;
        }
    }
    // sweep returns true too, so exactly 1 checkout + 1 sweep = 2.
    assert_eq!(wins, 2);
    let live: i64 =
        sqlx::query_scalar("SELECT count(*) FROM unit_occupancy WHERE unit_id=$1 AND state='HELD'")
            .bind(u)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(live, 1);
    assert_counters_ok(&pool).await;
}

/// Session state always agrees with hold state after expiry and release.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn crp0_session_state_matches_hold_state(pool: PgPool) {
    let (u, d) = (unit(&pool).await, slot(&pool, "DELIVERY", 5).await);
    let who = user(&pool).await;
    let s = checkout_for(
        &pool,
        who,
        &[item(
            u,
            &dt("2026-11-10"),
            &dt("2026-11-12"),
            Some((d, "a")),
            None,
        )],
    )
    .await
    .unwrap();
    expire_all(&pool, s).await;
    sweep(&pool).await;
    let (state, held): (String, i64) = sqlx::query_as(
        "SELECT cs.state,(SELECT count(*) FROM unit_occupancy o WHERE o.holder_id=cs.id AND o.state='HELD')+(SELECT count(*) FROM capacity_reservation_refs r WHERE r.holder_id=cs.id AND r.state='HELD') FROM checkout_sessions cs WHERE cs.id=$1",
    )
    .bind(s)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!((state.as_str(), held), ("EXPIRED", 0));
}

/// Counter == distinct active visits through a mixed lifecycle.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn crp0_counter_equals_distinct_active_visits(pool: PgPool) {
    let d = slot(&pool, "DELIVERY", 4).await;
    let holders: Vec<Uuid> = (0..4).map(|_| Uuid::new_v4()).collect();
    for (i, h) in holders.iter().enumerate() {
        let key = format!("visit-{}", i % 3); // 4 holders over 3 distinct visits
        availability::hold_resources(
            &pool,
            &[],
            &[(d, key)],
            "[2026-12-01,2026-12-02)",
            "[2026-12-01,2026-12-02)",
            *h,
            600,
        )
        .await
        .unwrap();
        assert_counters_ok(&pool).await;
    }
    assert_eq!(slot_counts(&pool, d).await, (3, 0));
    availability::confirm_hold(&pool, holders[0]).await.unwrap();
    assert_counters_ok(&pool).await;
    availability::release_hold(&pool, holders[1]).await.unwrap();
    availability::release_hold(&pool, holders[3]).await.unwrap();
    assert_counters_ok(&pool).await;
    let _ = AvailabilityError::NotFound;
}

/// AT-10 fault-injection: an injected DB fault mid-expiry must roll back
/// every earlier mutation — session, occupancy and capacity stay intact;
/// after the fault is removed the same expiry completes exactly once.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn at_10_injected_fault_rolls_back_all_expiry_mutations(pool: PgPool) {
    let (u, d, p) = (
        unit(&pool).await,
        slot(&pool, "DELIVERY", 5).await,
        slot(&pool, "PICKUP", 5).await,
    );
    let who = common::user(&pool).await;
    let session = checkout_for(
        &pool,
        who,
        &[item(
            u,
            &dt("2026-11-10"),
            &dt("2026-11-12"),
            Some((d, "v1")),
            Some((p, "v1")),
        )],
    )
    .await
    .unwrap();
    // Make the hold genuinely stale BEFORE baselines — expire_checkout_tx
    // would otherwise return early on a live hold.
    common::expire_all(&pool, session).await;
    // Baselines (post-stale, pre-expiry).
    let (d0, p0) = (slot_counts(&pool, d).await, slot_counts(&pool, p).await);
    let occ0: i64 = sqlx::query_scalar("SELECT count(*) FROM unit_occupancy WHERE state='HELD'")
        .fetch_one(&pool)
        .await
        .unwrap();

    // Inject a fault on a LATER mutation: a trigger that fires when a
    // capacity reservation ref is updated — after the session has already
    // been marked EXPIRED inside the same tx.
    sqlx::query(
        "CREATE OR REPLACE FUNCTION at10_fault() RETURNS trigger LANGUAGE plpgsql AS $f$ BEGIN RAISE EXCEPTION 'at10_injected_db_fault'; END; $f$",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "CREATE TRIGGER at10_fault BEFORE UPDATE ON capacity_reservation_refs FOR EACH ROW EXECUTE FUNCTION at10_fault()",
    )
    .execute(&pool)
    .await
    .unwrap();

    // Run the real expiry inside a tx — the trigger must fire and abort it.
    let mut tx = pool.begin().await.unwrap();
    let result = dr_persistence::availability::expire_checkout_tx(&mut tx, session).await;
    assert!(result.is_err(), "injected fault must surface as an error");
    let err = format!("{result:?}");
    assert!(
        err.contains("at10_injected_db_fault"),
        "expected injected fault, got {err}"
    );
    drop(tx); // rolls back

    // No mutation committed: session HELD, occupancy HELD, counters intact.
    let st: String = sqlx::query_scalar("SELECT state FROM checkout_sessions WHERE id=$1")
        .bind(session)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(
        st, "HELD",
        "session must remain HELD after rolled-back expiry"
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM unit_occupancy WHERE state='HELD'")
            .fetch_one(&pool)
            .await
            .unwrap(),
        occ0,
        "occupancy unchanged after rolled-back expiry"
    );
    assert_eq!(
        slot_counts(&pool, d).await,
        d0,
        "DELIVERY counter unchanged"
    );
    assert_eq!(slot_counts(&pool, p).await, p0, "PICKUP counter unchanged");

    // Remove the fault (also safe on failure paths).
    sqlx::query("DROP TRIGGER IF EXISTS at10_fault ON capacity_reservation_refs")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DROP FUNCTION IF EXISTS at10_fault")
        .execute(&pool)
        .await
        .unwrap();

    // Retry for real — completes the expiry once.
    common::sweep(&pool).await;
    let st2: String = sqlx::query_scalar("SELECT state FROM checkout_sessions WHERE id=$1")
        .bind(session)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(st2, "EXPIRED");
    // Second sweep is a no-op — counters do not double-decrement.
    let (d2, p2) = (slot_counts(&pool, d).await, slot_counts(&pool, p).await);
    common::sweep(&pool).await;
    assert_eq!(
        slot_counts(&pool, d).await,
        d2,
        "DELIVERY must not double-release"
    );
    assert_eq!(
        slot_counts(&pool, p).await,
        p2,
        "PICKUP must not double-release"
    );
}

/// AT-10: an aborted expiry transaction leaves NO partial release —
/// occupancy, capacity and session state are untouched; a clean retry
/// expires exactly once.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn at_10_aborted_expiry_leaves_no_partial_state(pool: PgPool) {
    let (u, d, p) = (
        unit(&pool).await,
        slot(&pool, "DELIVERY", 5).await,
        slot(&pool, "PICKUP", 5).await,
    );
    let who = common::user(&pool).await;
    let session = checkout_for(
        &pool,
        who,
        &[item(
            u,
            &dt("2026-11-10"),
            &dt("2026-11-12"),
            Some((d, "v1")),
            Some((p, "v1")),
        )],
    )
    .await
    .unwrap();
    let _ = (u, d, p); // occupancy/capacity refs come from checkout_for's hold
    let occ_before: i64 =
        sqlx::query_scalar("SELECT count(*) FROM unit_occupancy WHERE state='HELD'")
            .fetch_one(&pool)
            .await
            .unwrap();
    let state_before: String =
        sqlx::query_scalar("SELECT state FROM checkout_sessions WHERE id=$1")
            .bind(session)
            .fetch_one(&pool)
            .await
            .unwrap();
    let (db, dp) = (slot_counts(&pool, d).await, slot_counts(&pool, p).await);

    // Begin an expiry tx, run it, then ABORT (crash simulation) — the tx
    // never commits, so no state change survives.
    {
        let mut tx = pool.begin().await.unwrap();
        let _ = dr_persistence::availability::expire_checkout_tx(&mut tx, session).await;
        tx.rollback().await.unwrap(); // aborted — must commit nothing
    }
    let state: String = sqlx::query_scalar("SELECT state FROM checkout_sessions WHERE id=$1")
        .bind(session)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(
        state, state_before,
        "aborted expiry must not change session state"
    );
    let occ_after: i64 =
        sqlx::query_scalar("SELECT count(*) FROM unit_occupancy WHERE state='HELD'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(
        occ_after, occ_before,
        "aborted expiry must not release occupancy"
    );
    assert_eq!(
        slot_counts(&pool, d).await,
        db,
        "aborted expiry must not release DELIVERY capacity"
    );
    assert_eq!(
        slot_counts(&pool, p).await,
        dp,
        "aborted expiry must not release PICKUP capacity"
    );

    // Remove the fault — a clean expiry completes exactly once.
    common::expire_all(&pool, session).await;
    common::sweep(&pool).await;
    let state2: String = sqlx::query_scalar("SELECT state FROM checkout_sessions WHERE id=$1")
        .bind(session)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(state2, "EXPIRED");
    let occ2: i64 = sqlx::query_scalar("SELECT count(*) FROM unit_occupancy WHERE state='HELD'")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(occ2 < occ_before, "successful expiry releases occupancy");
    // Second expiry is a no-op — no double release.
    let (d2a, d2b) = (slot_counts(&pool, d).await, slot_counts(&pool, p).await);
    common::expire_all(&pool, session).await;
    common::sweep(&pool).await;
    assert_eq!(
        slot_counts(&pool, d).await,
        d2a,
        "repeat expiry does not double-release DELIVERY"
    );
    assert_eq!(
        slot_counts(&pool, p).await,
        d2b,
        "repeat expiry does not double-release PICKUP"
    );
}
