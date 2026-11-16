#![cfg(feature = "db-tests")]
mod common;
use dr_persistence::availability::{self, AvailabilityError};
use sqlx::PgPool;
use uuid::Uuid;

/// Seed a listing + variant + unit and a slot; returns (unit, unit2, slot).
async fn seed(pool: &PgPool) -> (Uuid, Uuid, Uuid) {
    let user: Uuid = sqlx::query_scalar(
        "INSERT INTO users (mobile) VALUES (concat('+9100', floor(random()*1e9)::bigint)) RETURNING id",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    let profile: Uuid = sqlx::query_scalar(
        "INSERT INTO partner_profiles (type,owner_user_id) VALUES ('COMPANY',$1) RETURNING id",
    )
    .bind(user)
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
    .bind(user)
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
        "INSERT INTO offers (application_id,rent_paise,deposit_paise,owner_share_bps,agreement_id,expires_at,state) VALUES ($1,1,1,6000,(SELECT id FROM agreement_versions LIMIT 1),now()+interval '1 month','ACCEPTED') RETURNING id",
    )
    .bind(application)
    .fetch_one(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO listing_commitments (listing_id,term_no,start_at,end_at,accepted_offer_id) VALUES ($1,1,now()-interval '1 day',now()+interval '1 month',$2)",
    )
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
    async fn unit(pool: &PgPool, variant: Uuid, serial: &str) -> Uuid {
        sqlx::query_scalar::<_, Uuid>(
            "INSERT INTO garment_units (variant_id,serial,readiness) VALUES ($1,$2,'READY') RETURNING id",
        )
        .bind(variant)
        .bind(serial)
        .fetch_one(pool)
        .await
        .unwrap()
    }
    let u1 = unit(pool, variant, "U1").await;
    let u2 = unit(pool, variant, "U2").await;
    let city: Uuid = sqlx::query_scalar("SELECT id FROM cities LIMIT 1")
        .fetch_one(pool)
        .await
        .unwrap();
    let slot: Uuid = sqlx::query_scalar(
        "INSERT INTO slot_instances (city_id,kind,slot_range,capacity) VALUES ($1,'DELIVERY',tstzrange(now(),now()+interval '2 hours','[)'),1) RETURNING id",
    )
    .bind(city)
    .fetch_one(pool)
    .await
    .unwrap();
    (u1, u2, slot)
}

const RANGE: &str = "[2026-11-10 00:00:00+00,2026-11-12 00:00:00+00)";

/// AT-04: separate units can hold the same dates concurrently; one unit cannot.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn at_04_multiple_units(pool: PgPool) {
    let (u1, u2, _) = seed(&pool).await;
    availability::hold_resources(&pool, &[u1], &[], RANGE, RANGE, Uuid::new_v4(), 600)
        .await
        .unwrap();
    availability::hold_resources(&pool, &[u2], &[], RANGE, RANGE, Uuid::new_v4(), 600)
        .await
        .unwrap();
    assert!(matches!(
        availability::hold_resources(&pool, &[u1], &[], RANGE, RANGE, Uuid::new_v4(), 600).await,
        Err(AvailabilityError::UnitConflict)
    ));
}

/// AT-06: rental interval past the commitment end is not bookable.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn at_06_commitment_bound(pool: PgPool) {
    let (u1, _, _) = seed(&pool).await;
    assert!(
        availability::bookable(
            &pool,
            u1,
            &common::dt("2026-11-10"),
            &common::dt("2026-11-12")
        )
        .await
        .unwrap()
    );
    assert!(
        !availability::bookable(
            &pool,
            u1,
            &common::dt("2027-01-01"),
            &common::dt("2027-02-01")
        )
        .await
        .unwrap()
    );
}

