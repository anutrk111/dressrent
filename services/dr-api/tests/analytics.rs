#![cfg(feature = "db-tests")]
//! Admin analytics endpoints: exact metric math, IST windowing, city
//! attribution, compare windows, authorization and validation.
mod common;
use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use common::{captured_order, dt, evidence, item, paid_session};
use dr_api::{AppState, router};
use dr_persistence::{checkout, identity};
use serde_json::{Value, json};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

fn app(pool: &PgPool) -> axum::Router {
    router(AppState::for_tests(pool.clone()))
}

const PW: &str = "Correct-Horse-9";

async fn req(app: &axum::Router, uri: &str, token: Option<&str>) -> (StatusCode, Value) {
    let mut r = Request::builder().method("GET").uri(uri);
    if let Some(t) = token {
        r = r.header("authorization", format!("Bearer {t}"));
    }
    let resp = app
        .clone()
        .oneshot(r.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let s = resp.status();
    let b = axum::body::to_bytes(resp.into_body(), 1 << 20)
        .await
        .unwrap();
    (s, serde_json::from_slice(&b).unwrap_or(json!({})))
}

async fn admin_token(app: &axum::Router, pool: &PgPool, mobile: &str, login: &str) -> String {
    let id: Uuid = sqlx::query_scalar("INSERT INTO users (mobile) VALUES ($1) RETURNING id")
        .bind(mobile)
        .fetch_one(pool)
        .await
        .unwrap();
    sqlx::query("UPDATE users SET is_admin=true WHERE id=$1")
        .bind(id)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO role_bindings (user_id,role_key) VALUES ($1,'ADMIN')")
        .bind(id)
        .execute(pool)
        .await
        .unwrap();
    identity::set_credentials(pool, id, login, PW)
        .await
        .unwrap();
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/password-login")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({"login_id":login,"password":PW}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let b: Value = serde_json::from_slice(
        &axum::body::to_bytes(resp.into_body(), 1 << 20)
            .await
            .unwrap(),
    )
    .unwrap();
    b["access_token"].as_str().unwrap().to_owned()
}

