#![cfg(feature = "db-tests")]
//! CR-P0-05: duration rounding, booking window, serviceability, stale terms,
//! server-scoped visit keys. Rounding values are PROVISIONAL (BR-22 admin
//! policy unconfirmed) - these tests pin behaviour, not business approval.
mod common;
use common::*;
use dr_persistence::checkout::{self, CheckoutError, QuoteItem};
use sqlx::PgPool;
use uuid::Uuid;

fn timed(unit: Uuid, start_day: &str, start_h: u32, hours: i64) -> QuoteItem {
    let start =
        chrono::DateTime::parse_from_rfc3339(&format!("{}T{start_h:02}:00:00Z", dt(start_day)))
            .unwrap();
    let end = start + chrono::Duration::hours(hours);
    QuoteItem {
        unit_id: unit,
        rental_start: start.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        rental_end: end.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        delivery_slot_id: None,
        pickup_slot_id: None,
        delivery_visit_key: None,
        pickup_visit_key: None,
        delivery_pincode: None,
    }
}

async fn quoted_rent(pool: &PgPool, who: Uuid, it: QuoteItem) -> Result<i64, CheckoutError> {
    let quote = checkout::create_quote(pool, who, &[it]).await?;
    Ok(
        sqlx::query_scalar("SELECT total_rent_paise FROM quotes WHERE id=$1")
            .bind(quote)
            .fetch_one(pool)
            .await
            .unwrap(),
    )
}

async fn set_rounding(pool: &PgPool, policy: &str) {
    sqlx::query("UPDATE listing_terms SET rounding_policy=$1")
        .bind(policy)
        .execute(pool)
        .await
        .unwrap();
}

/// AT-26: 26 h and 36 h under each provisional rounding policy (rent 10000/day).
#[sqlx::test(migrations = "../../../db/migrations")]
async fn crp0_26_hour_duration_policy(pool: PgPool) {
    let who = user(&pool).await;
    let u = unit(&pool).await;
    for (policy, h26, h36) in [
        ("CEIL_DAY", 2, 2),
        ("FLOOR_DAY", 1, 1),
        ("NEAREST_DAY", 1, 2),
    ] {
        set_rounding(&pool, policy).await;
        assert_eq!(
            quoted_rent(&pool, who, timed(u, "2026-11-10", 8, 26))
                .await
                .unwrap(),
            h26 * 10000,
            "{policy} 26h"
        );
        assert_eq!(
            quoted_rent(&pool, who, timed(u, "2026-11-10", 8, 36))
                .await
                .unwrap(),
            h36 * 10000,
            "{policy} 36h"
        );
    }
    // Sub-day rentals charge at least one period; unknown policy is refused.
    set_rounding(&pool, "FLOOR_DAY").await;
    assert_eq!(
        quoted_rent(&pool, who, timed(u, "2026-11-10", 8, 5))
            .await
            .unwrap(),
        10000
    );
    set_rounding(&pool, "SOMETHING_ELSE").await;
    let r = quoted_rent(&pool, who, timed(u, "2026-11-10", 8, 26)).await;
    assert!(
        matches!(r, Err(CheckoutError::Policy("ROUNDING_POLICY_UNRESOLVED"))),
        "{r:?}"
    );
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn crp0_end_before_start_rejected(pool: PgPool) {
    let (who, u) = (user(&pool).await, unit(&pool).await);
    let mut bad = timed(u, "2026-11-10", 8, 24);
    std::mem::swap(&mut bad.rental_start, &mut bad.rental_end);
    assert!(matches!(
        quoted_rent(&pool, who, bad).await,
        Err(CheckoutError::Policy("INVALID_RANGE"))
    ));
    let zero = timed(u, "2026-11-10", 8, 0);
    assert!(matches!(
        quoted_rent(&pool, who, zero).await,
        Err(CheckoutError::Policy("INVALID_RANGE"))
    ));
    let mut junk = timed(u, "2026-11-10", 8, 24);
    junk.rental_start = "not-a-date".into();
    assert!(matches!(
        quoted_rent(&pool, who, junk).await,
        Err(CheckoutError::Policy("INVALID_RANGE"))
    ));
}

/// BR-30/63: terms changed after acceptance -> checkout needs a fresh quote.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn crp0_stale_quote_terms_requires_reacceptance(pool: PgPool) {
    let (who, u) = (user(&pool).await, unit(&pool).await);
    let it = item(u, &dt("2026-11-10"), &dt("2026-11-12"), None, None);
    let quote = checkout::create_quote(&pool, who, std::slice::from_ref(&it))
        .await
        .unwrap();
    let agreement: Uuid =
        sqlx::query_scalar("SELECT id FROM agreement_versions WHERE kind='CUSTOMER' LIMIT 1")
            .fetch_one(&pool)
            .await
            .unwrap();
    sqlx::query("INSERT INTO listing_terms (listing_id,revision,rent_paise,deposit_paise,owner_share_bps,agreement_id) SELECT listing_id,2,15000,20000,6000,agreement_id FROM listing_terms LIMIT 1")
        .execute(&pool)
        .await
        .unwrap();
    let r = checkout::create_checkout(&pool, who, quote, agreement).await;
    assert!(
        matches!(r, Err(CheckoutError::Policy("QUOTE_STALE"))),
        "{r:?}"
    );
    assert_eq!(
        count(&pool, "SELECT count(*) FROM checkout_sessions").await,
        0,
        "no hold taken"
    );
    assert_eq!(count(&pool, "SELECT count(*) FROM unit_occupancy").await, 0);
    // A fresh quote carries the new revision and price and succeeds.
    let fresh = checkout::create_quote(&pool, who, &[it]).await.unwrap();
    let (rent, rev): (i64, i64) = sqlx::query_as(
        "SELECT total_rent_paise,(items->0->>'term_revision')::bigint FROM quotes WHERE id=$1",
    )
    .bind(fresh)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!((rent, rev), (30000, 2));
    checkout::create_checkout(&pool, who, fresh, agreement)
        .await
        .unwrap();
}

