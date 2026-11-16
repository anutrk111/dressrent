#![cfg(feature = "db-tests")]
//! P0-01: slot+visit-key mandatory pairing, kind validation, shared visits.
mod common;
use common::*;
use dr_persistence::checkout::{self, CheckoutError, QuoteItem};
use uuid::Uuid;

fn bare(unit: Uuid) -> QuoteItem {
    let mut it = item(unit, &dt("2026-11-08"), &dt("2026-11-10"), None, None);
    it.delivery_pincode = None;
    it
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn slot_without_visit_key_rejected(pool: sqlx::PgPool) {
    let who = user(&pool).await;
    let u = unit(&pool).await;
    let d = slot(&pool, "DELIVERY", 2).await;
    let mut it = bare(u);
    it.delivery_slot_id = Some(d);
    it.delivery_pincode = Some(TEST_PINCODE.into());
    let err = checkout::create_quote(&pool, who, &[it]).await.unwrap_err();
    assert!(
        matches!(err, CheckoutError::Policy("VISIT_KEY_REQUIRED")),
        "{err:?}"
    );
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn nonexistent_slot_rejected(pool: sqlx::PgPool) {
    seed_pincode(&pool).await;
    let who = user(&pool).await;
    let u = unit(&pool).await;
    let mut it = bare(u);
    it.delivery_slot_id = Some(Uuid::new_v4());
    it.delivery_visit_key = Some("home".into());
    it.delivery_pincode = Some(TEST_PINCODE.into());
    let err = checkout::create_quote(&pool, who, &[it]).await.unwrap_err();
    assert!(
        matches!(err, CheckoutError::Policy("SLOT_INVALID")),
        "{err:?}"
    );
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn delivery_slot_cannot_be_pickup(pool: sqlx::PgPool) {
    let who = user(&pool).await;
    let u = unit(&pool).await;
    let wrong = slot(&pool, "PICKUP", 2).await;
    let mut it = bare(u);
    it.delivery_slot_id = Some(wrong); // PICKUP slot as DELIVERY
    it.delivery_visit_key = Some("home".into());
    it.delivery_pincode = Some(TEST_PINCODE.into());
    let err = checkout::create_quote(&pool, who, &[it]).await.unwrap_err();
    assert!(
        matches!(err, CheckoutError::Policy("SLOT_KIND_MISMATCH")),
        "{err:?}"
    );
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn shared_visit_consumes_one_capacity(pool: sqlx::PgPool) {
    let who = user(&pool).await;
    let (u1, u2) = (unit(&pool).await, unit(&pool).await);
    let d = slot(&pool, "DELIVERY", 4).await;
    let i1 = item(
        u1,
        &dt("2026-11-08"),
        &dt("2026-11-10"),
        Some((d, "home")),
        None,
    );
    let i2 = item(
        u2,
        &dt("2026-11-08"),
        &dt("2026-11-10"),
        Some((d, "home")),
        None,
    );
    let s = checkout_for(&pool, who, &[i1, i2]).await.unwrap();
    let (reserved, _) = slot_counts(&pool, d).await;
    assert_eq!(reserved, 1, "two items sharing one visit → one capacity");
    assert_counters_ok(&pool).await;
    let _ = s;
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn distinct_visits_consume_distinct_capacity(pool: sqlx::PgPool) {
    let who = user(&pool).await;
    let (u1, u2) = (unit(&pool).await, unit(&pool).await);
    let d = slot(&pool, "DELIVERY", 4).await;
    let i1 = item(
        u1,
        &dt("2026-11-08"),
        &dt("2026-11-10"),
        Some((d, "home")),
        None,
    );
    let i2 = item(
        u2,
        &dt("2026-11-08"),
        &dt("2026-11-10"),
        Some((d, "office")),
        None,
    );
    checkout_for(&pool, who, &[i1, i2]).await.unwrap();
    let (reserved, _) = slot_counts(&pool, d).await;
    assert_eq!(reserved, 2, "distinct visit labels → distinct capacity");
    assert_counters_ok(&pool).await;
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn at_07_owner_held_stock_bookable(pool: sqlx::PgPool) {
    let who = user(&pool).await;
    let u = unit(&pool).await;
    // Owner-held stock: custody sits at OWNER until the collection leg runs.
    sqlx::query("UPDATE garment_units SET custody='OWNER' WHERE id=$1")
        .bind(u)
        .execute(&pool)
        .await
        .unwrap();
    let s = checkout_for(
        &pool,
        who,
        &[item(u, &dt("2026-11-08"), &dt("2026-11-10"), None, None)],
    )
    .await;
    assert!(s.is_ok(), "owner-held unit must be bookable: {s:?}");
    let (occ, custody): (i64, String) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM unit_occupancy WHERE unit_id=$1 AND state IN ('HELD','CONFIRMED')), (SELECT custody FROM garment_units WHERE id=$1)",
    )
    .bind(u)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(occ, 1, "occupancy reserved");
    assert_eq!(
        custody, "OWNER",
        "physical custody stays with owner until collection"
    );
}
