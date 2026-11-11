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

/// Seed a confirmed order item + unit, return (unit, item, session).
async fn seed_confirmed(pool: &PgPool, app: &axum::Router, token: &str) -> (Uuid, Uuid, Uuid) {
    let user: Uuid = sqlx::query_scalar(
        "INSERT INTO users (mobile) VALUES (concat('+9133', floor(random()*1e9)::bigint)) RETURNING id",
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
    let payload = json!({"event_id":Uuid::new_v4(),"event_type":"payment.captured","checkout_session_id":session,"amount_paise":40000,"currency":"INR","provider_payment_id":"pay-x"});
    common::deliver_webhook(app, pool, &payload.to_string()).await;
    let item: Uuid = sqlx::query_scalar("SELECT id FROM order_items LIMIT 1")
        .fetch_one(pool)
        .await
        .unwrap();
    (unit, item, session)
}

/// Full ops chain: collection → cleaning → delivery → pickup, with a valid
/// append-only custody trail (AT-24/25/26/28).
#[sqlx::test(migrations = "../../db/migrations")]
async fn at_24_custody_chain(pool: PgPool) {
    let app = app(&pool);
    let token = login(&app, "+919980000001").await;
    let admin_tok = admin(&pool, &app, "+919980000099").await;
    let (unit, item, _) = seed_confirmed(&pool, &app, &token).await;
    // Unit starts with owner (individual custody) → set OWNER.
    sqlx::query("UPDATE garment_units SET custody='OWNER' WHERE id=$1")
        .bind(unit)
        .execute(&pool)
        .await
        .unwrap();
    let staff: Uuid =
        sqlx::query_scalar("INSERT INTO users (mobile) VALUES ('+919980000050') RETURNING id")
            .fetch_one(&pool)
            .await
            .unwrap();
    let staff_token = login(&app, "+919980000050").await;
    // Collection task.
    let (_, t) = call(
        &app,
        "POST",
        "/api/v1/staff-tasks",
        Some(&admin_tok),
        &json!({"kind":"COLLECTION","unit_id":unit,"assigned_to":staff}).to_string(),
    )
    .await;
    let task = t["task_id"].as_str().unwrap().to_owned();
    // Unassigned staff can't complete it.
    let other = login(&app, "+919980000051").await;
    let (status, _) = call(
        &app,
        "POST",
        &format!("/api/v1/staff-tasks/{task}/complete"),
        Some(&other),
        &json!({"to_custody":"STAFF_IN_TRANSIT"}).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    // Invalid transition (OWNER→CUSTOMER directly) rejected.
    let (status, _) = call(
        &app,
        "POST",
        &format!("/api/v1/staff-tasks/{task}/complete"),
        Some(&staff_token),
        &json!({"to_custody":"CUSTOMER"}).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    // Collection start.
    let (status, _) = call(
        &app,
        "POST",
        &format!("/api/v1/staff-tasks/{task}/complete"),
        Some(&staff_token),
        &json!({"to_custody":"STAFF_IN_TRANSIT"}).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    // Arrive at company.
    let (_, t2) = call(
        &app,
        "POST",
        "/api/v1/staff-tasks",
        Some(&admin_tok),
        &json!({"kind":"COLLECTION","unit_id":unit,"assigned_to":staff}).to_string(),
    )
    .await;
    call(
        &app,
        "POST",
        &format!(
            "/api/v1/staff-tasks/{}/complete",
            t2["task_id"].as_str().unwrap()
        ),
        Some(&staff_token),
        &json!({"to_custody":"COMPANY"}).to_string(),
    )
    .await;
    // Cleaning dispatch + return.
    let (_, job) = call(
        &app,
        "POST",
        "/api/v1/cleaning-jobs",
        Some(&admin_tok),
        &json!({"cleaner_name":"CleanCo","unit_ids":[unit]}).to_string(),
    )
    .await;
    let (status, _) = call(
        &app,
        "POST",
        &format!(
            "/api/v1/cleaning-jobs/{}/return",
            job["job_id"].as_str().unwrap()
        ),
        Some(&admin_tok),
        "{}",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let readiness: String = sqlx::query_scalar("SELECT readiness FROM garment_units WHERE id=$1")
        .bind(unit)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(readiness, "READY");
    // Delivery: COMPANY → STAFF → CUSTOMER.
    let (_, d1) = call(
        &app,
        "POST",
        "/api/v1/staff-tasks",
        Some(&admin_tok),
        &json!({"kind":"DELIVERY","unit_id":unit,"order_item_id":item,"assigned_to":staff})
            .to_string(),
    )
    .await;
    call(
        &app,
        "POST",
        &format!(
            "/api/v1/staff-tasks/{}/complete",
            d1["task_id"].as_str().unwrap()
        ),
        Some(&staff_token),
        &json!({"to_custody":"STAFF_IN_TRANSIT"}).to_string(),
    )
    .await;
    let (_, d2) = call(
        &app,
        "POST",
        "/api/v1/staff-tasks",
        Some(&admin_tok),
        &json!({"kind":"DELIVERY","unit_id":unit,"order_item_id":item,"assigned_to":staff})
            .to_string(),
    )
    .await;
    // P0-05: handover to the customer is BLOCKED without verified payment +
    // approved identity — OTP issuance refuses, nothing is sent.
    let (status, blocked) = call(
        &app,
        "POST",
        &format!(
            "/api/v1/staff-tasks/{}/transfer-otp",
            d2["task_id"].as_str().unwrap()
        ),
        Some(&staff_token),
        &json!({"to_custody":"CUSTOMER"}).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{blocked}");
    // Make the order eligible: captured, verified payment + approved identity.
    let (cust, session): (Uuid, Uuid) = sqlx::query_as(
        "SELECT o.user_id,o.checkout_session_id FROM order_items oi JOIN orders o ON o.id=oi.order_id WHERE oi.id=$1",
    )
    .bind(item)
    .fetch_one(&pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO payments (checkout_session_id,order_id,amount_paise,state,verified_by,captured_at) SELECT $1,order_id,2,'CAPTURED','EVENT',now() FROM order_items WHERE id=$2 ON CONFLICT (checkout_session_id) DO UPDATE SET state='CAPTURED',verified_by='EVENT',captured_at=now()")
        .bind(session)
        .bind(item)
        .execute(&pool)
        .await
        .unwrap();
    {
        let sub: Uuid = sqlx::query_scalar("INSERT INTO identity_submissions (user_id,purpose,revision,status) VALUES ($1,'CUSTOMER_BOOKING',1,'APPROVED') RETURNING id")
            .bind(cust)
            .fetch_one(&pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO customer_verification (user_id,approved_submission_id) VALUES ($1,$2)",
        )
        .bind(cust)
        .bind(sub)
        .execute(&pool)
        .await
        .unwrap();
    }
    // Delivery handover to the customer needs a manifest-bound transfer OTP.
    let (_, ch) = call(
        &app,
        "POST",
        &format!(
            "/api/v1/staff-tasks/{}/transfer-otp",
            d2["task_id"].as_str().unwrap()
        ),
        Some(&staff_token),
        &json!({"to_custody":"CUSTOMER"}).to_string(),
    )
    .await;
    let (status, _) = call(
        &app,
        "POST",
        &format!(
            "/api/v1/staff-tasks/{}/complete",
            d2["task_id"].as_str().unwrap()
        ),
        Some(&staff_token),
        &json!({"to_custody":"CUSTOMER","otp_challenge_id":ch["challenge_id"],"otp_code":"123456"})
            .to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let item_state: String = sqlx::query_scalar("SELECT state FROM order_items WHERE id=$1")
        .bind(item)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(item_state, "DELIVERED");
    // Pickup: CUSTOMER → STAFF → COMPANY → INSPECTION.
    let (_, p1) = call(
        &app,
        "POST",
        "/api/v1/staff-tasks",
        Some(&admin_tok),
        &json!({"kind":"PICKUP","unit_id":unit,"order_item_id":item,"assigned_to":staff})
            .to_string(),
    )
    .await;
    call(
        &app,
        "POST",
        &format!(
            "/api/v1/staff-tasks/{}/complete",
            p1["task_id"].as_str().unwrap()
        ),
        Some(&staff_token),
        &json!({"to_custody":"STAFF_IN_TRANSIT"}).to_string(),
    )
    .await;
    let (_, p2) = call(
        &app,
        "POST",
        "/api/v1/staff-tasks",
        Some(&admin_tok),
        &json!({"kind":"PICKUP","unit_id":unit,"order_item_id":item,"assigned_to":staff})
            .to_string(),
    )
    .await;
    call(
        &app,
        "POST",
        &format!(
            "/api/v1/staff-tasks/{}/complete",
            p2["task_id"].as_str().unwrap()
        ),
        Some(&staff_token),
        &json!({"to_custody":"COMPANY"}).to_string(),
    )
    .await;
    let readiness: String = sqlx::query_scalar("SELECT readiness FROM garment_units WHERE id=$1")
        .bind(unit)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(readiness, "INSPECTION");
    // Full chain is append-only and ordered.
    let (status, chain) = call(
        &app,
        "GET",
        &format!("/api/v1/units/{unit}/custody"),
        Some(&admin_tok),
        "",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let events = chain["events"].as_array().unwrap();
    assert_eq!(events.len(), 8);
    let path: Vec<String> = events
        .iter()
        .map(|e| {
            format!(
                "{}>{}",
                e["from_custody"].as_str().unwrap(),
                e["to_custody"].as_str().unwrap()
            )
        })
        .collect();
    assert_eq!(
        path,
        vec![
            "OWNER>STAFF_IN_TRANSIT",
            "STAFF_IN_TRANSIT>COMPANY",
            "COMPANY>CLEANER",
            "CLEANER>COMPANY",
            "COMPANY>STAFF_IN_TRANSIT",
            "STAFF_IN_TRANSIT>CUSTOMER",
            "CUSTOMER>STAFF_IN_TRANSIT",
            "STAFF_IN_TRANSIT>COMPANY",
        ]
    );
}

/// Non-assignee can't complete; non-staff can't assign (AT-26 scope).
#[sqlx::test(migrations = "../../db/migrations")]
async fn p6_task_scope(pool: PgPool) {
    let app = app(&pool);
    let customer = login(&app, "+919980000010").await;
    let staff: Uuid =
        sqlx::query_scalar("INSERT INTO users (mobile) VALUES ('+919980000060') RETURNING id")
            .fetch_one(&pool)
            .await
            .unwrap();
    // Customer has no ops.assign.
    let (status, _) = call(
        &app,
        "POST",
        "/api/v1/staff-tasks",
        Some(&customer),
        &json!({"kind":"COLLECTION","assigned_to":staff}).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}
