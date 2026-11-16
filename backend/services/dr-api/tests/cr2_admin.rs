//! CR-2-03 admin controls: revisioned booking policy, pincode/serviceability
//! toggles with ops-review flagging, slot templates and shared capacity.
#![cfg(feature = "db-tests")]
mod common;
use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use common::{TEST_PINCODE, admin_token, seed_pincode, user};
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

async fn admin(app: &axum::Router, pool: &PgPool) -> String {
    admin_token(
        pool,
        app,
        &format!(
            "+9199{:08}",
            (Uuid::new_v4().as_u128() % 100_000_000) as u64
        ),
    )
    .await
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn cr2_policy_update_bumps_revision_and_audits(pool: PgPool) {
    let app = app(&pool);
    let tok = admin(&app, &pool).await;
    let (s, before) = call(
        &app,
        "GET",
        "/api/v1/admin/booking-policy",
        Some(&tok),
        "{}",
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    let rev = before["policy"]["revision"].as_i64().unwrap();
    let (s, after) = call(
        &app,
        "PATCH",
        "/api/v1/admin/booking-policy",
        Some(&tok),
        &json!({"hold_secs":900,"horizon_days":45,"min_lead_minutes":120,"max_rental_days":14})
            .to_string(),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    let p = &after["policy"];
    assert_eq!(p["revision"].as_i64().unwrap(), rev + 1);
    assert_eq!(
        (
            p["hold_secs"].as_i64(),
            p["horizon_days"].as_i64(),
            p["min_lead_minutes"].as_i64(),
            p["max_rental_days"].as_i64()
        ),
        (Some(900), Some(45), Some(120), Some(14))
    );
    assert_eq!(
        p["provisional"],
        json!(true),
        "still provisional without decision"
    );
    let audited: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM audit_events WHERE event_type='policy.booking_update' AND payload->>'hold_secs'='900')",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(audited);
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn cr2_policy_provisional_clear_requires_confirmed_decision(pool: PgPool) {
    let app = app(&pool);
    let tok = admin(&app, &pool).await;
    let (s, body) = call(
        &app,
        "PATCH",
        "/api/v1/admin/booking-policy",
        Some(&tok),
        &json!({"confirm_decision_id":"O-24"}).to_string(),
    )
    .await;
    assert_eq!(s, StatusCode::CONFLICT);
    assert_eq!(body["code"], "DECISION_REQUIRED");
    sqlx::query("INSERT INTO decision_records (id,status,proposal,confirmed_by,confirmed_at,confirmation_text) SELECT 'O-24','CONFIRMED','lead time approved',id,now(),'approved by business' FROM users LIMIT 1")
        .execute(&pool)
        .await
        .unwrap();
    let (s, body) = call(
        &app,
        "PATCH",
        "/api/v1/admin/booking-policy",
        Some(&tok),
        &json!({"confirm_decision_id":"O-24"}).to_string(),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(body["policy"]["provisional"], json!(false));
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn cr2_policy_denied_without_permission(pool: PgPool) {
    let app = app(&pool);
    let who = user(&pool).await;
    // Customer login via OTP fixture.
    let mobile: String = sqlx::query_scalar("SELECT mobile FROM users WHERE id=$1")
        .bind(who)
        .fetch_one(&pool)
        .await
        .unwrap();
    let (_, ch) = call(
        &app,
        "POST",
        "/api/v1/auth/otp/request",
        None,
        &json!({"mobile": mobile}).to_string(),
    )
    .await;
    let (_, t) = call(
        &app,
        "POST",
        "/api/v1/auth/otp/verify",
        None,
        &json!({"challenge_id": ch["challenge_id"], "code": "123456"}).to_string(),
    )
    .await;
    let tok = t["access_token"].as_str().unwrap().to_owned();
    let (s, _) = call(
        &app,
        "PATCH",
        "/api/v1/admin/booking-policy",
        Some(&tok),
        &json!({"hold_secs":600}).to_string(),
    )
    .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let (s, _) = call(&app, "PATCH", "/api/v1/admin/booking-policy", None, "{}").await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
}

/// A confirmed order item whose accepted quote carries the test pincode.
async fn committed_with_pincode(pool: &PgPool, pincode: &str) -> Uuid {
    let who = user(pool).await;
    let quote: Uuid = sqlx::query_scalar(
        "INSERT INTO quotes (user_id,items,total_rent_paise,total_deposit_paise,expires_at) VALUES ($1,$2,100,50,now()+interval '1 hour') RETURNING id",
    )
    .bind(who)
    .bind(json!([{"delivery_pincode": pincode}]))
    .fetch_one(pool)
    .await
    .unwrap();
    let session: Uuid = sqlx::query_scalar(
        "INSERT INTO checkout_sessions (user_id,quote_id,agreement_version_id,hold_expires_at) VALUES ($1,$2,(SELECT id FROM agreement_versions LIMIT 1),now()+interval '1 hour') RETURNING id",
    )
    .bind(who)
    .bind(quote)
    .fetch_one(pool)
    .await
    .unwrap();
    let order: Uuid = sqlx::query_scalar(
        "INSERT INTO orders (order_ref,user_id,checkout_session_id) VALUES ($1,$2,$3) RETURNING id",
    )
    .bind(Uuid::new_v4().to_string())
    .bind(who)
    .bind(session)
    .fetch_one(pool)
    .await
    .unwrap();
    let unit = common::unit(pool).await;
    sqlx::query_scalar(
        "INSERT INTO order_items (order_id,unit_id,rental_range,occupied_range,rent_paise,deposit_paise,state) VALUES ($1,$2,tstzrange('2026-11-10','2026-11-12','[)'),tstzrange('2026-11-10','2026-11-12','[)'),100,50,'CONFIRMED') RETURNING id",
    )
    .bind(order)
    .bind(unit)
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn cr2_pincode_disable_flags_future_commitments(pool: PgPool) {
    let app = app(&pool);
    let tok = admin(&app, &pool).await;
    seed_pincode(&pool).await;
    let item = committed_with_pincode(&pool, TEST_PINCODE).await;
    let (s, body) = call(
        &app,
        "PUT",
        &format!("/api/v1/admin/pincodes/{TEST_PINCODE}"),
        Some(&tok),
        &json!({"active":false}).to_string(),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(body["flagged_commitments"], json!(1));
    // The affected commitment is in the review queue, not cancelled.
    let flagged: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM ops_reviews WHERE kind='PINCODE_DISABLED' AND subject_id=$1 AND state='OPEN')",
    )
    .bind(item)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(flagged);
    let item_state: String = sqlx::query_scalar("SELECT state FROM order_items WHERE id=$1")
        .bind(item)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(item_state, "CONFIRMED", "commitment kept for review");
    // New checkouts to the pincode are rejected (serviceability).
    assert!(
        !dr_persistence::availability::serviceable(&pool, TEST_PINCODE)
            .await
            .unwrap()
    );
    // Review queue is listable and resolvable.
    let (s, list) = call(&app, "GET", "/api/v1/admin/ops-reviews", Some(&tok), "{}").await;
    assert_eq!(s, StatusCode::OK);
    let review = list["reviews"][0]["id"].as_str().unwrap().to_owned();
    let (s, _) = call(
        &app,
        "POST",
        &format!("/api/v1/admin/ops-reviews/{review}/resolve"),
        Some(&tok),
        "{}",
    )
    .await;
    assert_eq!(s, StatusCode::OK);
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn cr2_pincode_enable_upserts_and_restores(pool: PgPool) {
    let app = app(&pool);
    let tok = admin(&app, &pool).await;
    let city: Uuid = sqlx::query_scalar("SELECT id FROM cities LIMIT 1")
        .fetch_one(&pool)
        .await
        .unwrap();
    let new_pin = "493221";
    let (s, _) = call(
        &app,
        "PUT",
        &format!("/api/v1/admin/pincodes/{new_pin}"),
        Some(&tok),
        &json!({"active":true,"city_id":city}).to_string(),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert!(
        dr_persistence::availability::serviceable(&pool, new_pin)
            .await
            .unwrap()
    );
    // Toggling a pincode that has no rows is a 404, not a silent no-op.
    let (s, _) = call(
        &app,
        "PUT",
        "/api/v1/admin/pincodes/400000",
        Some(&tok),
        &json!({"active":false}).to_string(),
    )
    .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn cr2_slot_capacity_guard_and_review_flag(pool: PgPool) {
    let app = app(&pool);
    let tok = admin(&app, &pool).await;
    let slot = common::slot(&pool, "DELIVERY", 3).await;
    // One open reservation on the slot.
    sqlx::query(
        "INSERT INTO capacity_reservations (slot_id,visit_key,state) VALUES ($1,'v1','CONFIRMED')",
    )
    .bind(slot)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("UPDATE slot_instances SET confirmed_count=1 WHERE id=$1")
        .bind(slot)
        .execute(&pool)
        .await
        .unwrap();
    // Below the held+confirmed load: rejected.
    let (s, body) = call(
        &app,
        "PATCH",
        &format!("/api/v1/admin/slots/{slot}"),
        Some(&tok),
        &json!({"capacity":0}).to_string(),
    )
    .await;
    assert_eq!(s, StatusCode::CONFLICT);
    assert_eq!(body["code"], "CAPACITY_CONFLICT");
    // A shrink that still covers the load succeeds and flags the review.
    let (s, _) = call(
        &app,
        "PATCH",
        &format!("/api/v1/admin/slots/{slot}"),
        Some(&tok),
        &json!({"capacity":1}).to_string(),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    let flagged: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM ops_reviews WHERE kind='SLOT_CAPACITY' AND subject_id=$1)",
    )
    .bind(slot)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(flagged);
    let cap: i32 = sqlx::query_scalar("SELECT capacity FROM slot_instances WHERE id=$1")
        .bind(slot)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(cap, 1);
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn cr2_slot_template_create_and_disable(pool: PgPool) {
    let app = app(&pool);
    let tok = admin(&app, &pool).await;
    let city: Uuid = sqlx::query_scalar("SELECT id FROM cities LIMIT 1")
        .fetch_one(&pool)
        .await
        .unwrap();
    let (s, body) = call(
        &app,
        "POST",
        "/api/v1/admin/slot-templates",
        Some(&tok),
        &json!({"city_id":city,"kind":"DELIVERY","start_time":"09:00","end_time":"13:00"})
            .to_string(),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    let template = body["slot_template_id"].as_str().unwrap().to_owned();
    let (s, _) = call(
        &app,
        "PUT",
        &format!("/api/v1/admin/slot-templates/{template}"),
        Some(&tok),
        &json!({"active":false}).to_string(),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    let active: bool = sqlx::query_scalar("SELECT active FROM slot_templates WHERE id=$1::uuid")
        .bind(&template)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(!active);
    // Invalid time range rejected.
    let (s, _) = call(
        &app,
        "POST",
        "/api/v1/admin/slot-templates",
        Some(&tok),
        &json!({"city_id":city,"kind":"DELIVERY","start_time":"13:00","end_time":"09:00"})
            .to_string(),
    )
    .await;
    assert_eq!(s, StatusCode::CONFLICT);
}

/// get_listing_application returns the application with partner, category,
/// evidence, valuations and offers — the publication-queue detail context.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn admin_listing_application_detail(pool: PgPool) {
    let owner = common::user(&pool).await;
    let partner: uuid::Uuid = sqlx::query_scalar("INSERT INTO partner_profiles (type,owner_user_id,display_name) VALUES ('INDIVIDUAL',$1,'Test Partner') RETURNING id")
        .bind(owner)
        .fetch_one(&pool)
        .await
        .unwrap();
    let category: uuid::Uuid = sqlx::query_scalar("SELECT id FROM categories LIMIT 1")
        .fetch_one(&pool)
        .await
        .unwrap();
    let app: uuid::Uuid = sqlx::query_scalar("INSERT INTO listing_applications (partner_profile_id,category_id,submitted_by,state) VALUES ($1,$2,$3,'APPROVAL_PENDING') RETURNING id")
        .bind(partner)
        .bind(category)
        .bind(owner)
        .fetch_one(&pool)
        .await
        .unwrap();
    let detail = dr_persistence::admin_ops::get_listing_application(&pool, app)
        .await
        .unwrap()
        .expect("application must resolve");
    assert_eq!(detail.partner_profile_id, partner);
    assert_eq!(detail.partner_display_name, "Test Partner");
    assert_eq!(detail.state, "APPROVAL_PENDING");
    assert!(!detail.category_name.is_empty());
    // A missing application returns None, not an error.
    assert!(
        dr_persistence::admin_ops::get_listing_application(&pool, uuid::Uuid::new_v4())
            .await
            .unwrap()
            .is_none()
    );
}

/// Inventory management: variant/unit creation, override, detail.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn admin_inventory_management(pool: PgPool) {
    let actor = common::user(&pool).await;
    let unit_id = common::unit(&pool).await; // fixture: listing+variant+unit
    let (variant, listing): (uuid::Uuid, uuid::Uuid) = sqlx::query_as(
        "SELECT v.id,v.listing_id FROM garment_units u JOIN variants v ON v.id=u.variant_id WHERE u.id=$1",
    )
    .bind(unit_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    // Create a second variant on the same listing.
    let v2 = dr_persistence::admin_ops::create_variant(
        &pool,
        listing,
        "L",
        serde_json::json!({}),
        actor,
    )
    .await
    .unwrap();
    // Duplicate size_label on the same listing conflicts.
    assert!(matches!(
        dr_persistence::admin_ops::create_variant(
            &pool,
            listing,
            "L",
            serde_json::json!({}),
            actor
        )
        .await,
        Err(dr_persistence::admin_ops::AdminError::InvalidState)
    ));
    // Admit a unit under the new variant.
    let u2 = dr_persistence::admin_ops::create_unit(&pool, v2, "SN-TEST-2", actor)
        .await
        .unwrap();
    assert_ne!(u2, unit_id);
    // Serial uniqueness.
    assert!(matches!(
        dr_persistence::admin_ops::create_unit(&pool, v2, "SN-TEST-2", actor).await,
        Err(dr_persistence::admin_ops::AdminError::InvalidState)
    ));
    // Readiness override.
    dr_persistence::admin_ops::update_unit(&pool, u2, Some("READY"), None, actor)
        .await
        .unwrap();
    // Invalid readiness rejected.
    assert!(matches!(
        dr_persistence::admin_ops::update_unit(&pool, u2, Some("NOT_A_STATE"), None, actor).await,
        Err(dr_persistence::admin_ops::AdminError::InvalidState)
    ));
    // Detail resolves with variant/listing.
    let detail = dr_persistence::admin_ops::get_unit_detail(&pool, u2)
        .await
        .unwrap()
        .expect("unit resolves");
    assert_eq!(detail.serial, "SN-TEST-2");
    assert_eq!(detail.readiness, "READY");
    assert_eq!(detail.listing_id, listing);
    assert_eq!(v2, detail.variant_id);
    let _ = variant;
}

/// Listing lifecycle + taxonomy: pause/resume/suspend, detail, category/design CRUD.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn admin_listing_lifecycle_and_taxonomy(pool: PgPool) {
    let actor = common::user(&pool).await;
    let unit_id = common::unit(&pool).await;
    let listing: uuid::Uuid = sqlx::query_scalar(
        "SELECT v.listing_id FROM garment_units u JOIN variants v ON v.id=u.variant_id WHERE u.id=$1",
    )
    .bind(unit_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    // Pause then resume, then suspend.
    assert_eq!(
        dr_persistence::admin_ops::set_listing_state(&pool, listing, "PAUSE", actor)
            .await
            .unwrap(),
        "PAUSED"
    );
    assert_eq!(
        dr_persistence::admin_ops::set_listing_state(&pool, listing, "RESUME", actor)
            .await
            .unwrap(),
        "ACTIVE"
    );
    assert_eq!(
        dr_persistence::admin_ops::set_listing_state(&pool, listing, "SUSPEND", actor)
            .await
            .unwrap(),
        "SUSPENDED"
    );
    // Invalid action rejected.
    assert!(matches!(
        dr_persistence::admin_ops::set_listing_state(&pool, listing, "NOPE", actor).await,
        Err(dr_persistence::admin_ops::AdminError::InvalidState)
    ));
    // Detail resolves with rollup.
    let d = dr_persistence::admin_ops::get_listing_detail(&pool, listing)
        .await
        .unwrap()
        .expect("listing resolves");
    assert_eq!(d.publication_state, "SUSPENDED");
    assert_eq!(d.unit_count, 1);
    // Taxonomy: category + design.
    let cat = dr_persistence::admin_ops::create_category(
        &pool,
        "Bridal",
        None,
        serde_json::json!({"required_photos":4}),
        actor,
    )
    .await
    .unwrap();
    let design = dr_persistence::admin_ops::create_design(&pool, cat, "Bridal One", actor)
        .await
        .unwrap();
    assert_ne!(cat, design);
    // Duplicate design name under same category conflicts.
    assert!(matches!(
        dr_persistence::admin_ops::create_design(&pool, cat, "Bridal One", actor).await,
        Err(dr_persistence::admin_ops::AdminError::InvalidState)
    ));
    // Self-parent and cycle rejected on update.
    assert!(matches!(
        dr_persistence::admin_ops::update_category(&pool, cat, None, Some(Some(cat)), None, actor)
            .await,
        Err(dr_persistence::admin_ops::AdminError::InvalidState)
    ));
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn cr2_ops_overview_scoped_and_shaped(pool: PgPool) {
    let app = app(&pool);
    let tok = admin(&app, &pool).await;
    let (s, body) = call(&app, "GET", "/api/v1/admin/ops-overview", Some(&tok), "{}").await;
    assert_eq!(s, StatusCode::OK);
    let o = &body["overview"];
    for key in [
        "generated_at",
        "upcoming_deliveries",
        "pickup_backlog",
        "overdue_tasks",
        "cleaning_open",
        "identity_pending",
        "expiring_commitments",
        "pending_renewals",
    ] {
        assert!(o.get(key).is_some(), "missing {key}");
    }
    assert!(o["upcoming_deliveries"].is_array());
    assert!(o["identity_pending"].is_i64() || o["identity_pending"].is_u64());
    // Non-admin customer token is rejected.
    let who = user(&pool).await;
    let mobile: String = sqlx::query_scalar("SELECT mobile FROM users WHERE id=$1")
        .bind(who)
        .fetch_one(&pool)
        .await
        .unwrap();
    let (_, ch) = call(
        &app,
        "POST",
        "/api/v1/auth/otp/request",
        None,
        &json!({"mobile": mobile}).to_string(),
    )
    .await;
    let (_, t) = call(
        &app,
        "POST",
        "/api/v1/auth/otp/verify",
        None,
        &json!({"challenge_id": ch["challenge_id"], "code": "123456"}).to_string(),
    )
    .await;
    let ctok = t["access_token"].as_str().unwrap();
    let (s, _) = call(&app, "GET", "/api/v1/admin/ops-overview", Some(ctok), "{}").await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let (s, _) = call(&app, "GET", "/api/v1/admin/ops-overview", None, "{}").await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
}
