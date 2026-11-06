#![cfg(feature = "db-tests")]
//! CR-P0-01 regression tests (docs/13). Persistence-level so fault points and
//! races are deterministic against real PostgreSQL.
use dr_persistence::availability::{self, AvailabilityError};
use dr_persistence::checkout::{self, CheckoutError, QuoteItem};
use sqlx::PgPool;
use uuid::Uuid;

async fn user(pool: &PgPool) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO users (mobile) VALUES (concat('+9177', floor(random()*1e9)::bigint)) RETURNING id",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

/// A bookable unit on its own ACTIVE listing with terms + commitment.
async fn unit(pool: &PgPool) -> Uuid {
    let owner = user(pool).await;
    let profile: Uuid = sqlx::query_scalar(
        "INSERT INTO partner_profiles (type,owner_user_id) VALUES ('COMPANY',$1) RETURNING id",
    )
    .bind(owner)
    .fetch_one(pool)
    .await
    .unwrap();
    let category: Uuid = sqlx::query_scalar("SELECT id FROM categories LIMIT 1")
        .fetch_one(pool)
        .await
        .unwrap();
    let application: Uuid = sqlx::query_scalar(
        "INSERT INTO listing_applications (partner_profile_id,category_id,submitted_by,state) VALUES ($1,$2,$3,'APPROVED') RETURNING id",
    )
    .bind(profile)
    .bind(category)
    .bind(owner)
    .fetch_one(pool)
    .await
    .unwrap();
    let listing: Uuid = sqlx::query_scalar(
        "INSERT INTO listings (application_id,partner_profile_id,category_id) VALUES ($1,$2,$3) RETURNING id",
    )
    .bind(application)
    .bind(profile)
    .bind(category)
    .fetch_one(pool)
    .await
    .unwrap();
    let offer: Uuid = sqlx::query_scalar(
        "INSERT INTO offers (application_id,rent_paise,deposit_paise,owner_share_bps,agreement_id,expires_at,state) VALUES ($1,1,1,6000,(SELECT id FROM agreement_versions LIMIT 1),now()+interval '1 year','ACCEPTED') RETURNING id",
    )
    .bind(application)
    .fetch_one(pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO listing_terms (listing_id,rent_paise,deposit_paise,owner_share_bps,agreement_id) VALUES ($1,10000,20000,6000,(SELECT id FROM agreement_versions LIMIT 1))")
        .bind(listing)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO listing_commitments (listing_id,term_no,start_at,end_at,accepted_offer_id) VALUES ($1,1,now()-interval '1 day',now()+interval '1 year',$2)")
        .bind(listing)
        .bind(offer)
        .execute(pool)
        .await
        .unwrap();
    let variant: Uuid = sqlx::query_scalar(
        "INSERT INTO variants (listing_id,size_label) VALUES ($1,'M') RETURNING id",
    )
    .bind(listing)
    .fetch_one(pool)
    .await
    .unwrap();
    sqlx::query_scalar(
        "INSERT INTO garment_units (variant_id,serial,readiness) VALUES ($1,$2,'READY') RETURNING id",
    )
    .bind(variant)
    .bind(Uuid::new_v4().to_string())
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn slot(pool: &PgPool, kind: &str, capacity: i32) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO slot_instances (city_id,kind,slot_range,capacity) VALUES ((SELECT id FROM cities LIMIT 1),$1,tstzrange(now(),now()+interval '2 hours','[)'),$2) RETURNING id",
    )
    .bind(kind)
    .bind(capacity)
    .fetch_one(pool)
    .await
    .unwrap()
}

fn item(
    unit: Uuid,
    start: &str,
    end: &str,
    d: Option<(Uuid, &str)>,
    p: Option<(Uuid, &str)>,
) -> QuoteItem {
    QuoteItem {
        unit_id: unit,
        rental_start: format!("{start}T00:00:00Z"),
        rental_end: format!("{end}T00:00:00Z"),
        delivery_slot_id: d.map(|x| x.0),
        delivery_visit_key: d.map(|x| x.1.to_owned()),
        pickup_slot_id: p.map(|x| x.0),
        pickup_visit_key: p.map(|x| x.1.to_owned()),
    }
}

async fn checkout_for(
    pool: &PgPool,
    who: Uuid,
    items: &[QuoteItem],
) -> Result<Uuid, CheckoutError> {
    let quote = checkout::create_quote(pool, who, items).await?;
    let agreement: Uuid =
        sqlx::query_scalar("SELECT id FROM agreement_versions WHERE kind='CUSTOMER' LIMIT 1")
            .fetch_one(pool)
            .await
            .unwrap();
    checkout::create_checkout(pool, who, quote, agreement).await
}

async fn assert_counters_ok(pool: &PgPool) {
    let drift = availability::counter_invariant(pool).await.unwrap();
    assert!(drift.is_empty(), "counter drift: {drift:?}");
}

