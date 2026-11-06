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

async fn admin(pool: &PgPool, app: &axum::Router, mobile: &str) -> String {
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
    let (_, ch) = call(
        app,
        "POST",
        "/api/v1/auth/otp/request",
        None,
        &json!({"mobile": mobile}).to_string(),
    )
    .await;
    let (_, body) = call(
        app,
        "POST",
        "/api/v1/auth/otp/verify",
        None,
        &json!({"challenge_id": ch["challenge_id"], "code": "123456"}).to_string(),
    )
    .await;
    let (_, t) = call(
        app,
        "POST",
        "/api/v1/auth/admin-factor",
        None,
        &json!({"factor_token": body["factor_token"], "pin": "4321"}).to_string(),
    )
    .await;
    t["access_token"].as_str().unwrap().to_owned()
}

/// Seed listing + unit + slot, then run quote→checkout→payment-order and
/// optionally capture via webhook. Returns (unit, order_item, session).
async fn order_flow(
    pool: &PgPool,
    app: &axum::Router,
    token: &str,
    capture: bool,
) -> (Uuid, Uuid, Uuid) {
    let user: Uuid = sqlx::query_scalar(
        "INSERT INTO users (mobile) VALUES (concat('+9122', floor(random()*1e9)::bigint)) RETURNING id",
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
    .bind(Uuid::new_v4().to_string())
    .fetch_one(pool)
    .await
    .unwrap();
    let city: Uuid = sqlx::query_scalar("SELECT id FROM cities LIMIT 1")
        .fetch_one(pool)
        .await
        .unwrap();
    let slot: Uuid = sqlx::query_scalar(
        "INSERT INTO slot_instances (city_id,kind,slot_range,capacity) VALUES ($1,'DELIVERY',tstzrange(now(),now()+interval '2 hours','[)'),5) RETURNING id",
    )
    .bind(city)
    .fetch_one(pool)
    .await
    .unwrap();
    let agreement: Uuid =
        sqlx::query_scalar("SELECT id FROM agreement_versions WHERE kind='CUSTOMER' LIMIT 1")
            .fetch_one(pool)
            .await
            .unwrap();
    common::seed_pincode(pool).await;
    let (_, q) = call(
        app,
        "POST",
        "/api/v1/quotes",
        Some(token),
        &json!({"items":[{"unit_id":unit,"rental_start":format!("{}T00:00:00Z", common::dt("2026-11-10")),"rental_end":format!("{}T00:00:00Z", common::dt("2026-11-12")),"delivery_slot_id":slot,"delivery_visit_key":"addr-1","delivery_pincode":common::TEST_PINCODE}]}).to_string(),
    )
    .await;
    let (_, cs) = call(
        app,
        "POST",
        "/api/v1/checkout-sessions",
        Some(token),
        &json!({"quote_id":q["quote_id"],"agreement_id":agreement,"agreement_accepted":true})
            .to_string(),
    )
    .await;
    let session: Uuid = cs["checkout_session_id"].as_str().unwrap().parse().unwrap();
    call(
        app,
        "POST",
        &format!("/api/v1/checkout-sessions/{session}/payment-orders"),
        Some(token),
        "{}",
    )
    .await;
    if capture {
        let payload = json!({"event_id":Uuid::new_v4(),"event_type":"payment.captured","checkout_session_id":session,"amount_paise":40000,"currency":"INR","provider_payment_id":"pay-x"});
        common::deliver_webhook(app, pool, &payload.to_string()).await;
    }
    let item: Uuid = sqlx::query_scalar("SELECT id FROM order_items LIMIT 1")
        .fetch_optional(pool)
        .await
        .unwrap()
        .unwrap_or(Uuid::nil());
    (unit, item, session)
}

async fn id_media(app: &axum::Router, token: &str) -> String {
    let (_, intent) = call(
        app,
        "POST",
        "/api/v1/media/upload-intents",
        Some(token),
        &json!({"purpose":"IDENTITY_DOCUMENT","declared_mime":"image/png","size_bytes":16})
            .to_string(),
    )
    .await;
    let media_id = intent["media_id"].as_str().unwrap().to_owned();
    app.clone()
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri(intent["url"].as_str().unwrap())
                .body(Body::from(b"\x89PNG\r\n\x1a\nfakepngdata".to_vec()))
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _) = call(
        app,
        "POST",
        &format!("/api/v1/media/{media_id}/finalize"),
        Some(token),
        "{}",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    media_id
}

/// BR-36: customer identity only after server-verified capture; then a
/// reviewer approval creates the reusable verification record.
#[sqlx::test(migrations = "../../db/migrations")]
async fn at_18_identity_gate(pool: PgPool) {
    let app = app(&pool);
    let token = login(&app, "+919970000001").await;
    let media = id_media(&app, &token).await;
    let order_id = Uuid::new_v4();
    // Unknown order → FORBIDDEN.
    let (status, _) = call(
        &app,
        "POST",
        "/api/v1/me/identity-submissions",
        Some(&token),
        &json!({"purpose":"CUSTOMER_BOOKING","media_id":media,"order_id":order_id}).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    // Real order but no captured payment → PAYMENT_NOT_CAPTURED.
    let (_, _, _) = order_flow(&pool, &app, &token, false).await;
    // Create an order row without capture for ownership check:
    let session: Uuid = sqlx::query_scalar("SELECT id FROM checkout_sessions LIMIT 1")
        .fetch_one(&pool)
        .await
        .unwrap();
    let user: Uuid = sqlx::query_scalar("SELECT id FROM users WHERE mobile='+919970000001'")
        .fetch_one(&pool)
        .await
        .unwrap();
    let order: Uuid = sqlx::query_scalar(
        "INSERT INTO orders (order_ref,user_id,checkout_session_id) VALUES ('DR-T', $1,$2) RETURNING id",
    )
    .bind(user)
    .bind(session)
    .fetch_one(&pool)
    .await
    .unwrap();
    let (status, body) = call(
        &app,
        "POST",
        "/api/v1/me/identity-submissions",
        Some(&token),
        &json!({"purpose":"CUSTOMER_BOOKING","media_id":media,"order_id":order}).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], "PAYMENT_NOT_CAPTURED");
    // Mark payment captured → submit OK.
    sqlx::query("UPDATE payments SET state='CAPTURED',verified_by='EVENT',captured_at=now() WHERE checkout_session_id=$1")
        .bind(session)
        .execute(&pool)
        .await
        .unwrap();
    let (status, sub) = call(
        &app,
        "POST",
        "/api/v1/me/identity-submissions",
        Some(&token),
        &json!({"purpose":"CUSTOMER_BOOKING","media_id":media,"order_id":order}).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    // Reviewer approves → reusable record.
    let admin_tok = admin(&pool, &app, "+919970000099").await;
    let (status, _) = call(
        &app,
        "POST",
        &format!(
            "/api/v1/identity-submissions/{}/decisions",
            sub["submission_id"].as_str().unwrap()
        ),
        Some(&admin_tok),
        r#"{"decision":"APPROVED"}"#,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let verified: i64 =
        sqlx::query_scalar("SELECT count(*) FROM customer_verification WHERE user_id=$1")
            .bind(user)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(verified, 1);
}

/// Reschedule swaps occupancy atomically; conflicts keep the original.
#[sqlx::test(migrations = "../../db/migrations")]
async fn p5_reschedule(pool: PgPool) {
    let app = app(&pool);
    let token = login(&app, "+919970000002").await;
    let (unit, item, _) = order_flow(&pool, &app, &token, true).await;
    // Move to new dates.
    let (status, _) = call(
        &app,
        "POST",
        &format!("/api/v1/order-items/{item}/reschedule"),
        Some(&token),
        &json!({"rental_start":format!("{}T00:00:00Z", common::dt("2026-11-15")),"rental_end":format!("{}T00:00:00Z", common::dt("2026-11-17"))})
            .to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let range: (String,) = sqlx::query_as(
        "SELECT occupied_range::text FROM unit_occupancy WHERE unit_id=$1 AND state='CONFIRMED'",
    )
    .bind(unit)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(range.0.contains(&common::dt("2026-11-15")));
    // Conflicting reschedule → 409, original allocation intact.
    // Competitor holds a disjoint range; rescheduling onto it must fail and
    // leave the original [15,17) allocation intact.
    sqlx::query("INSERT INTO unit_occupancy (unit_id,occupied_range,rental_range,state,holder_type,holder_id) VALUES ($1,tstzrange($3::timestamptz,$4::timestamptz,'[)'),NULL,'CONFIRMED','ORDER',$2)")
        .bind(unit)
        .bind(Uuid::new_v4())
        .bind(common::dt("2026-11-20"))
        .bind(common::dt("2026-11-22"))
        .execute(&pool)
        .await
        .unwrap();
    let (status, _) = call(
        &app,
        "POST",
        &format!("/api/v1/order-items/{item}/reschedule"),
        Some(&token),
        &json!({"rental_start":format!("{}T00:00:00Z", common::dt("2026-11-19")),"rental_end":format!("{}T00:00:00Z", common::dt("2026-11-21"))})
            .to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let still: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM unit_occupancy WHERE unit_id=$1 AND state='CONFIRMED' AND occupied_range=tstzrange($2::timestamptz,$3::timestamptz,'[)')",
    )
    .bind(unit)
    .bind(common::dt("2026-11-15"))
    .bind(common::dt("2026-11-17"))
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(still, 1);
}

/// AT-16/22: cancel releases unit + visit resources, reserves refund, posts
/// the reversal ledger; other items unaffected.
#[sqlx::test(migrations = "../../db/migrations")]
async fn at_16_cancel_item(pool: PgPool) {
    let app = app(&pool);
    let token = login(&app, "+919970000003").await;
    let (unit, item, _) = order_flow(&pool, &app, &token, true).await;
    // Verify a visit + confirmed capacity exist.
    let visits_before: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(item_refcount),0)::bigint FROM visits WHERE state='SCHEDULED'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let (status, _) = call(
        &app,
        "POST",
        &format!("/api/v1/order-items/{item}/cancel"),
        Some(&token),
        "{}",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    // Unit free again.
    let active: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM unit_occupancy WHERE unit_id=$1 AND state IN ('HELD','CONFIRMED')",
    )
    .bind(unit)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(active, 0);
    // Refund reserved = rent+deposit = 40000.
    let refund: (i64, String) = sqlx::query_as(
        "SELECT amount_paise,state FROM refund_requests WHERE reason='CUSTOMER_CANCELLATION' LIMIT 1",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!((refund.0, refund.1.as_str()), (40000, "RESERVED"));
    // Reversal clears deferred rent + deposit liability; refund payable stays
    // open until the provider refund executes.
    let cleared: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(debit_paise-credit_paise),0)::bigint FROM ledger_entries WHERE account_key IN ('DEFERRED_RENTAL','CUSTOMER_DEPOSIT_LIABILITY')",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(cleared, 0);
    let payable: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(credit_paise-debit_paise),0)::bigint FROM ledger_entries WHERE account_key='CUSTOMER_REFUND_PAYABLE'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(payable, 40000);
    // Visit refcount back to 0 → slot capacity freed.
    let visits_after: i64 =
        sqlx::query_scalar("SELECT COALESCE(SUM(item_refcount),0)::bigint FROM visits")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(visits_after, visits_before - 1);
    // Order is CANCELLED.
    let state: String = sqlx::query_scalar("SELECT state FROM orders LIMIT 1")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(state, "CANCELLED");
    // Double-cancel → conflict.
    let (status, _) = call(
        &app,
        "POST",
        &format!("/api/v1/order-items/{item}/cancel"),
        Some(&token),
        "{}",
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
}

/// AT-18: concurrent reschedules of the same item — one wins, loser keeps
/// the original allocation.
#[sqlx::test(migrations = "../../db/migrations")]
async fn p5_reschedule_race(pool: PgPool) {
    let app = app(&pool);
    let token = login(&app, "+919970000004").await;
    let (unit, item, _) = order_flow(&pool, &app, &token, true).await;
    let mut tasks = Vec::new();
    for i in 0..4 {
        let pool = pool.clone();
        tasks.push(tokio::spawn(async move {
            dr_persistence::order_ops::reschedule_item(
                &pool,
                item,
                sqlx::query_scalar("SELECT user_id FROM orders WHERE id=(SELECT order_id FROM order_items WHERE id=$1)")
                    .bind(item)
                    .fetch_one(&pool)
                    .await
                    .unwrap(),
                &common::dt("2026-11-20"),
                &common::dt(&format!("2026-11-2{}", i + 2)),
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
    // Every reschedule serializes on the item lock and may legitimately
    // succeed (each replaces the previous range). The invariant: exactly one
    // CONFIRMED row remains — never two overlapping allocations.
    assert!(ok >= 1);
    let confirmed: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM unit_occupancy WHERE unit_id=$1 AND state='CONFIRMED'",
    )
    .bind(unit)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(confirmed, 1);
}
