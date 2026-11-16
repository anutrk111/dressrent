#![cfg(feature = "db-tests")]
//! Admin analytics endpoints: exact metric math, IST windowing, city
//! attribution, compare windows, authorization and validation. Every
//! test runs on a freshly migrated DB — all numbers are literals.
mod common;
use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use chrono::Datelike;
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

/// unit() terms: rent 10000/day, deposit 20000. A 2-day item captures
/// 20000 rent + 20000 deposit = 40000 paise.
const ITEM_RENT: i64 = 20000;
const ITEM_DEPOSIT: i64 = 20000;
const ITEM_TOTAL: i64 = ITEM_RENT + ITEM_DEPOSIT;

/// 1-item order in `city` (None → unassigned). Returns (order, payment, 40000).
async fn city_order(pool: &PgPool, city: Option<Uuid>) -> (Uuid, Uuid, i64) {
    let who = common::user(pool).await;
    let u = common::unit(pool).await;
    let slot = match city {
        Some(c) => Some(common::slot_with_city(pool, c, "DELIVERY", 2).await),
        None => None,
    };
    let it = item(
        u,
        &dt("2026-11-10"),
        &dt("2026-11-12"),
        slot.map(|s| (s, "dv1")),
        None,
    );
    let (session, payment, amount) = paid_session(pool, who, &[it]).await;
    assert_eq!(amount, ITEM_TOTAL);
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

fn range() -> (String, String) {
    (dt("2026-11-01"), dt("2026-11-15"))
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn overview_exact_numbers(pool: PgPool) {
    let app = app(&pool);
    let t = admin_token(&app, &pool, "+919880000001", "ana.admin").await;
    let (_o, payment, amt) = city_order(&pool, None).await;
    sqlx::query("INSERT INTO refund_requests (business_ref,payment_id,amount_paise,reason,state) VALUES ($1,$2,5000,'x','COMPLETED')")
        .bind(Uuid::new_v4().to_string())
        .bind(payment)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO refund_requests (business_ref,payment_id,amount_paise,reason,state) VALUES ($1,$2,7000,'x','RESERVED')")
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
    assert_eq!(cur["bookings"], 1);
    assert_eq!(cur["items"], 1);
    assert_eq!(cur["captured"], amt);
    assert_eq!(cur["refunded"], 5000);
    assert_eq!(cur["refunds_pending_count"], 1);
    assert_eq!(cur["refunds_pending"], 7000);
    assert_eq!(cur["net"], amt - 5000);
    assert_eq!(cur["aov"], amt);
    assert_eq!(cur["company_revenue"], 0);
    assert_eq!(cur["cancellation_rate"], 0.0);
    assert_eq!(b["money_visible"], true);
    assert_eq!(b["window"]["bucket"], "day");
    // Overview utilization equals the inventory report for the same window.
    let (_s, inv) = req(
        &app,
        &format!("/api/v1/admin/analytics/inventory?from={f}&to={to}"),
        Some(&t),
    )
    .await;
    assert_eq!(cur["utilization_pct"], inv["current"]["utilization_pct"]);
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn ist_boundary_and_to_inclusive(pool: PgPool) {
    let app = app(&pool);
    let t = admin_token(&app, &pool, "+919880000002", "ana.admin2").await;
    let (_o, payment, amt) = city_order(&pool, None).await;
    let d = dt("2026-11-12");
    sqlx::query("UPDATE payments SET captured_at = (($1::date + time '23:30')::timestamp - interval '5:30 hours')::timestamptz WHERE id=$2")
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
    assert_eq!(b["current"]["captured"], amt);
    let next: String = sqlx::query_scalar("SELECT to_char($1::date + 1,'YYYY-MM-DD')")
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

#[sqlx::test(migrations = "../../../db/migrations")]
async fn city_partition(pool: PgPool) {
    let app = app(&pool);
    let t = admin_token(&app, &pool, "+919880000003", "ana.admin3").await;
    let city_a: Uuid = sqlx::query_scalar(
        "INSERT INTO cities (name,timezone,active) VALUES ('AnalyticsA','Asia/Kolkata',true) RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let city_b: Uuid = sqlx::query_scalar(
        "INSERT INTO cities (name,timezone,active) VALUES ('AnalyticsB','Asia/Kolkata',true) RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let (_oa, _pa, amt_a) = city_order(&pool, Some(city_a)).await;
    let (_ob, _pb, amt_b) = city_order(&pool, Some(city_b)).await;
    let (_ou, _pu, amt_u) = city_order(&pool, None).await;
    let (f, to) = range();
    for (city, items, cap) in [
        (city_a.to_string(), 1, amt_a),
        (city_b.to_string(), 1, amt_b),
        ("unassigned".into(), 1, amt_u),
    ] {
        let (s, b) = req(
            &app,
            &format!("/api/v1/admin/analytics/overview?from={f}&to={to}&city={city}"),
            Some(&t),
        )
        .await;
        assert_eq!(s, StatusCode::OK, "{b}");
        assert_eq!(b["current"]["items"], items, "city={city}");
        assert_eq!(b["current"]["bookings"], 1, "city={city}");
        assert_eq!(b["current"]["captured"], cap, "city={city}");
    }
    let (_s, b) = req(
        &app,
        &format!("/api/v1/admin/analytics/overview?from={f}&to={to}"),
        Some(&t),
    )
    .await;
    assert_eq!(b["current"]["items"], 3);
    assert_eq!(b["current"]["bookings"], 3);
    assert_eq!(b["current"]["captured"], amt_a + amt_b + amt_u);
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn compare_returns_previous_window(pool: PgPool) {
    let app = app(&pool);
    let t = admin_token(&app, &pool, "+919880000004", "ana.admin4").await;
    let (order, _p, amt) = city_order(&pool, None).await;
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
    assert_eq!(b["current"]["bookings"], 0);
    assert_eq!(b["current"]["captured"], 0);
    assert_eq!(b["previous"]["bookings"], 1);
    assert_eq!(b["previous"]["captured"], amt);
}

#[sqlx::test(migrations = "../../../db/migrations")]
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
    let item_id: Uuid = sqlx::query_scalar(
        "SELECT order_item_id FROM payment_allocations WHERE payment_id=$1 AND component='RENT' LIMIT 1",
    )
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
    sqlx::query("INSERT INTO payouts (business_ref,owner_id,settlement_id,amount_paise,state) VALUES ($1,$2,NULL,88888,'FAILED')")
        .bind(Uuid::new_v4().to_string())
        .bind(owner)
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
    assert_eq!(tot["rent"], ITEM_RENT * 2);
    assert_eq!(tot["deposit"], ITEM_DEPOSIT * 2);
    assert_eq!(tot["captured"], ITEM_TOTAL * 2);
    assert_eq!(tot["refunded"], 0);
    assert_eq!(tot["net"], ITEM_TOTAL * 2);
    assert_eq!(tot["company_revenue"], 4000);
    assert_eq!(tot["payouts"], 3000);
    // Series rows cover the whole window and add up to the totals.
    let series = b["current"]["series"].as_array().unwrap();
    assert_eq!(series.len(), 15);
    let sum: i64 = series.iter().map(|p| p["captured"].as_i64().unwrap()).sum();
    assert_eq!(sum, ITEM_TOTAL * 2);
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn bookings_lead_and_cancellation(pool: PgPool) {
    let app = app(&pool);
    let t = admin_token(&app, &pool, "+919880000006", "ana.admin6").await;
    let (_p, items, _amt) = captured_order(&pool, 2).await;
    sqlx::query("INSERT INTO cancellations (order_item_id,requested_by) VALUES ($1,(SELECT id FROM users LIMIT 1))")
        .bind(items[0])
        .execute(&pool)
        .await
        .unwrap();
    // Pin order creation to 2026-11-05 UTC → lead = 5 days for both items
    // (rental starts 11-10), rental length 2 days.
    sqlx::query("UPDATE orders SET created_at = $1::date::timestamptz WHERE id=(SELECT order_id FROM order_items WHERE id=$2)")
        .bind(dt("2026-11-05"))
        .bind(items[0])
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE order_items SET state='CANCELLED' WHERE id=$1")
        .bind(items[0])
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE orders SET state='PARTIALLY_CANCELLED' WHERE id=(SELECT order_id FROM order_items WHERE id=$1)")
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
    assert_eq!(cur["totals"]["bookings"], 1);
    assert_eq!(cur["totals"]["items"], 2);
    assert_eq!(cur["totals"]["cancellations"], 1);
    assert_eq!(
        cur["avg_lead_days"], 7.0,
        "items start 11-10 and 11-14 → leads 5 and 9"
    );
    assert_eq!(cur["avg_rental_days"], 2.0);
    let states: Vec<&str> = cur["by_state"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["key"].as_str().unwrap())
        .collect();
    assert_eq!(states, vec!["PARTIALLY_CANCELLED"]);
    assert_eq!(cur["by_state"][0]["count"], 1);
    assert_eq!(cur["by_category"].as_array().unwrap().len(), 1);
    assert_eq!(cur["by_category"][0]["count"], 2);
    // Cancellation rate on the overview for the same window = 1/2.
    let (_s, ov) = req(
        &app,
        &format!("/api/v1/admin/analytics/overview?from={f}&to={to}"),
        Some(&t),
    )
    .await;
    assert_eq!(ov["current"]["cancellation_rate"], 0.5);
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn inventory_utilization_and_mix(pool: PgPool) {
    let app = app(&pool);
    let t = admin_token(&app, &pool, "+919880000007", "ana.admin7").await;
    // 2 READY units; one booked via a real order (top listings), other idle.
    let u1 = common::unit(&pool).await;
    let _u2 = common::unit(&pool).await;
    let who = common::user(&pool).await;
    let it = item(u1, &dt("2026-11-10"), &dt("2026-11-12"), None, None);
    let (session, _payment, amount) = paid_session(&pool, who, &[it]).await;
    checkout::process_capture(&pool, &evidence(session, amount))
        .await
        .unwrap();
    // Pin occupancy to exactly 3 days inside a 10-day window.
    sqlx::query("UPDATE unit_occupancy SET occupied_range = tstzrange($1::timestamptz,$1::timestamptz+interval '3 days','[)') WHERE unit_id=$2 AND state='CONFIRMED' AND kind='RESERVATION'")
        .bind(format!("{}T00:00:00Z", dt("2026-11-06")))
        .bind(u1)
        .execute(&pool)
        .await
        .unwrap();
    let city: Uuid = sqlx::query_scalar("SELECT id FROM cities LIMIT 1")
        .fetch_one(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO slot_instances (city_id,kind,slot_range,capacity,confirmed_count) VALUES ($1,'DELIVERY',tstzrange($2::timestamptz,$2::timestamptz+interval '2 hours'),10,4)")
        .bind(city)
        .bind(format!("{}T00:00:00Z", dt("2026-11-07")))
        .execute(&pool)
        .await
        .unwrap();
    let (f, to) = (dt("2026-11-06"), dt("2026-11-15")); // 10-day window
    let (s, b) = req(
        &app,
        &format!("/api/v1/admin/analytics/inventory?from={f}&to={to}"),
        Some(&t),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{b}");
    let cur = &b["current"];
    assert_eq!(cur["utilization_pct"], 0.15, "1 unit × 3d of 2 units × 10d");
    assert_eq!(cur["readiness_mix"].as_array().unwrap().len(), 1);
    assert_eq!(cur["readiness_mix"][0]["key"], "READY");
    assert_eq!(cur["readiness_mix"][0]["count"], 2);
    assert_eq!(cur["custody_mix"][0]["key"], "OWNER");
    assert_eq!(cur["custody_mix"][0]["count"], 2);
    let sc = &cur["slot_capacity"][0];
    assert_eq!(sc["kind"], "DELIVERY");
    assert_eq!(sc["capacity"], 10);
    assert_eq!(sc["confirmed"], 4);
    assert_eq!(sc["pct"], 0.4);
    assert_eq!(cur["top_listings"].as_array().unwrap().len(), 1);
    assert_eq!(cur["top_listings"][0]["items"], 1);
    assert_eq!(cur["top_listings"][0]["rent"], ITEM_RENT);
    assert_eq!(cur["idle_listings"].as_array().unwrap().len(), 1);
    assert_eq!(cur["idle_listings"][0]["items"], 0);
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn funnel_stages_and_hold_expiry(pool: PgPool) {
    let app = app(&pool);
    let t = admin_token(&app, &pool, "+919880000008", "ana.admin8").await;
    let (_o, _p, _amt) = city_order(&pool, None).await; // quote+hold+payment+order
    // One orphan quote (never checked out).
    let who = common::user(&pool).await;
    let u = common::unit(&pool).await;
    let it = item(u, &dt("2026-11-10"), &dt("2026-11-12"), None, None);
    checkout::create_quote(&pool, who, std::slice::from_ref(&it))
        .await
        .unwrap();
    // One hold that expires (its quote also counts).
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
    let cur = &b["current"];
    let stages: Vec<(String, i64)> = cur["stages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| {
            (
                s["key"].as_str().unwrap().to_owned(),
                s["count"].as_i64().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        stages,
        vec![
            ("quotes".to_owned(), 3),
            ("holds".to_owned(), 2),
            ("payments".to_owned(), 1),
            ("captured".to_owned(), 1),
            ("orders".to_owned(), 1),
        ]
    );
    // Orphan quote + expired hold share one user; order has another.
    assert_eq!(cur["stages"][0]["distinct_users"], 2);
    assert_eq!(cur["hold_expiry_rate"], 0.5);
    assert_eq!(cur["tryon_sessions"], 0);
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn partners_gmv_and_type_filter(pool: PgPool) {
    let app = app(&pool);
    let t = admin_token(&app, &pool, "+919880000009", "ana.admin9").await;
    let (payment, _items, _amt) = captured_order(&pool, 1).await;
    // The unit's partner is the only one with bookings; name it.
    let owner: Uuid =
        sqlx::query_scalar("UPDATE partner_profiles SET display_name='DemoPartner' RETURNING id")
            .fetch_one(&pool)
            .await
            .unwrap();
    let item_id: Uuid = sqlx::query_scalar(
        "SELECT order_item_id FROM payment_allocations WHERE payment_id=$1 AND component='RENT' LIMIT 1",
    )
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
    sqlx::query("INSERT INTO payouts (business_ref,owner_id,settlement_id,amount_paise,state) VALUES ($1,$2,(SELECT id FROM settlements LIMIT 1),3000,'COMPLETED')")
        .bind(Uuid::new_v4().to_string())
        .bind(owner)
        .execute(&pool)
        .await
        .unwrap();
    // A second, idle partner with a different type.
    sqlx::query("INSERT INTO partner_profiles (type,display_name) VALUES ('INDIVIDUAL','Solo')")
        .execute(&pool)
        .await
        .unwrap();
    let (f, to) = range();
    let (s, b) = req(
        &app,
        &format!("/api/v1/admin/analytics/partners?from={f}&to={to}"),
        Some(&t),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{b}");
    let rows = b["current"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["display_name"], "DemoPartner");
    assert_eq!(rows[0]["items_booked"], 1);
    assert_eq!(rows[0]["rent_gmv"], ITEM_RENT);
    assert_eq!(rows[0]["owner_share"], 6000);
    assert_eq!(rows[0]["payouts_completed"], 3000);
    assert_eq!(rows[0]["open_payable"], 6000);
    assert_eq!(rows[0]["active_listings"], 1);
    assert_eq!(rows[1]["display_name"], "Solo");
    assert_eq!(rows[1]["rent_gmv"], 0);
    assert_eq!(rows[1]["open_payable"], 0);
    let (_s, b) = req(
        &app,
        &format!("/api/v1/admin/analytics/partners?from={f}&to={to}&partner_type=INDIVIDUAL"),
        Some(&t),
    )
    .await;
    let rows = b["current"].as_array().unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["kind"], "INDIVIDUAL");
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn authorization_matrix(pool: PgPool) {
    let app = app(&pool);
    let (f, to) = range();
    let (s, _) = req(
        &app,
        &format!("/api/v1/admin/analytics/overview?from={f}&to={to}"),
        None,
    )
    .await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    let cust = common::login_token(&app, &pool, "+919880000011").await;
    let (s, _) = req(
        &app,
        &format!("/api/v1/admin/analytics/overview?from={f}&to={to}"),
        Some(&cust),
    )
    .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let fs = staff_token(&app, &pool, "+919880000012", "FIELD_STAFF", None).await;
    let (s, _) = req(
        &app,
        &format!("/api/v1/admin/analytics/overview?from={f}&to={to}"),
        Some(&fs),
    )
    .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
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
    assert!(b["current"]["net"].is_null());
    assert_eq!(b["current"]["bookings"], 0);
    let (s, _) = req(
        &app,
        &format!("/api/v1/admin/analytics/revenue?from={f}&to={to}"),
        Some(&om),
    )
    .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let fin = staff_token(&app, &pool, "+919880000014", "FINANCE", None).await;
    let (s, b) = req(
        &app,
        &format!("/api/v1/admin/analytics/overview?from={f}&to={to}"),
        Some(&fin),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(b["money_visible"], true);
    assert_eq!(b["current"]["captured"], 0);
    let (s, _) = req(
        &app,
        &format!("/api/v1/admin/analytics/revenue?from={f}&to={to}"),
        Some(&fin),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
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
}

#[sqlx::test(migrations = "../../../db/migrations")]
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

#[sqlx::test(migrations = "../../../db/migrations")]
async fn week_buckets_start_at_window(pool: PgPool) {
    let app = app(&pool);
    let t = admin_token(&app, &pool, "+919880000020", "ana.admin20").await;
    // 100-day window on a Tuesday (non-Monday) → week buckets anchored to start.
    let monday = chrono::Utc::now().date_naive()
        + chrono::Duration::days(
            (7 - chrono::Utc::now()
                .date_naive()
                .weekday()
                .num_days_from_monday() as i64)
                % 7,
        );
    let from = (monday + chrono::Duration::days(1))
        .format("%Y-%m-%d")
        .to_string();
    let to = (monday + chrono::Duration::days(100))
        .format("%Y-%m-%d")
        .to_string();
    let (_o, payment, amt) = city_order(&pool, None).await;
    // Two captures on different mid-week days → distinct week buckets.
    let day2 = (monday + chrono::Duration::days(8))
        .format("%Y-%m-%d")
        .to_string();
    sqlx::query("UPDATE payments SET captured_at=$1::timestamptz WHERE id=$2")
        .bind(format!("{day2}T12:00:00Z"))
        .bind(payment)
        .execute(&pool)
        .await
        .unwrap();
    let (_o2, payment2, amt2) = city_order(&pool, None).await;
    let day3 = (monday + chrono::Duration::days(15))
        .format("%Y-%m-%d")
        .to_string();
    sqlx::query("UPDATE payments SET captured_at=$1::timestamptz WHERE id=$2")
        .bind(format!("{day3}T12:00:00Z"))
        .bind(payment2)
        .execute(&pool)
        .await
        .unwrap();
    let (s, b) = req(
        &app,
        &format!("/api/v1/admin/analytics/revenue?from={from}&to={to}"),
        Some(&t),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(b["window"]["bucket"], "week");
    let series = b["current"]["series"].as_array().unwrap();
    assert_eq!(series.len(), 15); // ceil(100/7)
    let caps: Vec<i64> = series
        .iter()
        .map(|p| p["captured"].as_i64().unwrap())
        .collect();
    assert_eq!(caps[1], amt, "day 8 lands in bucket 1");
    assert_eq!(caps[2], amt2, "day 15 lands in bucket 2");
    assert_eq!(caps.iter().filter(|&&c| c > 0).count(), 2);
    assert_eq!(b["current"]["totals"]["captured"], amt + amt2);
    let (_s, ov) = req(
        &app,
        &format!("/api/v1/admin/analytics/overview?from={from}&to={to}"),
        Some(&t),
    )
    .await;
    assert_eq!(ov["current"]["captured"], amt + amt2);
}

#[sqlx::test(migrations = "../../../db/migrations")]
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
    assert_eq!(b["current"]["bookings"], 0);
    assert_eq!(b["current"]["captured"], 0);
    assert!(b["current"]["cancellation_rate"].is_null());
    assert!(
        b["current"]["utilization_pct"].is_null(),
        "no units on a fresh DB"
    );
}