/// AT-08: 20-way race for one unit — exactly one allocation wins.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn at_08_unit_race(pool: PgPool) {
    let (u1, _, _) = seed(&pool).await;
    let mut tasks = Vec::new();
    for _ in 0..20 {
        let pool = pool.clone();
        tasks.push(tokio::spawn(async move {
            availability::hold_resources(&pool, &[u1], &[], RANGE, RANGE, Uuid::new_v4(), 600).await
        }));
    }
    let mut ok = 0;
    for t in tasks {
        if t.await.unwrap().is_ok() {
            ok += 1;
        }
    }
    assert_eq!(ok, 1);
    let active: i64 =
        sqlx::query_scalar("SELECT count(*) FROM unit_occupancy WHERE unit_id=$1 AND state='HELD'")
            .bind(u1)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(active, 1);
}

/// AT-09: race for the last visit — reserved+confirmed never exceeds capacity.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn at_09_capacity_race(pool: PgPool) {
    let (_, _, slot) = seed(&pool).await;
    let mut tasks = Vec::new();
    for i in 0..10 {
        let pool = pool.clone();
        tasks.push(tokio::spawn(async move {
            availability::hold_resources(
                &pool,
                &[],
                &[(slot, format!("visit-{i}"))],
                RANGE,
                RANGE,
                Uuid::new_v4(),
                600,
            )
            .await
        }));
    }
    let mut ok = 0;
    for t in tasks {
        if t.await.unwrap().is_ok() {
            ok += 1;
        }
    }
    assert_eq!(ok, 1); // capacity=1
    let (reserved, confirmed, capacity): (i32, i32, i32) = sqlx::query_as(
        "SELECT reserved_count,confirmed_count,capacity FROM slot_instances WHERE id=$1",
    )
    .bind(slot)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(reserved + confirmed <= capacity);
    // Grouped visits share capacity: same visit_key holds twice → one count.
    let other_slot: Uuid = sqlx::query_scalar(
        "INSERT INTO slot_instances (city_id,kind,slot_range,capacity) VALUES ((SELECT id FROM cities LIMIT 1),'PICKUP',tstzrange(now(),now()+interval '2 hours','[)'),2) RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    availability::hold_resources(
        &pool,
        &[],
        &[(other_slot, "addr-1".into())],
        RANGE,
        RANGE,
        Uuid::new_v4(),
        600,
    )
    .await
    .unwrap();
    availability::hold_resources(
        &pool,
        &[],
        &[(other_slot, "addr-1".into())],
        RANGE,
        RANGE,
        Uuid::new_v4(),
        600,
    )
    .await
    .unwrap();
    let reserved: i32 = sqlx::query_scalar("SELECT reserved_count FROM slot_instances WHERE id=$1")
        .bind(other_slot)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(reserved, 1);
}

/// AT-10 partial: hold expiry is database-authoritative — an expired hold
/// frees the range for the next reservation.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn p3_hold_expiry(pool: PgPool) {
    let (u1, _, _) = seed(&pool).await;
    let holder = Uuid::new_v4();
    availability::hold_resources(&pool, &[u1], &[], RANGE, RANGE, holder, -10)
        .await
        .unwrap();
    // New reservation expires the stale hold inside its transaction and wins.
    availability::hold_resources(&pool, &[u1], &[], RANGE, RANGE, Uuid::new_v4(), 600)
        .await
        .unwrap();
    let expired: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM unit_occupancy WHERE holder_id=$1 AND state='EXPIRED'",
    )
    .bind(holder)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(expired, 1);
}

/// AT-45: disabled pincode stops new bookings; existing state untouched.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn at_45_pincode_toggle(pool: PgPool) {
    let city: Uuid = sqlx::query_scalar("SELECT id FROM cities LIMIT 1")
        .fetch_one(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO serviceable_pincodes (city_id,pincode) VALUES ($1,'492001')")
        .bind(city)
        .execute(&pool)
        .await
        .unwrap();
    assert!(availability::serviceable(&pool, "492001").await.unwrap());
    sqlx::query("UPDATE serviceable_pincodes SET active=false WHERE pincode='492001'")
        .execute(&pool)
        .await
        .unwrap();
    assert!(!availability::serviceable(&pool, "492001").await.unwrap());
    assert!(!availability::serviceable(&pool, "492002").await.unwrap());
}
