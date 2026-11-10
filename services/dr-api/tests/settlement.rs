#![cfg(feature = "db-tests")]
mod common;
use common::captured_order;

use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use dr_api::{AppState, router};
use serde_json::{Value, json};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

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

/// Seed a RETURNED order item with rent=20000 deposit=10000 share=6000bps.
async fn seed_item(pool: &PgPool) -> (Uuid, Uuid) {
    let owner: Uuid = sqlx::query_scalar(
        "INSERT INTO users (mobile) VALUES (concat('+9144', floor(random()*1e9)::bigint)) RETURNING id",
    )
    .fetch_one(pool)
    .await
    .unwrap();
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
    sqlx::query(
        "INSERT INTO listing_terms (listing_id,rent_paise,deposit_paise,owner_share_bps,agreement_id) VALUES ($1,10000,10000,6000,(SELECT id FROM agreement_versions LIMIT 1))",
    )
    .bind(listing)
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
        "INSERT INTO garment_units (variant_id,serial) VALUES ($1,$2) RETURNING id",
    )
    .bind(variant)
    .bind(Uuid::new_v4().to_string())
    .fetch_one(pool)
    .await
    .unwrap();
    let customer: Uuid = sqlx::query_scalar(
        "INSERT INTO users (mobile) VALUES (concat('+9155', floor(random()*1e9)::bigint)) RETURNING id",
    )
    .fetch_one(pool)
    .await
    .unwrap();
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
        "INSERT INTO orders (order_ref,user_id,checkout_session_id) VALUES ($1,$2,$3) RETURNING id",
    )
    .bind(Uuid::new_v4().to_string())
    .bind(customer)
    .bind(session)
    .fetch_one(pool)
    .await
    .unwrap();
    let item: Uuid = sqlx::query_scalar(
        "INSERT INTO order_items (order_id,unit_id,rental_range,occupied_range,rent_paise,deposit_paise,state) VALUES ($1,$2,tstzrange('2026-11-10','2026-11-12','[)'),tstzrange('2026-11-10','2026-11-12','[)'),20000,10000,'RETURNED') RETURNING id",
    )
    .bind(order)
    .bind(unit)
    .fetch_one(pool)
    .await
    .unwrap();
    (item, unit)
}

/// Inspection → settlement → payout: balanced ledger, correct shares, caps
/// enforced (BR-51, AT-29/30).
#[sqlx::test(migrations = "../../db/migrations")]
async fn at_30_settlement_flow(pool: PgPool) {
    let app = app(&pool);
    let admin_tok = admin(&pool, &app, "+919990000001").await;
    let (item, _) = seed_item(&pool).await;
    // Inspection: CLEAN with one 3000 repair deduction (deposit=10000).
    let (status, ins) = call(
        &app,
        "POST",
        &format!("/api/v1/order-items/{item}/inspections"),
        Some(&admin_tok),
        &json!({"outcome":"DAMAGED","evidence":[],"deductions":[{"component":"REPAIR","paise":3000}]}).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(ins["inspection_id"].is_string());
    // Settlement.
    let (status, set) = call(
        &app,
        "POST",
        &format!("/api/v1/order-items/{item}/settlement"),
        Some(&admin_tok),
        "{}",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let settlement = set["settlement_id"].as_str().unwrap().to_owned();
    // owner_share = 20000*0.6 = 12000; company = 8000; deposit return = 7000.
    let row: (i64, i64, i64, i64) = sqlx::query_as(
        "SELECT owner_share_paise,company_share_paise,deductions_paise,owner_payable_paise FROM settlements WHERE id=$1::uuid",
    )
    .bind(&settlement)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(row, (12000, 8000, 3000, 12000));
    // Ledger: deferred rent cleared; owner payable + company revenue credited;
    // deposit liability cleared to refund payable + cancellation fee.
    async fn check(pool: &PgPool, account: &str) -> i64 {
        sqlx::query_scalar::<_, i64>(
            "SELECT COALESCE(SUM(credit_paise-debit_paise),0)::bigint FROM ledger_entries WHERE account_key=$1",
        )
        .bind(account)
        .fetch_one(pool)
        .await
        .unwrap()
    }
    assert_eq!(check(&pool, "DEFERRED_RENTAL").await, -20000);
    assert_eq!(check(&pool, "OWNER_PAYABLE").await, 12000);
    assert_eq!(check(&pool, "COMPANY_RENTAL_REVENUE").await, 8000);
    assert_eq!(check(&pool, "CUSTOMER_DEPOSIT_LIABILITY").await, -10000);
    assert_eq!(check(&pool, "CUSTOMER_REFUND_PAYABLE").await, 7000);
    assert_eq!(check(&pool, "CANCELLATION_FEE").await, 3000);
    // Payout cap: reserve ≤ owner_payable.
    let (status, _) = call(
        &app,
        "POST",
        &format!("/api/v1/settlements/{settlement}/payouts"),
        Some(&admin_tok),
        &json!({"amount_paise":12000,"business_ref":"payout-1"}).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, body) = call(
        &app,
        "POST",
        &format!("/api/v1/settlements/{settlement}/payouts"),
        Some(&admin_tok),
        &json!({"amount_paise":1,"business_ref":"payout-2"}).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], "PAYOUT_CAP_EXCEEDED");
}

/// Deductions can't exceed the funded deposit allocation (docs/10 9.4).
#[sqlx::test(migrations = "../../db/migrations")]
async fn p7_deduction_cap(pool: PgPool) {
    let app = app(&pool);
    let admin_tok = admin(&pool, &app, "+919990000002").await;
    let (item, _) = seed_item(&pool).await;
    let (status, body) = call(
        &app,
        "POST",
        &format!("/api/v1/order-items/{item}/inspections"),
        Some(&admin_tok),
        &json!({"outcome":"DAMAGED","evidence":[],"deductions":[{"component":"REPAIR","paise":15000}]}).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], "DEDUCTION_EXCEEDS_DEPOSIT");
}

