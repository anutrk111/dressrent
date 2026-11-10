#![allow(dead_code)]
//! Shared seed/fault helpers for CR-P0 PostgreSQL tests.
use dr_persistence::availability;
use dr_persistence::checkout::{self, CheckoutError, QuoteItem};
use sqlx::PgPool;
use uuid::Uuid;

pub async fn user(pool: &PgPool) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO users (mobile) VALUES (concat('+9177', floor(random()*1e9)::bigint)) RETURNING id",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

/// A bookable unit on its own ACTIVE listing with terms + commitment.
pub async fn unit(pool: &PgPool) -> Uuid {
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

pub async fn slot(pool: &PgPool, kind: &str, capacity: i32) -> Uuid {
    seed_pincode(pool).await;
    sqlx::query_scalar(
        "INSERT INTO slot_instances (city_id,kind,slot_range,capacity) VALUES ((SELECT id FROM cities LIMIT 1),$1,tstzrange(now(),now()+interval '2 hours','[)'),$2) RETURNING id",
    )
    .bind(kind)
    .bind(capacity)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// Slot in a specific city (serviceable pincode seeded for the same city).
pub async fn slot_with_city(pool: &PgPool, city: Uuid, kind: &str, capacity: i32) -> Uuid {
    sqlx::query("INSERT INTO serviceable_pincodes (city_id,pincode,active) VALUES ($1,$2,true) ON CONFLICT (city_id,pincode) DO NOTHING")
        .bind(city)
        .bind(TEST_PINCODE)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query_scalar(
        "INSERT INTO slot_instances (city_id,kind,slot_range,capacity) VALUES ($1,$2,tstzrange(now(),now()+interval '2 hours','[)'),$3) RETURNING id",
    )
    .bind(city)
    .bind(kind)
    .bind(capacity)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// Date shifted so the historical literal 2026-11-06 maps to "today" (UTC).
/// Keeps fixtures valid against the live clock and the booking window.
pub fn dt(lit: &str) -> String {
    let anchor = chrono::NaiveDate::from_ymd_opt(2026, 11, 6).unwrap();
    let date = chrono::NaiveDate::parse_from_str(lit, "%Y-%m-%d").unwrap();
    (chrono::Utc::now().date_naive() + (date - anchor))
        .format("%Y-%m-%d")
        .to_string()
}

pub const TEST_PINCODE: &str = "492001";

pub fn item(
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
        delivery_pincode: d.map(|_| TEST_PINCODE.to_owned()),
    }
}

pub async fn checkout_for(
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

pub async fn assert_counters_ok(pool: &PgPool) {
    let drift = availability::counter_invariant(pool).await.unwrap();
    assert!(drift.is_empty(), "counter drift: {drift:?}");
}

pub async fn slot_counts(pool: &PgPool, slot: Uuid) -> (i32, i32) {
    sqlx::query_as("SELECT reserved_count,confirmed_count FROM slot_instances WHERE id=$1")
        .bind(slot)
        .fetch_one(pool)
        .await
        .unwrap()
}

pub async fn expire_all(pool: &PgPool, session: Uuid) {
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

pub async fn sweep(pool: &PgPool) {
    let mut tx = pool.begin().await.unwrap();
    availability::expire_stale(&mut tx).await.unwrap();
    tx.commit().await.unwrap();
}

/// Checkout + payment order; returns (session, payment, amount).
pub async fn paid_session(pool: &PgPool, who: Uuid, items: &[QuoteItem]) -> (Uuid, Uuid, i64) {
    let session = checkout_for(pool, who, items).await.unwrap();
    let (payment, amount) = checkout::create_payment_order(pool, who, session)
        .await
        .unwrap();
    (session, payment, amount)
}

pub fn evidence(session: Uuid, amount: i64) -> checkout::VerifiedCapture {
    checkout::VerifiedCapture {
        session_id: session,
        provider_event_id: format!("evt-{}", Uuid::new_v4()),
        provider_payment_id: format!("pay-{}", Uuid::new_v4()),
        amount_paise: amount,
        currency: "INR".into(),
    }
}

/// Make the hold stale the way time would: session, unit rows and refs.
pub async fn make_stale(pool: &PgPool, session: Uuid) {
    expire_all(pool, session).await;
}

/// Fault injection: raise on the given statement kind for `table`.
pub async fn inject_fault(pool: &PgPool, name: &str, table: &str, op: &str, when: &str) {
    sqlx::query(&format!(
        "CREATE OR REPLACE FUNCTION fault_{name}() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'INJECTED_FAULT_{name}'; END $$"
    ))
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(&format!(
        "CREATE TRIGGER fault_{name} BEFORE {op} ON {table} FOR EACH ROW {when} EXECUTE FUNCTION fault_{name}()"
    ))
    .execute(pool)
    .await
    .unwrap();
}

pub async fn clear_fault(pool: &PgPool, name: &str, table: &str) {
    sqlx::query(&format!("DROP TRIGGER IF EXISTS fault_{name} ON {table}"))
        .execute(pool)
        .await
        .unwrap();
}

pub async fn count(pool: &PgPool, sql: &str) -> i64 {
    sqlx::query_scalar(sql).fetch_one(pool).await.unwrap()
}

/// Whole-system money/inventory invariants asserted after every scenario.
pub async fn assert_system_invariants(pool: &PgPool) {
    assert_counters_ok(pool).await;
    let unbalanced = count(
        pool,
        "SELECT count(*) FROM (SELECT transaction_id FROM ledger_entries GROUP BY transaction_id HAVING SUM(debit_paise)<>SUM(credit_paise)) t",
    )
    .await;
    assert_eq!(unbalanced, 0, "unbalanced ledger transactions");
    let dup_orders = count(
        pool,
        "SELECT count(*) FROM (SELECT checkout_session_id FROM orders GROUP BY 1 HAVING count(*)>1) t",
    )
    .await;
    assert_eq!(dup_orders, 0, "duplicate order per session");
    let confirmed_without_order = count(
        pool,
        "SELECT count(*) FROM unit_occupancy o WHERE o.state='CONFIRMED' AND o.holder_type='ORDER' IS NOT TRUE AND o.holder_id IS NOT NULL AND NOT EXISTS (SELECT 1 FROM orders od WHERE od.checkout_session_id=o.holder_id)",
    )
    .await;
    assert_eq!(
        confirmed_without_order, 0,
        "confirmed inventory with no order"
    );
    let captured_without_disposition = count(
        pool,
        "SELECT count(*) FROM payments WHERE state='CAPTURED' AND disposition IS NULL",
    )
    .await;
    assert_eq!(
        captured_without_disposition, 0,
        "captured payment lacking disposition"
    );
}

use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use tower::ServiceExt;

pub fn sign(raw: &[u8]) -> String {
    dr_persistence::crypto::to_hex(&dr_persistence::crypto::hmac_sha256(
        dr_api::TEST_WEBHOOK_SECRET,
        raw,
    ))
}

/// POST raw bytes to the webhook with an explicit (possibly wrong/absent) signature.
pub async fn post_webhook(
    app: &axum::Router,
    raw: &str,
    signature: Option<&str>,
) -> (StatusCode, serde_json::Value) {
    let mut req = Request::builder()
        .method("POST")
        .uri("/api/v1/integrations/payments/webhook")
        .header("content-type", "application/octet-stream");
    if let Some(sig) = signature {
        req = req.header("x-provider-signature", sig);
    }
    let resp = app
        .clone()
        .oneshot(req.body(Body::from(raw.to_owned())).unwrap())
        .await
        .unwrap();
    let status = resp.status();
    let bytes = axum::body::to_bytes(resp.into_body(), 1 << 20)
        .await
        .unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(serde_json::json!({})),
    )
}

/// Run the worker dispatcher until idle (deterministic stand-in for dr-worker).
pub async fn drain_outbox(pool: &PgPool) -> Vec<(String, bool)> {
    let mut done = Vec::new();
    let providers = dr_integrations::Providers::mock();
    while let Some(item) = dr_persistence::run_outbox_once(pool, &providers)
        .await
        .unwrap()
    {
        done.push(item);
        if done.len() > 50 {
            break;
        }
    }
    done
}

/// Signed delivery + worker drain; reports the stored capture disposition.
pub async fn deliver_webhook(
    app: &axum::Router,
    pool: &PgPool,
    raw: &str,
) -> (StatusCode, serde_json::Value) {
    let (status, mut body) = post_webhook(app, raw, Some(&sign(raw.as_bytes()))).await;
    drain_outbox(pool).await;
    if let Ok(payload) = serde_json::from_str::<serde_json::Value>(raw)
        && let Some(session) = payload["checkout_session_id"].as_str()
    {
        let d: Option<String> = sqlx::query_scalar(
            "SELECT disposition FROM payments WHERE checkout_session_id=$1::uuid",
        )
        .bind(session)
        .fetch_optional(pool)
        .await
        .unwrap()
        .flatten();
        body["outcome"] = match d.as_deref() {
            Some("CONFIRMED") => "CONFIRMED".into(),
            Some("FULL_REFUND_PENDING") => "FULL_REFUND".into(),
            _ => serde_json::Value::Null,
        };
    }
    (status, body)
}

/// Admin user with the ADMIN role and a completed second factor.
pub async fn admin_token(pool: &PgPool, app: &axum::Router, mobile: &str) -> String {
    async fn call(app: &axum::Router, uri: &str, body: serde_json::Value) -> serde_json::Value {
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(uri)
                    .header("content-type", "application/json")
                    .body(Body::from(body.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        let bytes = axum::body::to_bytes(resp.into_body(), 1 << 20)
            .await
            .unwrap();
        serde_json::from_slice(&bytes).unwrap_or_default()
    }
    let pin = dr_persistence::crypto::hmac_sha256(
        b"test-signing-key-32-bytes-padded!!",
        b"admin-pin:4321",
    );
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO users (mobile,is_admin,admin_pin_hash) VALUES ($1,true,$2) RETURNING id",
    )
    .bind(mobile)
    .bind(&pin[..])
    .fetch_one(pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO role_bindings (user_id,role_key) VALUES ($1,'ADMIN')")
        .bind(id)
        .execute(pool)
        .await
        .unwrap();
    let ch = call(
        app,
        "/api/v1/auth/otp/request",
        serde_json::json!({"mobile": mobile}),
    )
    .await;
    let v = call(
        app,
        "/api/v1/auth/otp/verify",
        serde_json::json!({"challenge_id": ch["challenge_id"], "code": "123456"}),
    )
    .await;
    let t = call(
        app,
        "/api/v1/auth/admin-factor",
        serde_json::json!({"factor_token": v["factor_token"], "pin": "4321"}),
    )
    .await;
    t["access_token"].as_str().unwrap().to_owned()
}

/// Captured N-item order; returns (payment, item ids by index, amount).
pub async fn captured_order(pool: &PgPool, n: usize) -> (Uuid, Vec<Uuid>, i64) {
    let who = user(pool).await;
    let mut items = Vec::new();
    for i in 0..n {
        let u = unit(pool).await;
        items.push(item(
            u,
            &dt(&format!("2026-11-{:02}", 10 + i * 4)),
            &dt(&format!("2026-11-{:02}", 12 + i * 4)),
            None,
            None,
        ));
    }
    let (session, payment, amount) = paid_session(pool, who, &items).await;
    checkout::process_capture(pool, &evidence(session, amount))
        .await
        .unwrap();
    let ids: Vec<Uuid> = sqlx::query_scalar("SELECT oi.id FROM order_items oi JOIN payment_allocations pa ON pa.order_item_id=oi.id AND pa.component='RENT' WHERE pa.payment_id=$1 ORDER BY pa.item_index")
        .bind(payment)
        .fetch_all(pool)
        .await
        .unwrap();
    (payment, ids, amount)
}

pub async fn drain_outbox_with(
    pool: &PgPool,
    gw: &dr_integrations::MockProvider,
) -> Vec<(String, bool)> {
    let mut done = Vec::new();
    let providers = dr_integrations::Providers::of(std::sync::Arc::new(gw.clone()));
    while let Some(item) = dr_persistence::run_outbox_once(pool, &providers)
        .await
        .unwrap()
    {
        done.push(item);
        if done.len() > 50 {
            break;
        }
    }
    done
}

/// Enabled serviceable pincode used by delivery fixtures (BR-32).
pub async fn seed_pincode(pool: &PgPool) {
    sqlx::query("INSERT INTO serviceable_pincodes (city_id,pincode) VALUES ((SELECT id FROM cities LIMIT 1),$1) ON CONFLICT (city_id,pincode) DO NOTHING")
        .bind(TEST_PINCODE)
        .execute(pool)
        .await
        .unwrap();
}

/// Unit on an ACTIVE listing (via `unit()`) with a chosen custody, plus an
/// order item so delivery/pickup tasks resolve a counterparty.
pub async fn custody_fixture(pool: &PgPool, custody: &str) -> (Uuid, Uuid) {
    let unit = unit(pool).await;
    sqlx::query("UPDATE garment_units SET custody=$2 WHERE id=$1")
        .bind(unit)
        .bind(custody)
        .execute(pool)
        .await
        .unwrap();
    let customer = user(pool).await;
    let quote: Uuid = sqlx::query_scalar(
        "INSERT INTO quotes (user_id,items,total_rent_paise,total_deposit_paise,expires_at) VALUES ($1,'[]',0,0,now()+interval '1 hour') RETURNING id",
    )
    .bind(customer)
    .fetch_one(pool)
    .await
    .unwrap();
    let session: Uuid = sqlx::query_scalar(
        "INSERT INTO checkout_sessions (user_id,quote_id,agreement_version_id,hold_expires_at) VALUES ($1,$2,(SELECT id FROM agreement_versions LIMIT 1),now()+interval '1 hour') RETURNING id",
    )
    .bind(customer)
    .bind(quote)
    .fetch_one(pool)
    .await
    .unwrap();
    let order: Uuid = sqlx::query_scalar(
        "INSERT INTO orders (order_ref,user_id,checkout_session_id) VALUES (concat('T-',gen_random_uuid()::text),$1,$2) RETURNING id",
    )
    .bind(customer)
    .bind(session)
    .fetch_one(pool)
    .await
    .unwrap();
    let item: Uuid = sqlx::query_scalar(
        "INSERT INTO order_items (order_id,unit_id,rent_paise,deposit_paise,rental_range,occupied_range) VALUES ($1,$2,1,1,tstzrange(now(),now()+interval '3 days'),tstzrange(now(),now()+interval '3 days')) RETURNING id",
    )
    .bind(order)
    .bind(unit)
    .fetch_one(pool)
    .await
    .unwrap();
    // Fully delivery-eligible by default (P0-05): server-verified capture +
    // approved customer identity. Gate tests strip these individually.
    sqlx::query("INSERT INTO payments (checkout_session_id,order_id,amount_paise,state,verified_by,captured_at) VALUES ($1,$2,2,'CAPTURED','EVENT',now())")
        .bind(session)
        .bind(order)
        .execute(pool)
        .await
        .unwrap();
    approve_identity(pool, customer).await;
    (unit, item)
}

pub async fn approve_identity(pool: &PgPool, customer: Uuid) {
    let sub: Uuid = sqlx::query_scalar(
        "INSERT INTO identity_submissions (user_id,purpose,revision,status) VALUES ($1,'CUSTOMER_BOOKING',(SELECT COALESCE(max(revision),0)+1 FROM identity_submissions WHERE user_id=$1 AND purpose='CUSTOMER_BOOKING'),'APPROVED') RETURNING id",
    )
    .bind(customer)
    .fetch_one(pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO customer_verification (user_id,approved_submission_id) VALUES ($1,$2) ON CONFLICT (user_id) DO NOTHING")
        .bind(customer)
        .bind(sub)
        .execute(pool)
        .await
        .unwrap();
}

/// OTP login for an existing user row's mobile (fixed dev code).
pub async fn login_token(app: &axum::Router, pool: &PgPool, mobile: &str) -> String {
    use axum::{body::Body, http::Request};
    use tower::ServiceExt;
    let _ = pool;
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/otp/request")
                .header("content-type", "application/json")
                .body(Body::from(serde_json::json!({"mobile":mobile}).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let ch: serde_json::Value = serde_json::from_slice(
        &axum::body::to_bytes(resp.into_body(), 1 << 20)
            .await
            .unwrap(),
    )
    .unwrap();
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/otp/verify")
                .header("content-type", "application/json")
                .body(Body::from(
                    serde_json::json!({"challenge_id":ch["challenge_id"],"code":"123456"})
                        .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let t: serde_json::Value = serde_json::from_slice(
        &axum::body::to_bytes(resp.into_body(), 1 << 20)
            .await
            .unwrap(),
    )
    .unwrap();
    t["access_token"].as_str().unwrap().to_owned()
}