/// BR-63: the confirmed order keeps the accepted revision after later changes.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn crp0_order_keeps_accepted_term_revision(pool: PgPool) {
    let (who, u) = (user(&pool).await, unit(&pool).await);
    let (session, _, amount) = paid_session(
        &pool,
        who,
        &[item(u, &dt("2026-11-10"), &dt("2026-11-12"), None, None)],
    )
    .await;
    checkout::process_capture(&pool, &evidence(session, amount))
        .await
        .unwrap();
    sqlx::query("INSERT INTO listing_terms (listing_id,revision,rent_paise,deposit_paise,owner_share_bps,agreement_id) SELECT listing_id,2,99999,99999,6000,agreement_id FROM listing_terms LIMIT 1").execute(&pool).await.unwrap();
    let (rev, rent): (i32, i64) =
        sqlx::query_as("SELECT term_revision,rent_paise FROM order_items LIMIT 1")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!((rev, rent), (1, 20000));
}

/// BR-32: serviceability is checked at quote AND again at checkout.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn crp0_disabled_pincode_prevents_checkout(pool: PgPool) {
    let (who, u, d) = (
        user(&pool).await,
        unit(&pool).await,
        slot(&pool, "DELIVERY", 5).await,
    );
    let it = item(
        u,
        &dt("2026-11-10"),
        &dt("2026-11-12"),
        Some((d, "home")),
        None,
    );
    let quote = checkout::create_quote(&pool, who, std::slice::from_ref(&it))
        .await
        .unwrap();
    let agreement: Uuid =
        sqlx::query_scalar("SELECT id FROM agreement_versions WHERE kind='CUSTOMER' LIMIT 1")
            .fetch_one(&pool)
            .await
            .unwrap();
    sqlx::query("UPDATE serviceable_pincodes SET active=false")
        .execute(&pool)
        .await
        .unwrap();
    let r = checkout::create_checkout(&pool, who, quote, agreement).await;
    assert!(
        matches!(r, Err(CheckoutError::Policy("PINCODE_NOT_SERVICEABLE"))),
        "{r:?}"
    );
    let r = checkout::create_quote(&pool, who, std::slice::from_ref(&it)).await;
    assert!(matches!(
        r,
        Err(CheckoutError::Policy("PINCODE_NOT_SERVICEABLE"))
    ));
    let mut missing = it;
    missing.delivery_pincode = None;
    assert!(matches!(
        checkout::create_quote(&pool, who, &[missing]).await,
        Err(CheckoutError::Policy("PINCODE_NOT_SERVICEABLE"))
    ));
    assert_eq!(
        count(&pool, "SELECT count(*) FROM checkout_sessions").await,
        0
    );
    assert_eq!(slot_counts(&pool, d).await, (0, 0));
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn crp0_horizon_and_lead_time_enforced(pool: PgPool) {
    let (who, u) = (user(&pool).await, unit(&pool).await);
    // Default horizon is 30 days (BR-24 confirmed default).
    let far = timed(u, "2026-11-06", 8, 24); // today
    let mut far = far;
    far.rental_start = format!(
        "{}T08:00:00Z",
        (chrono::Utc::now().date_naive() + chrono::Duration::days(45)).format("%Y-%m-%d")
    );
    far.rental_end = format!(
        "{}T08:00:00Z",
        (chrono::Utc::now().date_naive() + chrono::Duration::days(46)).format("%Y-%m-%d")
    );
    assert!(matches!(
        quoted_rent(&pool, who, far).await,
        Err(CheckoutError::Policy("OUTSIDE_BOOKING_HORIZON"))
    ));
    // Minimum lead time (admin-set): a start 4 days out fails a 10-day lead.
    sqlx::query("UPDATE booking_policy SET min_lead_minutes=14400")
        .execute(&pool)
        .await
        .unwrap();
    assert!(matches!(
        quoted_rent(&pool, who, timed(u, "2026-11-10", 8, 24)).await,
        Err(CheckoutError::Policy("BELOW_MIN_LEAD_TIME"))
    ));
    sqlx::query("UPDATE booking_policy SET min_lead_minutes=0,max_rental_days=2")
        .execute(&pool)
        .await
        .unwrap();
    assert!(matches!(
        quoted_rent(&pool, who, timed(u, "2026-11-10", 8, 24 * 5)).await,
        Err(CheckoutError::Policy("EXCEEDS_MAX_RENTAL"))
    ));
    // Past starts are never bookable.
    let mut past = timed(u, "2026-11-10", 8, 24);
    past.rental_start = "2020-01-01T00:00:00Z".into();
    past.rental_end = "2020-01-02T00:00:00Z".into();
    assert!(matches!(
        quoted_rent(&pool, who, past).await,
        Err(CheckoutError::Policy("BELOW_MIN_LEAD_TIME"))
    ));
    assert!(
        quoted_rent(&pool, who, timed(u, "2026-11-10", 8, 24))
            .await
            .is_ok()
    );
}

