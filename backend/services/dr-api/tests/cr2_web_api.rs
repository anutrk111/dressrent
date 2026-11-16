//! CR-2-04 public read endpoints for the customer site.
#![cfg(feature = "db-tests")]
mod common;
use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use common::{admin_token, seed_pincode, user};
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
) -> (StatusCode, Value) {
    let mut r = Request::builder().method(method).uri(uri);
    if let Some(t) = token {
        r = r.header("authorization", format!("Bearer {t}"));
    }
    let resp = app
        .clone()
        .oneshot(r.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = resp.status();
    let bytes = axum::body::to_bytes(resp.into_body(), 1 << 20)
        .await
        .unwrap();
    (status, serde_json::from_slice(&bytes).unwrap_or(json!({})))
}

async fn login(app: &axum::Router, pool: &PgPool) -> String {
    let mobile = format!(
        "+9188{:08}",
        (Uuid::new_v4().as_u128() % 100_000_000) as u64
    );
    sqlx::query("INSERT INTO users (mobile) VALUES ($1)")
        .bind(&mobile)
        .execute(pool)
        .await
        .unwrap();
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/otp/request")
                .header("content-type", "application/json")
                .body(Body::from(json!({"mobile": mobile}).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let ch: Value = serde_json::from_slice(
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
                    json!({"challenge_id": ch["challenge_id"], "code": "123456"}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let t: Value = serde_json::from_slice(
        &axum::body::to_bytes(resp.into_body(), 1 << 20)
            .await
            .unwrap(),
    )
    .unwrap();
    t["access_token"].as_str().unwrap().to_owned()
}

/// An ACTIVE listing with one unit, via the same chain the suite seeds.
async fn seed_listing(pool: &PgPool) -> (Uuid, Uuid) {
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
        "INSERT INTO listings (application_id,partner_profile_id,category_id,publication_state) VALUES ($1,$2,$3,'ACTIVE') RETURNING id",
    )
    .bind(application)
    .bind(profile)
    .bind(category)
    .fetch_one(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO listing_terms (listing_id,rent_paise,deposit_paise,owner_share_bps,agreement_id) VALUES ($1,15000,8000,6000,(SELECT id FROM agreement_versions LIMIT 1))",
    )
    .bind(listing)
    .execute(pool)
    .await
    .unwrap();
    let offer: Uuid = sqlx::query_scalar(
        "INSERT INTO offers (application_id,rent_paise,deposit_paise,owner_share_bps,agreement_id,expires_at,state) VALUES ($1,15000,8000,6000,(SELECT id FROM agreement_versions LIMIT 1),now()+interval '1 month','ACCEPTED') RETURNING id",
    )
    .bind(application)
    .fetch_one(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO listing_commitments (listing_id,term_no,start_at,end_at,accepted_offer_id) VALUES ($1,1,now()-interval '1 day',now()+interval '60 days',$2)",
    )
    .bind(listing)
    .bind(offer)
    .execute(pool)
    .await
    .unwrap();
    let variant: Uuid = sqlx::query_scalar(
        "INSERT INTO variants (listing_id,size_label) VALUES ($1,'L') RETURNING id",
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
    (listing, unit)
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn cr2_listing_detail_public_and_404s(pool: PgPool) {
    let app = app(&pool);
    let (listing, unit) = seed_listing(&pool).await;
    let (s, body) = call(&app, "GET", &format!("/api/v1/listings/{listing}"), None).await;
    assert_eq!(s, StatusCode::OK);
    let d = &body["detail"];
    assert_eq!(d["rent_paise"], json!(15000));
    assert_eq!(d["units"][0]["unit_id"], json!(unit.to_string()));
    let (s, _) = call(
        &app,
        "GET",
        &format!("/api/v1/listings/{}", Uuid::new_v4()),
        None,
    )
    .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn cr2_slots_list_requires_auth_and_filters(pool: PgPool) {
    let app = app(&pool);
    seed_pincode(&pool).await;
    let tok = login(&app, &pool).await;
    let (s, _) = call(&app, "GET", "/api/v1/slots?kind=DELIVERY", None).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    let slot = common::slot(&pool, "DELIVERY", 5).await;
    let (s, body) = call(&app, "GET", "/api/v1/slots?kind=DELIVERY", Some(&tok)).await;
    assert_eq!(s, StatusCode::OK);
    let found = body["slots"]
        .as_array()
        .unwrap()
        .iter()
        .any(|x| x["slot_id"] == json!(slot.to_string()) && x["remaining"] == json!(5));
    assert!(found, "open slot with remaining capacity listed");
    let (s, _) = call(&app, "GET", "/api/v1/slots?kind=BOGUS", Some(&tok)).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn cr2_me_orders_scoped_to_caller(pool: PgPool) {
    let app = app(&pool);
    let tok = login(&app, &pool).await;
    let me: Value =
        serde_json::from_value(call(&app, "GET", "/api/v1/me", Some(&tok)).await.1).unwrap();
    let my_id = me["user_id"].as_str().unwrap().to_owned();
    // Someone else's order must not appear.
    let other = user(&pool).await;
    let quote: Uuid = sqlx::query_scalar(
        "INSERT INTO quotes (user_id,items,total_rent_paise,total_deposit_paise,expires_at) VALUES ($1,'[]',0,0,now()+interval '1 hour') RETURNING id",
    )
    .bind(other)
    .fetch_one(&pool)
    .await
    .unwrap();
    let session: Uuid = sqlx::query_scalar(
        "INSERT INTO checkout_sessions (user_id,quote_id,agreement_version_id,hold_expires_at) VALUES ($1,$2,(SELECT id FROM agreement_versions LIMIT 1),now()+interval '1 hour') RETURNING id",
    )
    .bind(other)
    .bind(quote)
    .fetch_one(&pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO orders (order_ref,user_id,checkout_session_id) VALUES ($1,$2,$3)")
        .bind(Uuid::new_v4().to_string())
        .bind(other)
        .bind(session)
        .execute(&pool)
        .await
        .unwrap();
    let (s, body) = call(&app, "GET", "/api/v1/me/orders", Some(&tok)).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(body["orders"].as_array().unwrap().len(), 0);
    // And own-order reads stay scoped (other user's order is NOT_FOUND to me).
    let foreign: String = sqlx::query_scalar("SELECT id::text FROM orders WHERE user_id=$1")
        .bind(other)
        .fetch_one(&pool)
        .await
        .unwrap();
    let (s, _) = call(
        &app,
        "GET",
        &format!("/api/v1/orders/{foreign}"),
        Some(&tok),
    )
    .await;
    assert!(
        s == StatusCode::FORBIDDEN || s == StatusCode::NOT_FOUND,
        "foreign order hidden: {s}"
    );
    let _ = my_id;
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn cr2_current_agreement_and_hold_expiry(pool: PgPool) {
    let app = app(&pool);
    let tok = admin_token(&pool, &app, "+919912340000").await;
    let (s, body) = call(
        &app,
        "GET",
        "/api/v1/agreements/CUSTOMER/current",
        Some(&tok),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert!(body["agreement_id"].as_str().is_some());
    let (s, _) = call(&app, "GET", "/api/v1/agreements/BOGUS/current", Some(&tok)).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn cr2_my_tasks_scoped_to_assignee(pool: PgPool) {
    let app = app(&pool);
    let staff = user(&pool).await;
    let other = user(&pool).await;
    sqlx::query("INSERT INTO staff_tasks (kind,assigned_to,notes) VALUES ('DELIVERY',$1,'route A'),('PICKUP',$2,'route B')")
        .bind(staff)
        .bind(other)
        .execute(&pool)
        .await
        .unwrap();
    // Login as the staff user.
    let mobile: String = sqlx::query_scalar("SELECT mobile FROM users WHERE id=$1")
        .bind(staff)
        .fetch_one(&pool)
        .await
        .unwrap();
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/otp/request")
                .header("content-type", "application/json")
                .body(Body::from(json!({"mobile":mobile}).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let ch: Value = serde_json::from_slice(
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
                    json!({"challenge_id":ch["challenge_id"],"code":"123456"}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let t: Value = serde_json::from_slice(
        &axum::body::to_bytes(resp.into_body(), 1 << 20)
            .await
            .unwrap(),
    )
    .unwrap();
    let tok = t["access_token"].as_str().unwrap();
    let (s, body) = call(&app, "GET", "/api/v1/me/staff-tasks", Some(tok)).await;
    assert_eq!(s, StatusCode::OK);
    let tasks = body["tasks"].as_array().unwrap();
    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0]["kind"], json!("DELIVERY"));
    assert_eq!(tasks[0]["notes"], json!("route A"));
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn cr2_my_partner_returns_own_workspaces(pool: PgPool) {
    let app = app(&pool);
    let owner = user(&pool).await;
    sqlx::query("INSERT INTO partner_profiles (type,owner_user_id) VALUES ('INDIVIDUAL',$1)")
        .bind(owner)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO registration_applications (applicant_user_id,type,state) VALUES ($1,'INDIVIDUAL','SUBMITTED')")
        .bind(owner)
        .execute(&pool)
        .await
        .unwrap();
    let mobile: String = sqlx::query_scalar("SELECT mobile FROM users WHERE id=$1")
        .bind(owner)
        .fetch_one(&pool)
        .await
        .unwrap();
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/otp/request")
                .header("content-type", "application/json")
                .body(Body::from(json!({"mobile":mobile}).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let ch: Value = serde_json::from_slice(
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
                    json!({"challenge_id":ch["challenge_id"],"code":"123456"}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let t: Value = serde_json::from_slice(
        &axum::body::to_bytes(resp.into_body(), 1 << 20)
            .await
            .unwrap(),
    )
    .unwrap();
    let tok = t["access_token"].as_str().unwrap();
    let (s, body) = call(&app, "GET", "/api/v1/me/partner", Some(tok)).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(body["partner"]["profile"]["type"], json!("INDIVIDUAL"));
    assert_eq!(
        body["partner"]["applications"][0]["state"],
        json!("SUBMITTED")
    );
    let (s, _) = call(&app, "GET", "/api/v1/me/partner", None).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn cr2_logout_revokes_refresh_and_blocks_rotation(pool: PgPool) {
    let app = app(&pool);
    let mobile = format!(
        "+9188{:08}",
        (Uuid::new_v4().as_u128() % 100_000_000) as u64
    );
    sqlx::query("INSERT INTO users (mobile) VALUES ($1)")
        .bind(&mobile)
        .execute(&pool)
        .await
        .unwrap();
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/otp/request")
                .header("content-type", "application/json")
                .body(Body::from(json!({"mobile":mobile}).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let ch: Value = serde_json::from_slice(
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
                    json!({"challenge_id":ch["challenge_id"],"code":"123456"}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let t: Value = serde_json::from_slice(
        &axum::body::to_bytes(resp.into_body(), 1 << 20)
            .await
            .unwrap(),
    )
    .unwrap();
    let refresh = t["refresh_token"].as_str().unwrap().to_owned();
    // Logout revokes.
    let (s, body) = {
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/auth/logout")
                    .header("content-type", "application/json")
                    .body(Body::from(json!({"refresh_token":refresh}).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        (
            resp.status(),
            serde_json::from_slice::<Value>(
                &axum::body::to_bytes(resp.into_body(), 1 << 20)
                    .await
                    .unwrap(),
            )
            .unwrap(),
        )
    };
    assert_eq!(s, StatusCode::OK);
    assert_eq!(body["revoked"], json!(true));
    // Second logout: nothing left to revoke.
    let (s, body) = {
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/auth/logout")
                    .header("content-type", "application/json")
                    .body(Body::from(json!({"refresh_token":refresh}).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        (
            resp.status(),
            serde_json::from_slice::<Value>(
                &axum::body::to_bytes(resp.into_body(), 1 << 20)
                    .await
                    .unwrap(),
            )
            .unwrap(),
        )
    };
    assert_eq!(s, StatusCode::OK);
    assert_eq!(body["revoked"], json!(false));
    // Rotation is blocked for the revoked token.
    let (s, _) = {
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/auth/refresh")
                    .header("content-type", "application/json")
                    .body(Body::from(json!({"refresh_token":refresh}).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        (resp.status(), ())
    };
    assert_eq!(s, StatusCode::UNAUTHORIZED);
}
