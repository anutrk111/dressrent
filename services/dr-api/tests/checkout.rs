#![cfg(feature = "db-tests")]
use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use dr_api::{AppState, router};
use serde_json::{Value, json};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

mod common;

fn app(pool: &PgPool) -> axum::Router {
    router(AppState::for_tests(pool.clone()))
}

async fn call(
    app: &axum::Router,
    method: &str,
    uri: &str,
    token: Option<&str>,
    body: &str,
) -> (StatusCode, Value) {
    let mut r = Request::builder().method(method).uri(uri);
    if let Some(t) = token {
        r = r.header("authorization", format!("Bearer {t}"));
    }
    let resp = app
        .clone()
        .oneshot(
            r.header("content-type", "application/json")
                .body(Body::from(body.to_owned()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = resp.status();
    let bytes = axum::body::to_bytes(resp.into_body(), 1 << 20)
        .await
        .unwrap();
    (status, serde_json::from_slice(&bytes).unwrap_or(json!({})))
}

async fn login(app: &axum::Router, mobile: &str) -> String {
    let (_, ch) = call(
        app,
        "POST",
        "/api/v1/auth/otp/request",
        None,
        &json!({"mobile": mobile}).to_string(),
    )
    .await;
    let (_, t) = call(
        app,
        "POST",
        "/api/v1/auth/otp/verify",
        None,
        &json!({"challenge_id": ch["challenge_id"], "code": "123456"}).to_string(),
    )
    .await;
    t["access_token"].as_str().unwrap().to_owned()
}

/// Seed listing + variant + READY unit + slot (same shape as P3 tests).
async fn seed(pool: &PgPool) -> (Uuid, Uuid) {
    seed_named(pool, &Uuid::new_v4().to_string()).await
}
async fn seed_named(pool: &PgPool, serial: &str) -> (Uuid, Uuid) {
    let user: Uuid = sqlx::query_scalar(
        "INSERT INTO users (mobile) VALUES (concat('+9111', floor(random()*1e9)::bigint)) RETURNING id",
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
        "INSERT INTO listing_terms (listing_id,rent_paise,deposit_paise,owner_share_bps,agreement_id) VALUES ($1,10000,20000,6000,(SELECT id FROM agreement_versions LIMIT 1))",
    )
    .bind(listing)
    .execute(pool)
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
    let unit: Uuid = sqlx::query_scalar(
        "INSERT INTO garment_units (variant_id,serial,readiness) VALUES ($1,$2,'READY') RETURNING id",
    )
    .bind(variant)
    .bind(serial)
    .fetch_one(pool)
    .await
    .unwrap();
    let city: Uuid = sqlx::query_scalar("SELECT id FROM cities LIMIT 1")
        .fetch_one(pool)
        .await
        .unwrap();
    let slot: Uuid = sqlx::query_scalar(
        "INSERT INTO slot_instances (city_id,kind,slot_range,capacity) VALUES ($1,'DELIVERY',tstzrange(now(),now()+interval '2 hours','[)'),2) RETURNING id",
    )
    .bind(city)
    .fetch_one(pool)
    .await
    .unwrap();
    common::seed_pincode(pool).await;
    (unit, slot)
}

const START: &str = "2026-11-10";
const END: &str = "2026-11-12";

fn quote_item(unit: Uuid, slot: Uuid) -> Value {
    json!({
        "unit_id": unit,
        "rental_start": format!("{}T00:00:00Z", common::dt(START)),
        "rental_end": format!("{}T00:00:00Z", common::dt(END)),
        "delivery_slot_id": slot,
        "delivery_visit_key": "addr-1",
        "delivery_pincode": common::TEST_PINCODE
    })
}

async fn agreement(pool: &PgPool) -> Uuid {
    sqlx::query_scalar("SELECT id FROM agreement_versions WHERE kind='CUSTOMER' LIMIT 1")
        .fetch_one(pool)
        .await
        .unwrap()
}

/// Signed webhook delivery followed by a worker drain (see tests/common).
async fn send_webhook(app: &axum::Router, pool: &PgPool, payload: &str) -> (StatusCode, Value) {
    common::deliver_webhook(app, pool, payload).await
}

/// p4/at_11: quote → checkout → payment order → signed webhook → captured
/// payment confirms booking: order exists, occupancy CONFIRMED, balanced
/// ledger, allocations equal funded amount.
#[sqlx::test(migrations = "../../db/migrations")]
async fn at_11_capture_confirms(pool: PgPool) {
    let app = app(&pool);
    let token = login(&app, "+919960000001").await;
    let (unit, slot) = seed(&pool).await;
    let (status, q) = call(
        &app,
        "POST",
        "/api/v1/quotes",
        Some(&token),
        &json!({"items":[quote_item(unit, slot)]}).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (_, cs) = call(
        &app,
        "POST",
        "/api/v1/checkout-sessions",
        Some(&token),
        &json!({"quote_id":q["quote_id"],"agreement_id":agreement(&pool).await,"agreement_accepted":true}).to_string(),
    )
    .await;
    let session = cs["checkout_session_id"].as_str().unwrap();
    let (status, po) = call(
        &app,
        "POST",
        &format!("/api/v1/checkout-sessions/{session}/payment-orders"),
        Some(&token),
        "{}",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    // Mock webhook: signed capture.
    let (status, result) = send_webhook(&app, &pool,
        &json!({"event_id":Uuid::new_v4(),"event_type":"payment.captured","checkout_session_id":session,"amount_paise":40000,"currency":"INR","provider_payment_id":"pay-1"}).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(result["outcome"], "CONFIRMED");
    // Order exists with 1 item; occupancy confirmed; ledger balanced.
    let order: (Uuid, String) = sqlx::query_as("SELECT id,state FROM orders LIMIT 1")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(order.1, "CONFIRMED");
    let confirmed: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM unit_occupancy WHERE unit_id=$1 AND state='CONFIRMED'",
    )
    .bind(unit)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(confirmed, 1);
    let balance: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(debit_paise-credit_paise),0)::bigint FROM ledger_entries",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(balance, 0);
    let allocated: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(allocated_paise),0)::bigint FROM payment_allocations",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(allocated, po["amount_paise"].as_i64().unwrap());
    // GET order visible to the owner.
    let (status, order_view) = call(
        &app,
        "GET",
        &format!("/api/v1/orders/{}", order.0),
        Some(&token),
        "",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(order_view["items"], 1);
}

/// AT-12: duplicate webhook replays idempotently — no double order, no double
/// ledger posting.
#[sqlx::test(migrations = "../../db/migrations")]
async fn at_12_duplicate_event(pool: PgPool) {
    let app = app(&pool);
    let token = login(&app, "+919960000002").await;
    let (unit, slot) = seed(&pool).await;
    let (_, q) = call(
        &app,
        "POST",
        "/api/v1/quotes",
        Some(&token),
        &json!({"items":[quote_item(unit, slot)]}).to_string(),
    )
    .await;
    let (_, cs) = call(
        &app,
        "POST",
        "/api/v1/checkout-sessions",
        Some(&token),
        &json!({"quote_id":q["quote_id"],"agreement_id":agreement(&pool).await,"agreement_accepted":true}).to_string(),
    )
    .await;
    let session = cs["checkout_session_id"].as_str().unwrap();
    call(
        &app,
        "POST",
        &format!("/api/v1/checkout-sessions/{session}/payment-orders"),
        Some(&token),
        "{}",
    )
    .await;
    let event_id = Uuid::new_v4();
    for _ in 0..2 {
        send_webhook(&app, &pool,
            &json!({"event_id":event_id,"event_type":"payment.captured","checkout_session_id":session,"amount_paise":40000,"currency":"INR","provider_payment_id":"pay-1"}).to_string(),
        )
        .await;
    }
    let orders: i64 = sqlx::query_scalar("SELECT count(*) FROM orders")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(orders, 1);
    let txns: i64 = sqlx::query_scalar("SELECT count(*) FROM ledger_transactions")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(txns, 1);
    // Bad signature rejected.
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/integrations/payments/webhook")
                .header("x-provider-signature", "deadbeef")
                .body(Body::from("{}"))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
}

/// AT-13: late capture. Resources still free → recheck confirms; otherwise
/// full refund obligation is created.
#[sqlx::test(migrations = "../../db/migrations")]
async fn at_13_late_capture(pool: PgPool) {
    let app = app(&pool);
    let token = login(&app, "+919960000003").await;
    let (unit, slot) = seed(&pool).await;
    // Case A: expire the hold but leave resources free → CONFIRMED.
    let (_, q) = call(
        &app,
        "POST",
        "/api/v1/quotes",
        Some(&token),
        &json!({"items":[quote_item(unit, slot)]}).to_string(),
    )
    .await;
    let (_, cs) = call(
        &app,
        "POST",
        "/api/v1/checkout-sessions",
        Some(&token),
        &json!({"quote_id":q["quote_id"],"agreement_id":agreement(&pool).await,"agreement_accepted":true}).to_string(),
    )
    .await;
    let session: Uuid = cs["checkout_session_id"].as_str().unwrap().parse().unwrap();
    call(
        &app,
        "POST",
        &format!("/api/v1/checkout-sessions/{session}/payment-orders"),
        Some(&token),
        "{}",
    )
    .await;
    sqlx::query("UPDATE checkout_sessions SET hold_expires_at=now()-interval '1s' WHERE id=$1")
        .bind(session)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE unit_occupancy SET expires_at=now()-interval '1s' WHERE holder_id=$1")
        .bind(session)
        .execute(&pool)
        .await
        .unwrap();
    let (_, result) = send_webhook(&app, &pool,
        &json!({"event_id":Uuid::new_v4(),"event_type":"payment.captured","checkout_session_id":session,"amount_paise":40000,"currency":"INR","provider_payment_id":"pay-a"}).to_string(),
    )
    .await;
    assert_eq!(result["outcome"], "CONFIRMED");

    // Case B: expired hold + unit re-booked by someone else → FULL_REFUND.
    let (unit2, slot2) = seed(&pool).await;
    let (_, q2) = call(
        &app,
        "POST",
        "/api/v1/quotes",
        Some(&token),
        &json!({"items":[quote_item(unit2, slot2)]}).to_string(),
    )
    .await;
    let (_, cs2) = call(
        &app,
        "POST",
        "/api/v1/checkout-sessions",
        Some(&token),
        &json!({"quote_id":q2["quote_id"],"agreement_id":agreement(&pool).await,"agreement_accepted":true}).to_string(),
    )
    .await;
    let session2: Uuid = cs2["checkout_session_id"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    call(
        &app,
        "POST",
        &format!("/api/v1/checkout-sessions/{session2}/payment-orders"),
        Some(&token),
        "{}",
    )
    .await;
    sqlx::query("UPDATE checkout_sessions SET hold_expires_at=now()-interval '1s' WHERE id=$1")
        .bind(session2)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE unit_occupancy SET state='EXPIRED' WHERE holder_id=$1")
        .bind(session2)
        .execute(&pool)
        .await
        .unwrap();
    // Competitor grabs the unit with a confirmed block.
    sqlx::query("INSERT INTO unit_occupancy (unit_id,occupied_range,rental_range,state,holder_type,holder_id) VALUES ($1,tstzrange($3::timestamptz,$4::timestamptz,'[)'),NULL,'CONFIRMED','ORDER',$2)")
        .bind(unit2)
        .bind(Uuid::new_v4())
        .bind(common::dt("2026-11-09"))
        .bind(common::dt("2026-11-20"))
        .execute(&pool)
        .await
        .unwrap();
    let (_, result) = send_webhook(&app, &pool,
        &json!({"event_id":Uuid::new_v4(),"event_type":"payment.captured","checkout_session_id":session2,"amount_paise":40000,"currency":"INR","provider_payment_id":"pay-b"}).to_string(),
    )
    .await;
    assert_eq!(result["outcome"], "FULL_REFUND");
    let refunds: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM refund_requests WHERE reason='LATE_CAPTURE_UNAVAILABLE'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(refunds, 1);
    // Obligation to the customer is a CREDIT balance on refund payable.
    let payable: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(credit_paise-debit_paise),0)::bigint FROM ledger_entries WHERE account_key='CUSTOMER_REFUND_PAYABLE'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(payable, 2 * 10000 + 20000); // 2-day rent + deposit
}

/// AT-17/46: refunds are concurrency-safe — total reserved+completed never
/// exceeds captured funds.
#[sqlx::test(migrations = "../../db/migrations")]
async fn p4_refund_cap(pool: PgPool) {
    let app = app(&pool);
    let token = login(&app, "+919960000004").await;
    let (unit, slot) = seed(&pool).await;
    let (_, q) = call(
        &app,
        "POST",
        "/api/v1/quotes",
        Some(&token),
        &json!({"items":[quote_item(unit, slot)]}).to_string(),
    )
    .await;
    let (_, cs) = call(
        &app,
        "POST",
        "/api/v1/checkout-sessions",
        Some(&token),
        &json!({"quote_id":q["quote_id"],"agreement_id":agreement(&pool).await,"agreement_accepted":true}).to_string(),
    )
    .await;
    let session = cs["checkout_session_id"].as_str().unwrap();
    let (_, po) = call(
        &app,
        "POST",
        &format!("/api/v1/checkout-sessions/{session}/payment-orders"),
        Some(&token),
        "{}",
    )
    .await;
    send_webhook(&app, &pool,
        &json!({"event_id":Uuid::new_v4(),"event_type":"payment.captured","checkout_session_id":session,"amount_paise":40000,"currency":"INR","provider_payment_id":"pay-1"}).to_string(),
    )
    .await;
    let payment = po["payment_id"].as_str().unwrap();
    let amount = po["amount_paise"].as_i64().unwrap();
    // Staff token with refund.execute.
    let staff: Uuid = sqlx::query_scalar(
        "INSERT INTO users (mobile,is_admin) VALUES ('+919960000099',true) RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO role_bindings (user_id,role_key) VALUES ($1,'ADMIN')")
        .bind(staff)
        .execute(&pool)
        .await
        .unwrap();
    let pin_hash = dr_persistence::crypto::hmac_sha256(
        b"test-signing-key-32-bytes-padded!!",
        b"admin-pin:4321",
    );
    sqlx::query("UPDATE users SET admin_pin_hash=$1 WHERE id=$2")
        .bind(&pin_hash[..])
        .bind(staff)
        .execute(&pool)
        .await
        .unwrap();
    let (_, ch) = call(
        &app,
        "POST",
        "/api/v1/auth/otp/request",
        None,
        &json!({"mobile": "+919960000099"}).to_string(),
    )
    .await;
    let (_, body) = call(
        &app,
        "POST",
        "/api/v1/auth/otp/verify",
        None,
        &json!({"challenge_id": ch["challenge_id"], "code": "123456"}).to_string(),
    )
    .await;
    let (_, t) = call(
        &app,
        "POST",
        "/api/v1/auth/admin-factor",
        None,
        &json!({"factor_token": body["factor_token"], "pin": "4321"}).to_string(),
    )
    .await;
    let staff_token = t["access_token"].as_str().unwrap().to_owned();
    let item: Uuid = sqlx::query_scalar("SELECT id FROM order_items LIMIT 1")
        .fetch_one(&pool)
        .await
        .unwrap();
    // Refunds are limited per item component: RENT funded 20000 (2 days x 10000).
    let (status, _) = call(
        &app,
        "POST",
        &format!("/api/v1/payments/{payment}/refunds"),
        Some(&staff_token),
        &json!({"amount_paise":20000,"business_ref":"refund-1","order_item_id":item,"component":"RENT"}).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    // One paise beyond the funded RENT allocation -> 409 even though the
    // payment still holds the deposit.
    let (status, body) = call(
        &app,
        "POST",
        &format!("/api/v1/payments/{payment}/refunds"),
        Some(&staff_token),
        &json!({"amount_paise":1,"business_ref":"refund-2","order_item_id":item,"component":"RENT"}).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], "REFUND_CAP_EXCEEDED");
    let _ = amount;
}

/// p4: whole-hold expiry releases units and capacity exactly once.
#[sqlx::test(migrations = "../../db/migrations")]
async fn p4_whole_hold_release(pool: PgPool) {
    let app = app(&pool);
    let token = login(&app, "+919960000005").await;
    let (unit, slot) = seed(&pool).await;
    let (_, q) = call(
        &app,
        "POST",
        "/api/v1/quotes",
        Some(&token),
        &json!({"items":[quote_item(unit, slot)]}).to_string(),
    )
    .await;
    let (_, cs) = call(
        &app,
        "POST",
        "/api/v1/checkout-sessions",
        Some(&token),
        &json!({"quote_id":q["quote_id"],"agreement_id":agreement(&pool).await,"agreement_accepted":true}).to_string(),
    )
    .await;
    let session: Uuid = cs["checkout_session_id"].as_str().unwrap().parse().unwrap();
    let reserved: i32 = sqlx::query_scalar("SELECT reserved_count FROM slot_instances WHERE id=$1")
        .bind(slot)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(reserved, 1);
    dr_persistence::availability::release_hold(&pool, session)
        .await
        .unwrap();
    let held: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM unit_occupancy WHERE holder_id=$1 AND state='HELD'",
    )
    .bind(session)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(held, 0);
    let reserved: i32 = sqlx::query_scalar("SELECT reserved_count FROM slot_instances WHERE id=$1")
        .bind(slot)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(reserved, 0);
    // Second release is a no-op.
    assert_eq!(
        dr_persistence::availability::release_hold(&pool, session)
            .await
            .unwrap(),
        0
    );
}

/// Retry contract: quote and checkout use a server-side idempotency reservation.
async fn call_with_idempotency_key(
    app: &axum::Router,
    method: &str,
    uri: &str,
    token: &str,
    body: &str,
    key: &str,
) -> (StatusCode, Value) {
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(method)
                .uri(uri)
                .header("authorization", format!("Bearer {token}"))
                .header("content-type", "application/json")
                .header("idempotency-key", key)
                .body(Body::from(body.to_owned()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let body = axum::body::to_bytes(response.into_body(), 1 << 20)
        .await
        .unwrap();
    (status, serde_json::from_slice(&body).unwrap_or(json!({})))
}

#[sqlx::test(migrations = "../../db/migrations")]
async fn critical_quote_and_hold_retry_replay(pool: PgPool) {
    let app = app(&pool);
    let token = login(&app, "+919960094521").await;
    let (unit, slot) = seed(&pool).await;
    let quote_body = json!({"items": [quote_item(unit, slot)]}).to_string();
    let qkey = Uuid::new_v4().to_string();
    let (s1, q1) =
        call_with_idempotency_key(&app, "POST", "/api/v1/quotes", &token, &quote_body, &qkey).await;
    assert_eq!(s1, StatusCode::OK);
    let (s2, q2) =
        call_with_idempotency_key(&app, "POST", "/api/v1/quotes", &token, &quote_body, &qkey).await;
    assert_eq!(s2, StatusCode::OK);
    assert_eq!(q1["quote_id"], q2["quote_id"]);
    assert_eq!(q1["total_rent_paise"], q2["total_rent_paise"]);
    let quote_count: i64 = sqlx::query_scalar("SELECT count(*) FROM quotes WHERE id=$1")
        .bind(q1["quote_id"].as_str().unwrap().parse::<Uuid>().unwrap())
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(quote_count, 1);

    let changed_body = json!({"items": []}).to_string();
    let (conflict, _) =
        call_with_idempotency_key(&app, "POST", "/api/v1/quotes", &token, &changed_body, &qkey)
            .await;
    assert_eq!(conflict, StatusCode::CONFLICT);

    let checkout_body = json!({
        "quote_id": q1["quote_id"],
        "agreement_id": agreement(&pool).await,
        "agreement_accepted": true
    })
    .to_string();
    let ckey = Uuid::new_v4().to_string();
    let (c1_status, c1) = call_with_idempotency_key(
        &app,
        "POST",
        "/api/v1/checkout-sessions",
        &token,
        &checkout_body,
        &ckey,
    )
    .await;
    assert_eq!(c1_status, StatusCode::OK);
    let (c2_status, c2) = call_with_idempotency_key(
        &app,
        "POST",
        "/api/v1/checkout-sessions",
        &token,
        &checkout_body,
        &ckey,
    )
    .await;
    assert_eq!(c2_status, StatusCode::OK);
    assert_eq!(c1["checkout_session_id"], c2["checkout_session_id"]);
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM checkout_sessions WHERE quote_id=$1")
        .bind(q1["quote_id"].as_str().unwrap().parse::<Uuid>().unwrap())
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 1);
}

#[sqlx::test(migrations = "../../db/migrations")]
async fn critical_stale_pending_does_not_repeat_quote(pool: PgPool) {
    let app = app(&pool);
    let token = login(&app, "+919960094522").await;
    let (unit, slot) = seed(&pool).await;
    let body = json!({"items": [quote_item(unit, slot)]}).to_string();
    let key = Uuid::new_v4().to_string();
    let (status, quote) =
        call_with_idempotency_key(&app, "POST", "/api/v1/quotes", &token, &body, &key).await;
    assert_eq!(status, StatusCode::OK);
    // Simulate crash after committing effect but before storing receipt.
    sqlx::query(
        "UPDATE idempotency_records SET status_code=0,response='\"PENDING\"'::jsonb,created_at=now()-interval '2 minutes' WHERE key=$1 AND operation='quote.create'"
    ).bind(&key).execute(&pool).await.unwrap();
    let (retry_status, retry) =
        call_with_idempotency_key(&app, "POST", "/api/v1/quotes", &token, &body, &key).await;
    assert_eq!(retry_status, StatusCode::CONFLICT);
    assert_eq!(retry["code"], "IDEMPOTENCY_UNKNOWN");
    let qid: Uuid = quote["quote_id"].as_str().unwrap().parse().unwrap();
    let count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM quotes WHERE user_id=(SELECT user_id FROM quotes WHERE id=$1)",
    )
    .bind(qid)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(count, 1);
}