/// O-04 stays PROPOSED; meanwhile a client-chosen key must never let another
/// customer ride on someone else's reserved visit.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn crp0_client_visit_key_cannot_share_others_capacity(pool: PgPool) {
    let d = slot(&pool, "DELIVERY", 1).await;
    let (a, b) = (unit(&pool).await, unit(&pool).await);
    let (ua, ub) = (user(&pool).await, user(&pool).await);
    checkout_for(
        &pool,
        ua,
        &[item(
            a,
            &dt("2026-11-10"),
            &dt("2026-11-12"),
            Some((d, "home")),
            None,
        )],
    )
    .await
    .unwrap();
    let r = checkout_for(
        &pool,
        ub,
        &[item(
            b,
            &dt("2026-11-10"),
            &dt("2026-11-12"),
            Some((d, "home")),
            None,
        )],
    )
    .await;
    assert!(matches!(r, Err(CheckoutError::CapacityExceeded)), "{r:?}");
    assert_eq!(slot_counts(&pool, d).await, (1, 0));
    // The SAME customer's items with one label still share one visit.
    let d2 = slot(&pool, "DELIVERY", 1).await;
    let (c, e) = (unit(&pool).await, unit(&pool).await);
    checkout_for(
        &pool,
        ub,
        &[
            item(
                c,
                &dt("2026-11-10"),
                &dt("2026-11-12"),
                Some((d2, "Home ")),
                None,
            ),
            item(
                e,
                &dt("2026-11-10"),
                &dt("2026-11-12"),
                Some((d2, "home")),
                None,
            ),
        ],
    )
    .await
    .unwrap();
    assert_eq!(slot_counts(&pool, d2).await, (1, 0));
    assert_counters_ok(&pool).await;
}