async fn slot_counts(pool: &PgPool, slot: Uuid) -> (i32, i32) {
    sqlx::query_as("SELECT reserved_count,confirmed_count FROM slot_instances WHERE id=$1")
        .bind(slot)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn expire_all(pool: &PgPool, session: Uuid) {
    sqlx::query("UPDATE checkout_sessions SET hold_expires_at=now()-interval '1s' WHERE id=$1")
        .bind(session)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("UPDATE unit_occupancy SET expires_at=now()-interval '1s' WHERE holder_id=$1")
        .bind(session)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE capacity_reservation_refs SET expires_at=now()-interval '1s' WHERE holder_id=$1",
    )
    .bind(session)
    .execute(pool)
    .await
    .unwrap();
}

async fn sweep(pool: &PgPool) {
    let mut tx = pool.begin().await.unwrap();
    availability::expire_stale(&mut tx).await.unwrap();
    tx.commit().await.unwrap();
}

/// Fault point: pickup capacity is full AFTER unit + delivery holds were
/// written inside the same transaction. Everything must roll back (TX-01).
#[sqlx::test(migrations = "../../db/migrations")]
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
            "2026-11-10",
            "2026-11-12",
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

#[sqlx::test(migrations = "../../db/migrations")]
async fn crp0_duplicate_unit_in_quote_rejected(pool: PgPool) {
    let u = unit(&pool).await;
    let who = user(&pool).await;
    let r = checkout_for(
        &pool,
        who,
        &[
            item(u, "2026-11-10", "2026-11-12", None, None),
            item(u, "2026-11-20", "2026-11-22", None, None),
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
#[sqlx::test(migrations = "../../db/migrations")]
async fn crp0_item_specific_occupancy_ranges(pool: PgPool) {
    let (a, b) = (unit(&pool).await, unit(&pool).await);
    let who = user(&pool).await;
    checkout_for(
        &pool,
        who,
        &[
            item(a, "2026-11-10", "2026-11-12", None, None),
            item(b, "2026-12-20", "2026-12-22", None, None),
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
        ra.contains("2026-11-10") && ra.contains("2026-11-12") && !ra.contains("2026-12"),
        "{ra}"
    );
    assert!(
        rb.contains("2026-12-20") && rb.contains("2026-12-22") && !rb.contains("2026-11"),
        "{rb}"
    );
    // Another customer may rent unit A between the two windows' gap.
    let other = user(&pool).await;
    checkout_for(
        &pool,
        other,
        &[item(a, "2026-12-01", "2026-12-03", None, None)],
    )
    .await
    .unwrap();
}

/// INV-01: whole-session expiry releases both slots exactly once; a repeat
/// sweep cannot double-decrement a counter that another visit still uses.
#[sqlx::test(migrations = "../../db/migrations")]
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
            "2026-11-10",
            "2026-11-12",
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
#[sqlx::test(migrations = "../../db/migrations")]
async fn crp0_expired_visit_key_reusable(pool: PgPool) {
    let (u, d) = (unit(&pool).await, slot(&pool, "DELIVERY", 5).await);
    let who = user(&pool).await;
    let first = checkout_for(
        &pool,
        who,
        &[item(u, "2026-11-10", "2026-11-12", Some((d, "home")), None)],
    )
    .await
    .unwrap();
    expire_all(&pool, first).await;
    sweep(&pool).await;
    checkout_for(
        &pool,
        who,
        &[item(u, "2026-11-10", "2026-11-12", Some((d, "home")), None)],
    )
    .await
    .unwrap();
    let rows: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM capacity_reservations WHERE slot_id=$1 AND visit_key='home'",
    )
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
#[sqlx::test(migrations = "../../db/migrations")]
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
#[sqlx::test(migrations = "../../db/migrations")]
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
#[sqlx::test(migrations = "../../db/migrations")]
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
#[sqlx::test(migrations = "../../db/migrations")]
async fn crp0_concurrent_expiry_new_checkout(pool: PgPool) {
    let (u, d) = (unit(&pool).await, slot(&pool, "DELIVERY", 10).await);
    let first_user = user(&pool).await;
    let stale = checkout_for(
        &pool,
        first_user,
        &[item(u, "2026-11-10", "2026-11-12", Some((d, "k0")), None)],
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
            checkout_for(
                &pool,
                who,
                &[item(
                    u,
                    "2026-11-10",
                    "2026-11-12",
                    Some((d, &format!("k{i}"))),
                    None,
                )],
            )
            .await
            .is_ok()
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
#[sqlx::test(migrations = "../../db/migrations")]
async fn crp0_session_state_matches_hold_state(pool: PgPool) {
    let (u, d) = (unit(&pool).await, slot(&pool, "DELIVERY", 5).await);
    let who = user(&pool).await;
    let s = checkout_for(
        &pool,
        who,
        &[item(u, "2026-11-10", "2026-11-12", Some((d, "a")), None)],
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
#[sqlx::test(migrations = "../../db/migrations")]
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