/// AT-47: duplicate/concurrent Admin settlement approval — exactly one
/// settlement + one ledger, retry is a no-op, unauthorized is rejected.
#[sqlx::test(migrations = "../../db/migrations")]
async fn at_47_duplicate_settlement_single_version(pool: PgPool) {
    let app = app(&pool);
    let admin_tok = admin(&pool, &app, "+919990000099").await;
    let (item, _) = seed_item(&pool).await;
    // Inspection transitions the item toward settlement eligibility.
    let (st, _) = call(
        &app,
        "POST",
        &format!("/api/v1/order-items/{item}/inspections"),
        Some(&admin_tok),
        &json!({"outcome":"DAMAGED","evidence":[],"deductions":[{"component":"REPAIR","paise":1000}]}).to_string(),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "inspection required before settlement");
    // Unauthorized (customer) settlement request is rejected.
    let customer_tok = common::login_token(&app, &pool, "+919990000007").await;
    let (unst, _) = call(
        &app,
        "POST",
        &format!("/api/v1/order-items/{item}/settlement"),
        Some(&customer_tok),
        "{}",
    )
    .await;
    assert_ne!(unst, StatusCode::OK, "customer cannot approve settlement");
    // First Admin settlement succeeds.
    let (s1, _) = call(
        &app,
        "POST",
        &format!("/api/v1/order-items/{item}/settlement"),
        Some(&admin_tok),
        "{}",
    )
    .await;
    assert_eq!(s1, StatusCode::OK, "first settlement approval");
    // Duplicate Admin request must not create a second settlement/ledger.
    let before: i64 = sqlx::query_scalar("SELECT count(*) FROM settlements WHERE order_item_id=$1")
        .bind(item)
        .fetch_one(&pool)
        .await
        .unwrap();
    let led_before: i64 =
        sqlx::query_scalar("SELECT count(*) FROM ledger_transactions WHERE business_ref=$1")
            .bind(format!("settle:{item}"))
            .fetch_one(&pool)
            .await
            .unwrap();
    let (s2, _) = call(
        &app,
        "POST",
        &format!("/api/v1/order-items/{item}/settlement"),
        Some(&admin_tok),
        "{}",
    )
    .await;
    let _ = s2; // idempotent or clean rejection — either is correct
    let after: i64 = sqlx::query_scalar("SELECT count(*) FROM settlements WHERE order_item_id=$1")
        .bind(item)
        .fetch_one(&pool)
        .await
        .unwrap();
    let led_after: i64 =
        sqlx::query_scalar("SELECT count(*) FROM ledger_transactions WHERE business_ref=$1")
            .bind(format!("settle:{item}"))
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(after, before, "duplicate settlement must not add a version");
    assert_eq!(
        led_after, led_before,
        "duplicate settlement must not add ledger"
    );
    assert_eq!(after, 1, "exactly one settlement version");
    assert_eq!(led_after, 1, "exactly one settlement ledger txn");
}