/// Staff account with a plain role binding; OTP-login token.
async fn staff_token(
    app: &axum::Router,
    pool: &PgPool,
    mobile: &str,
    role: &str,
    city: Option<Uuid>,
) -> String {
    let id: Uuid = sqlx::query_scalar("INSERT INTO users (mobile) VALUES ($1) RETURNING id")
        .bind(mobile)
        .fetch_one(pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO role_bindings (user_id,role_key,city_id) VALUES ($1,$2,$3)")
        .bind(id)
        .bind(role)
        .bind(city)
        .execute(pool)
        .await
        .unwrap();
    common::login_token(app, pool, mobile).await
}

/// 1-order fixture in `city` (None → unassigned). Returns (order, payment, amount).
async fn city_order(pool: &PgPool, city: Option<Uuid>) -> (Uuid, Uuid, i64) {
    let who = common::user(pool).await;
    let u = common::unit(pool).await;
    let slot = if let Some(c) = city {
        Some(common::slot_with_city(pool, c, "DELIVERY", 2).await)
    } else {
        None
    };
    let it = item(
        u,
        &dt("2026-11-10"),
        &dt("2026-11-12"),
        slot.map(|s| (s, "dv1")),
        None,
    );
    let (session, payment, amount) = paid_session(pool, who, &[it]).await;
    checkout::process_capture(pool, &evidence(session, amount))
        .await
        .unwrap();
    let order: Uuid = sqlx::query_scalar("SELECT order_id FROM payments WHERE id=$1")
        .bind(payment)
        .fetch_one(pool)
        .await
        .unwrap();
    (order, payment, amount)
}

/// Inclusive window params covering "now" and a couple of days back.
fn range() -> (String, String) {
    (dt("2026-11-01"), dt("2026-11-15"))
}

#[sqlx::test(migrations = "../../db/migrations")]
async fn overview_exact_numbers(pool: PgPool) {
    let app = app(&pool);
    let t = admin_token(&app, &pool, "+919880000001", "ana.admin").await;
    let (_o, payment, amt) = city_order(&pool, None).await;
    sqlx::query(
        "INSERT INTO refund_requests (business_ref,payment_id,amount_paise,reason,state) VALUES ($1,$2,5000,'test','COMPLETED')",
    )
    .bind(Uuid::new_v4().to_string())
    .bind(payment)
    .execute(&pool)
    .await
    .unwrap();
    let (f, to) = range();
    let (s, b) = req(
        &app,
        &format!("/api/v1/admin/analytics/overview?from={f}&to={to}"),
        Some(&t),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{b}");
    let cur = &b["current"];
    let expected_orders: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM orders WHERE created_at >= CURRENT_DATE - interval '14 days'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(cur["bookings"], expected_orders);
    let (cap_sum, cap_n): (i64, i64) = sqlx::query_as(
        "SELECT COALESCE(sum(amount_paise),0)::bigint, count(*) FROM payments WHERE state IN ('CAPTURED','REFUND_PENDING','REFUNDED') AND verified_by IS NOT NULL AND captured_at >= CURRENT_DATE - interval '14 days'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let ref_sum: i64 = sqlx::query_scalar(
        "SELECT COALESCE(sum(amount_paise),0)::bigint FROM refund_requests WHERE state='COMPLETED' AND created_at >= CURRENT_DATE - interval '14 days'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(cur["captured"], cap_sum);
    assert!(cap_sum >= amt);
    assert_eq!(cur["refunded"], ref_sum);
    assert_eq!(cur["net"], cap_sum - ref_sum);
    assert_eq!(cur["aov"], cap_sum / cap_n);
    assert_eq!(b["money_visible"], true);
    assert_eq!(b["window"]["bucket"], "day");
}

#[sqlx::test(migrations = "../../db/migrations")]
async fn ist_boundary_and_to_inclusive(pool: PgPool) {
    let app = app(&pool);
    let t = admin_token(&app, &pool, "+919880000002", "ana.admin2").await;
    let (_o, payment, amt) = city_order(&pool, None).await;
    let d = dt("2026-11-12");
    // Captured at 23:30 IST on D → belongs to D, not D+1.
    sqlx::query(
        "UPDATE payments SET captured_at = (($1::date + time '23:30')::timestamp - interval '5:30 hours')::timestamptz WHERE id=$2",
    )
    .bind(&d)
    .bind(payment)
    .execute(&pool)
    .await
    .unwrap();
    let (s, b) = req(
        &app,
        &format!("/api/v1/admin/analytics/overview?from={d}&to={d}"),
        Some(&t),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(b["current"]["captured"], amt, "23:30 IST belongs to day D");
    let (s, b) = req(
        &app,
        &format!("/api/v1/admin/analytics/overview?from={d}&to={d}"),
        Some(&t),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{b}");
    // A day after D must NOT include it (to is inclusive of D only).
    let next = sqlx::query_scalar::<_, String>("SELECT to_char($1::date + 1,'YYYY-MM-DD')")
        .bind(&d)
        .fetch_one(&pool)
        .await
        .unwrap();
    let (_s, b) = req(
        &app,
        &format!("/api/v1/admin/analytics/overview?from={next}&to={next}"),
        Some(&t),
    )
    .await;
    assert_eq!(b["current"]["captured"], 0);
}

#[sqlx::test(migrations = "../../db/migrations")]
async fn city_partition(pool: PgPool) {
    let app = app(&pool);
    let t = admin_token(&app, &pool, "+919880000003", "ana.admin3").await;
    let city_a: Uuid = sqlx::query_scalar(
        "INSERT INTO cities (name,timezone,active) VALUES ('Analyticsburg','Asia/Kolkata',true) RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let (_oa, _pa, amt_a) = city_order(&pool, Some(city_a)).await;
    let (_ou, _pu, amt_u) = city_order(&pool, None).await;
    let (f, to) = range();
    let (s, b) = req(
        &app,
        &format!("/api/v1/admin/analytics/overview?from={f}&to={to}&city={city_a}"),
        Some(&t),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(b["current"]["captured"], amt_a);
    assert_eq!(b["current"]["items"], 1);
    let (_s, b) = req(
        &app,
        &format!("/api/v1/admin/analytics/overview?from={f}&to={to}&city=unassigned"),
        Some(&t),
    )
    .await;
    // Unassigned catches every order without a delivery visit.
    let unassigned_items: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM order_items oi JOIN orders o ON o.id=oi.order_id WHERE oi.delivery_visit_id IS NULL AND o.created_at >= CURRENT_DATE - interval '14 days'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(b["current"]["items"], unassigned_items);
    assert!(b["current"]["captured"].as_i64().unwrap() >= amt_u);
    let (_s, b) = req(
        &app,
        &format!("/api/v1/admin/analytics/overview?from={f}&to={to}"),
        Some(&t),
    )
    .await;
    // All = city + unassigned + every other city together (>= both).
    assert!(b["current"]["captured"].as_i64().unwrap() >= amt_a);
}

#[sqlx::test(migrations = "../../db/migrations")]
async fn compare_returns_previous_window(pool: PgPool) {
    let app = app(&pool);
    let t = admin_token(&app, &pool, "+919880000004", "ana.admin4").await;
    let (order, _p, amt) = city_order(&pool, None).await;
    // Push this order's timestamps into the previous window.
    sqlx::query("UPDATE orders SET created_at = created_at - interval '15 days' WHERE id=$1")
        .bind(order)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE payments SET created_at = created_at - interval '15 days', captured_at = captured_at - interval '15 days' WHERE order_id=$1")
        .bind(order)
        .execute(&pool)
        .await
        .unwrap();
    let (f, to) = range();
    let (s, b) = req(
        &app,
        &format!("/api/v1/admin/analytics/overview?from={f}&to={to}&compare=true"),
        Some(&t),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{b}");
    let prev_cap: i64 = sqlx::query_scalar(
        "SELECT COALESCE(sum(amount_paise),0)::bigint FROM payments WHERE state IN ('CAPTURED','REFUND_PENDING','REFUNDED') AND verified_by IS NOT NULL AND captured_at >= (CURRENT_DATE - interval '29 days') AND captured_at < (CURRENT_DATE - interval '14 days')",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(b["previous"]["captured"].as_i64().unwrap() >= amt);
    assert!(b["previous"]["bookings"].as_i64().unwrap() >= 1);
    let _ = prev_cap;
    // Current window should not contain the moved order.
    let (s2, b2) = req(
        &app,
        &format!("/api/v1/admin/analytics/overview?from={f}&to={to}"),
        Some(&t),
    )
    .await;
    assert_eq!(s2, StatusCode::OK, "{b2}");
    assert_eq!(b2["current"]["captured"], 0);
}

#[sqlx::test(migrations = "../../db/migrations")]
async fn revenue_split_and_void_excluded(pool: PgPool) {
    let app = app(&pool);
    let t = admin_token(&app, &pool, "+919880000005", "ana.admin5").await;
    let (_o, payment, _amt) = city_order(&pool, None).await;
    let owner: Uuid = sqlx::query_scalar(
        "INSERT INTO partner_profiles (type,display_name) VALUES ('COMPANY','AnaCo') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let item_id: Uuid = sqlx::query_scalar("SELECT order_item_id FROM payment_allocations WHERE payment_id=$1 AND component='RENT' LIMIT 1")
        .bind(payment)
        .fetch_one(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO settlements (order_item_id,owner_id,owner_share_paise,company_share_paise,owner_payable_paise) VALUES ($1,$2,6000,4000,6000)")
        .bind(item_id)
        .bind(owner)
        .execute(&pool)
        .await
        .unwrap();
    let void_item = {
        let (_o2, p2, _a2) = city_order(&pool, None).await;
        sqlx::query_scalar::<_, Uuid>("SELECT order_item_id FROM payment_allocations WHERE payment_id=$1 AND component='RENT' LIMIT 1")
            .bind(p2)
            .fetch_one(&pool)
            .await
            .unwrap()
    };
    sqlx::query("INSERT INTO settlements (order_item_id,owner_id,owner_share_paise,company_share_paise,owner_payable_paise,state) VALUES ($1,$2,99999,99999,99999,'VOID')")
        .bind(void_item)
        .bind(owner)
        .execute(&pool)
        .await
        .unwrap();
    let settle_id: Uuid =
        sqlx::query_scalar("SELECT id FROM settlements WHERE state='OPEN' LIMIT 1")
            .fetch_one(&pool)
            .await
            .unwrap();
    sqlx::query("INSERT INTO payouts (business_ref,owner_id,settlement_id,amount_paise,state) VALUES ($1,$2,$3,3000,'COMPLETED')")
        .bind(Uuid::new_v4().to_string())
        .bind(owner)
        .bind(settle_id)
        .execute(&pool)
        .await
        .unwrap();
    let (f, to) = range();
    let (s, b) = req(
        &app,
        &format!("/api/v1/admin/analytics/revenue?from={f}&to={to}"),
        Some(&t),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{b}");
    let tot = &b["current"]["totals"];
    let rent: i64 = sqlx::query_scalar(
        "SELECT COALESCE(sum(allocated_paise),0)::bigint FROM payment_allocations pa JOIN payments p ON p.id=pa.payment_id WHERE pa.component='RENT' AND p.captured_at >= CURRENT_DATE - interval '14 days'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(tot["rent"], rent);
    let company_sum: i64 = sqlx::query_scalar(
        "SELECT COALESCE(sum(company_share_paise),0)::bigint FROM settlements WHERE state<>'VOID' AND created_at >= CURRENT_DATE - interval '14 days'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let payout_sum: i64 = sqlx::query_scalar(
        "SELECT COALESCE(sum(amount_paise),0)::bigint FROM payouts WHERE state='COMPLETED' AND created_at >= CURRENT_DATE - interval '14 days'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(tot["company_revenue"], company_sum);
    assert!(company_sum >= 4000);
    assert_eq!(tot["payouts"], payout_sum);
    assert_eq!(
        tot["net"],
        tot["captured"].as_i64().unwrap() - tot["refunded"].as_i64().unwrap()
    );
    // Zero-filled series has one label per bucket.
    assert!(b["current"]["series"].as_array().unwrap().len() >= 14);
}

#[sqlx::test(migrations = "../../db/migrations")]
async fn bookings_lead_and_cancellation(pool: PgPool) {
    let app = app(&pool);
    let t = admin_token(&app, &pool, "+919880000006", "ana.admin6").await;
    let (payment, items, _amt) = captured_order(&pool, 2).await;
    let _ = payment;
    sqlx::query("INSERT INTO cancellations (order_item_id,requested_by) VALUES ($1,(SELECT id FROM users LIMIT 1))")
        .bind(items[0])
        .execute(&pool)
        .await
        .unwrap();
    let (f, to) = range();
    let (s, b) = req(
        &app,
        &format!("/api/v1/admin/analytics/bookings?from={f}&to={to}"),
        Some(&t),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{b}");
    let cur = &b["current"];
    assert!(cur["totals"]["bookings"].as_i64().unwrap() >= 1);
    assert!(cur["totals"]["cancellations"].as_i64().unwrap() >= 1);
    assert!(cur["avg_lead_days"].as_f64().unwrap() > 0.0);
    assert_eq!(cur["avg_rental_days"].as_f64().unwrap() % 1.0, 0.0);
    assert!(!cur["by_state"].as_array().unwrap().is_empty());
    assert!(!cur["by_category"].as_array().unwrap().is_empty());
}

#[sqlx::test(migrations = "../../db/migrations")]
async fn inventory_utilization_and_mix(pool: PgPool) {
    let app = app(&pool);
    let t = admin_token(&app, &pool, "+919880000007", "ana.admin7").await;
    let (_p, items, _amt) = captured_order(&pool, 1).await;
    let _ = items;
    let (f, to) = range();
    let (s, b) = req(
        &app,
        &format!("/api/v1/admin/analytics/inventory?from={f}&to={to}"),
        Some(&t),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{b}");
    let cur = &b["current"];
    assert!(cur["utilization_pct"].as_f64().unwrap() >= 0.0);
    assert!(!cur["readiness_mix"].as_array().unwrap().is_empty());
    assert!(!cur["custody_mix"].as_array().unwrap().is_empty());
    assert!(!cur["top_listings"].as_array().unwrap().is_empty());
    // idle_listings present (seeded units are bookable but only some are ordered).
    let _ = cur["idle_listings"].as_array().unwrap();
}

#[sqlx::test(migrations = "../../db/migrations")]
async fn funnel_stages_and_hold_expiry(pool: PgPool) {
    let app = app(&pool);
    let t = admin_token(&app, &pool, "+919880000008", "ana.admin8").await;
    let (_o, _p, _amt) = city_order(&pool, None).await;
    // One expired hold.
    let who = common::user(&pool).await;
    let u = common::unit(&pool).await;
    let it = item(u, &dt("2026-11-10"), &dt("2026-11-12"), None, None);
    let sess = common::checkout_for(&pool, who, &[it]).await.unwrap();
    sqlx::query("UPDATE checkout_sessions SET state='EXPIRED' WHERE id=$1")
        .bind(sess)
        .execute(&pool)
        .await
        .unwrap();
    let (f, to) = range();
    let (s, b) = req(
        &app,
        &format!("/api/v1/admin/analytics/funnel?from={f}&to={to}"),
        Some(&t),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{b}");
    let stages = b["current"]["stages"].as_array().unwrap();
    assert_eq!(stages.len(), 5);
    assert!(stages[0]["count"].as_i64().unwrap() >= stages[4]["count"].as_i64().unwrap());
    assert!(b["current"]["hold_expiry_rate"].as_f64().unwrap() > 0.0);
}

#[sqlx::test(migrations = "../../db/migrations")]
async fn partners_gmv_and_type_filter(pool: PgPool) {
    let app = app(&pool);
    let t = admin_token(&app, &pool, "+919880000009", "ana.admin9").await;
    let (_p, _items, _amt) = captured_order(&pool, 1).await;
    let (f, to) = range();
    let (s, b) = req(
        &app,
        &format!("/api/v1/admin/analytics/partners?from={f}&to={to}"),
        Some(&t),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{b}");
    let rows = b["current"].as_array().unwrap();
    assert!(!rows.is_empty());
    assert!(rows[0]["rent_gmv"].as_i64().unwrap_or(0) >= 0);
    let (s, b) = req(
        &app,
        &format!("/api/v1/admin/analytics/partners?from={f}&to={to}&partner_type=COMPANY"),
        Some(&t),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{b}");
    for r in b["current"].as_array().unwrap() {
        assert_eq!(r["kind"], "COMPANY");
    }
}

#[sqlx::test(migrations = "../../db/migrations")]
async fn authorization_matrix(pool: PgPool) {
    let app = app(&pool);
    let admin = admin_token(&app, &pool, "+919880000010", "ana.admin10").await;
    let (f, to) = range();
    // Anonymous → 401.
    let (s, _) = req(
        &app,
        &format!("/api/v1/admin/analytics/overview?from={f}&to={to}"),
        None,
    )
    .await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    // Customer → 403.
    let cust = common::login_token(&app, &pool, "+919880000011").await;
    let (s, _) = req(
        &app,
        &format!("/api/v1/admin/analytics/overview?from={f}&to={to}"),
        Some(&cust),
    )
    .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    // FIELD_STAFF → 403.
    let fs = staff_token(&app, &pool, "+919880000012", "FIELD_STAFF", None).await;
    let (s, _) = req(
        &app,
        &format!("/api/v1/admin/analytics/overview?from={f}&to={to}"),
        Some(&fs),
    )
    .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    // OPS_MANAGER → 200, money null, /revenue 403.
    let om = staff_token(&app, &pool, "+919880000013", "OPS_MANAGER", None).await;
    let (s, b) = req(
        &app,
        &format!("/api/v1/admin/analytics/overview?from={f}&to={to}"),
        Some(&om),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(b["money_visible"], false);
    assert!(b["current"]["captured"].is_null());
    let (s, _) = req(
        &app,
        &format!("/api/v1/admin/analytics/revenue?from={f}&to={to}"),
        Some(&om),
    )
    .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    // FINANCE → money visible.
    let fin = staff_token(&app, &pool, "+919880000014", "FINANCE", None).await;
    let (s, b) = req(
        &app,
        &format!("/api/v1/admin/analytics/overview?from={f}&to={to}"),
        Some(&fin),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(b["money_visible"], true);
    assert!(!b["current"]["captured"].is_null());
    // City-scoped analytics.view binding must pass matching city.
    sqlx::query("INSERT INTO roles (key,description) VALUES ('T_ANA','t')")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO role_permissions (role_key,permission_key) VALUES ('T_ANA','analytics.view')",
    )
    .execute(&pool)
    .await
    .unwrap();
    let city_a: Uuid = sqlx::query_scalar("SELECT id FROM cities LIMIT 1")
        .fetch_one(&pool)
        .await
        .unwrap();
    let scoped = staff_token(&app, &pool, "+919880000015", "T_ANA", Some(city_a)).await;
    let (s, _) = req(
        &app,
        &format!("/api/v1/admin/analytics/overview?from={f}&to={to}&city={city_a}"),
        Some(&scoped),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    let (s, _) = req(
        &app,
        &format!("/api/v1/admin/analytics/overview?from={f}&to={to}"),
        Some(&scoped),
    )
    .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let _ = admin;
}

#[sqlx::test(migrations = "../../db/migrations")]
async fn validation_errors(pool: PgPool) {
    let app = app(&pool);
    let t = admin_token(&app, &pool, "+919880000016", "ana.admin16").await;
    let (s, b) = req(
        &app,
        "/api/v1/admin/analytics/overview?from=2026-11-10&to=2026-11-01",
        Some(&t),
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{b}");
    assert_eq!(b["code"], "INVALID_RANGE");
    let (s, b) = req(
        &app,
        "/api/v1/admin/analytics/overview?from=2025-01-01&to=2026-02-01",
        Some(&t),
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{b}");
    let (s, b) = req(
        &app,
        "/api/v1/admin/analytics/overview?from=2026-11-01&to=2026-11-10&city=not-a-uuid",
        Some(&t),
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{b}");
    assert_eq!(b["code"], "INVALID_CITY");
    let (s, b) = req(
        &app,
        "/api/v1/admin/analytics/partners?from=2026-11-01&to=2026-11-10&partner_type=BOGUS",
        Some(&t),
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{b}");
    assert_eq!(b["code"], "INVALID_PARTNER_TYPE");
}

#[sqlx::test(migrations = "../../db/migrations")]
async fn zero_data_zero_fills(pool: PgPool) {
    let app = app(&pool);
    let t = admin_token(&app, &pool, "+919880000017", "ana.admin17").await;
    let (s, b) = req(
        &app,
        "/api/v1/admin/analytics/revenue?from=2030-01-01&to=2030-01-31",
        Some(&t),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{b}");
    let series = b["current"]["series"].as_array().unwrap();
    assert_eq!(series.len(), 31);
    assert!(series.iter().all(|p| p["captured"] == 0));
    assert_eq!(b["current"]["totals"]["captured"], 0);
    let (_s, b) = req(
        &app,
        "/api/v1/admin/analytics/overview?from=2030-01-01&to=2030-01-31",
        Some(&t),
    )
    .await;
    assert!(b["current"]["cancellation_rate"].is_null());
    assert!(
        b["current"]["utilization_pct"].is_null()
            || b["current"]["utilization_pct"].as_f64() == Some(0.0)
    );
}