/// BR-27: hold duration is policy-driven (default 10 min).
#[sqlx::test(migrations = "../../../db/migrations")]
async fn crp0_hold_duration_from_policy(pool: PgPool) {
    let (who, u) = (user(&pool).await, unit(&pool).await);
    let secs = |s: Uuid| {
        let pool = pool.clone();
        async move {
            sqlx::query_scalar::<_, f64>("SELECT EXTRACT(EPOCH FROM (hold_expires_at-now()))::float8 FROM checkout_sessions WHERE id=$1").bind(s).fetch_one(&pool).await.unwrap()
        }
    };
    let s1 = checkout_for(
        &pool,
        who,
        &[item(u, &dt("2026-11-10"), &dt("2026-11-12"), None, None)],
    )
    .await
    .unwrap();
    assert!(
        (570.0..=600.0).contains(&secs(s1).await),
        "default 10 minutes"
    );
    sqlx::query("UPDATE booking_policy SET hold_secs=120")
        .execute(&pool)
        .await
        .unwrap();
    let v = unit(&pool).await;
    let s2 = checkout_for(
        &pool,
        who,
        &[item(v, &dt("2026-11-10"), &dt("2026-11-12"), None, None)],
    )
    .await
    .unwrap();
    assert!((90.0..=120.0).contains(&secs(s2).await));
}

/// AT-34: a later Admin policy/terms update cannot alter a customer's
/// already captured booking or the quote snapshot on which it was accepted.
/// This tests actual PostgreSQL state, not merely a version number in the UI.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn at_34_confirmed_booking_price_and_policy_snapshot_are_immutable(pool: PgPool) {
    let who = user(&pool).await;
    let u = unit(&pool).await;
    let (session, _, amount) = paid_session(
        &pool,
        who,
        &[item(u, &dt("2026-11-10"), &dt("2026-11-12"), None, None)],
    )
    .await;
    checkout::process_capture(&pool, &evidence(session, amount))
        .await
        .unwrap();

    let quote: Uuid = sqlx::query_scalar("SELECT quote_id FROM checkout_sessions WHERE id=$1")
        .bind(session)
        .fetch_one(&pool)
        .await
        .unwrap();
    let (before_items, before_rent, before_deposit): (serde_json::Value, i64, i64) =
        sqlx::query_as("SELECT items,total_rent_paise,total_deposit_paise FROM quotes WHERE id=$1")
            .bind(quote)
            .fetch_one(&pool)
            .await
            .unwrap();
    let booked: (i32, i64, i64) =
        sqlx::query_as("SELECT term_revision,rent_paise,deposit_paise FROM order_items LIMIT 1")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(before_items[0]["policy_revision"], 1);

    sqlx::query("UPDATE booking_policy SET revision=revision+1,hold_secs=1200,horizon_days=45")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO listing_terms (listing_id,revision,rent_paise,deposit_paise,owner_share_bps,agreement_id)
         SELECT t.listing_id,2,99999,88888,t.owner_share_bps,t.agreement_id
         FROM listing_terms t JOIN variants v ON v.listing_id=t.listing_id
         JOIN garment_units gu ON gu.variant_id=v.id WHERE gu.id=$1 AND t.revision=1"
    ).bind(u).execute(&pool).await.unwrap();

    let (after_items, after_rent, after_deposit): (serde_json::Value, i64, i64) =
        sqlx::query_as("SELECT items,total_rent_paise,total_deposit_paise FROM quotes WHERE id=$1")
            .bind(quote)
            .fetch_one(&pool)
            .await
            .unwrap();
    let booked_after: (i32, i64, i64) =
        sqlx::query_as("SELECT term_revision,rent_paise,deposit_paise FROM order_items LIMIT 1")
            .fetch_one(&pool)
            .await
            .unwrap();

    assert_eq!(
        before_items, after_items,
        "accepted quote snapshot may not change"
    );
    assert_eq!((before_rent, before_deposit), (after_rent, after_deposit));
    assert_eq!(
        booked, booked_after,
        "booked amounts/revision may not be repriced"
    );
    // New quote for another available unit uses the NEW policy revision.
    let other = unit(&pool).await;
    let fresh = checkout::create_quote(
        &pool,
        who,
        &[item(
            other,
            &dt("2026-11-10"),
            &dt("2026-11-12"),
            None,
            None,
        )],
    )
    .await
    .unwrap();
    let revision: i32 = sqlx::query_scalar(
        "SELECT (items->0->>'policy_revision')::integer FROM quotes WHERE id=$1",
    )
    .bind(fresh)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(revision, 2);
}