#[sqlx::test(migrations = "../../db/migrations")]
async fn at_33_damage_plus_late_settlement_debit(pool: PgPool) {
    let app = app(&pool);
    let admin_tok = admin(&pool, &app, "+919990000033").await;
    let (item, _) = seed_item(&pool).await;
    // DAMAGED inspection with repair + late-fee deductions (deposit=10000).
    let (status, ins) = call(
        &app,
        "POST",
        &format!("/api/v1/order-items/{item}/inspections"),
        Some(&admin_tok),
        &json!({"outcome":"DAMAGED","evidence":[],"deductions":[{"component":"REPAIR","paise":3000},{"component":"LATE_FEE","paise":1500}]}).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(ins["inspection_id"].is_string());
    let (status, set) = call(
        &app,
        "POST",
        &format!("/api/v1/order-items/{item}/settlement"),
        Some(&admin_tok),
        "{}",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let settlement = set["settlement_id"].as_str().unwrap().to_owned();
    // Both deductions debit the deposit: return = 10000-4500 = 5500.
    let row: (i64, i64, i64) = sqlx::query_as(
        "SELECT deductions_paise,owner_payable_paise,owner_share_paise FROM settlements WHERE id=$1::uuid",
    )
    .bind(&settlement)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        row,
        (4500, 12000, 12000),
        "damage+late debit without touching owner share"
    );
    let fee: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(credit_paise),0)::bigint FROM ledger_entries WHERE account_key='CANCELLATION_FEE'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(fee, 4500);
    let refund: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(credit_paise),0)::bigint FROM ledger_entries WHERE account_key='CUSTOMER_REFUND_PAYABLE'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(refund, 5500);
}

#[sqlx::test(migrations = "../../db/migrations")]
async fn at_39_lost_clothing_liability_capped_at_deposit(pool: PgPool) {
    let app = app(&pool);
    let admin_tok = admin(&pool, &app, "+919990000039").await;
    let (item, _) = seed_item(&pool).await;
    // NOT_RETURNED inspection: full-deposit NON_RETURN deduction is the max.
    let (status, _) = call(
        &app,
        "POST",
        &format!("/api/v1/order-items/{item}/inspections"),
        Some(&admin_tok),
        &json!({"outcome":"NOT_RETURNED","evidence":[],"deductions":[{"component":"NON_RETURN","paise":10000}]}).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    // Above-deposit deduction is capped/rejected.
    let (item2, _) = seed_item(&pool).await;
    let (status, _) = call(
        &app,
        "POST",
        &format!("/api/v1/order-items/{item2}/inspections"),
        Some(&admin_tok),
        &json!({"outcome":"NOT_RETURNED","evidence":[],"deductions":[{"component":"NON_RETURN","paise":15000}]}).to_string(),
    )
    .await;
    assert!(
        matches!(
            status,
            StatusCode::CONFLICT | StatusCode::UNPROCESSABLE_ENTITY
        ),
        "deduction above deposit must be capped, got {status}"
    );
}

#[sqlx::test(migrations = "../../db/migrations")]
async fn at_35_customer_returns_one_item_early(pool: PgPool) {
    let app = app(&pool);
    let admin_tok = admin(&pool, &app, "+919990000035").await;
    let (_, items, _) = captured_order(&pool, 2).await;
    let (i1, i2) = (items[0], items[1]);
    // Items start CONFIRMED → inspect item1 as RETURNED-clean, settle it.
    let (status, _) = call(
        &app,
        "POST",
        &format!("/api/v1/order-items/{i1}/inspections"),
        Some(&admin_tok),
        &json!({"outcome":"CLEAN","evidence":[],"deductions":[]}).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let s1: String = sqlx::query_scalar("SELECT state FROM order_items WHERE id=$1")
        .bind(i1)
        .fetch_one(&pool)
        .await
        .unwrap();
    let s2: String = sqlx::query_scalar("SELECT state FROM order_items WHERE id=$1")
        .bind(i2)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(s1, "SETTLED", "returned item settles independently");
    assert_eq!(s2, "CONFIRMED", "unreturned item unaffected");
}
