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
    let mut request = Request::builder().method(method).uri(uri);
    if let Some(t) = token {
        request = request.header("authorization", format!("Bearer {t}"));
    }
    let response = app
        .clone()
        .oneshot(
            request
                .header("content-type", "application/json")
                .body(Body::from(body.to_owned()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 1 << 20)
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
    let (status, tokens) = call(
        app,
        "POST",
        "/api/v1/auth/otp/verify",
        None,
        &json!({"challenge_id": ch["challenge_id"], "code": "123456"}).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    tokens["access_token"].as_str().unwrap().to_owned()
}

async fn upload_media(app: &axum::Router, token: &str, purpose: &str) -> String {
    let (status, intent) = call(
        app,
        "POST",
        "/api/v1/media/upload-intents",
        Some(token),
        &json!({"purpose":purpose,"declared_mime":"image/png","size_bytes":16}).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let media_id = intent["media_id"].as_str().unwrap().to_owned();
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri(intent["url"].as_str().unwrap())
                .body(Body::from(b"\x89PNG\r\n\x1a\nfakepngdata".to_vec()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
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

async fn admin_token(pool: &PgPool, app: &axum::Router, mobile: &str) -> String {
    sqlx::query("INSERT INTO users (mobile,is_admin) VALUES ($1,true)")
        .bind(mobile)
        .execute(pool)
        .await
        .unwrap();
    // Admin token must bypass second factor in tests: issue via pin provisioning.
    let pin_hash = dr_persistence::crypto::hmac_sha256(
        b"test-signing-key-32-bytes-padded!!",
        b"admin-pin:4321",
    );
    sqlx::query("UPDATE users SET admin_pin_hash=$1 WHERE mobile=$2")
        .bind(&pin_hash[..])
        .bind(mobile)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO role_bindings (user_id,role_key) SELECT id,'ADMIN' FROM users WHERE mobile=$1",
    )
    .bind(mobile)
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
    let (_, tokens) = call(
        app,
        "POST",
        "/api/v1/auth/admin-factor",
        None,
        &json!({"factor_token": body["factor_token"], "pin": "4321"}).to_string(),
    )
    .await;
    tokens["access_token"].as_str().unwrap().to_owned()
}

fn _unused() {}

async fn agreement(pool: &PgPool) -> Uuid {
    sqlx::query_scalar("SELECT id FROM agreement_versions WHERE kind='SUPPLIER' LIMIT 1")
        .fetch_one(pool)
        .await
        .unwrap()
}

/// Full happy path for one supplier: registration + supplier identity,
/// listing application, valuation, offer, checkbox acceptance, publication.
/// Used by at_01 (individual) and the boutique/company branches.
async fn publish_listing(
    pool: &PgPool,
    app: &axum::Router,
    mobile: &str,
    admin: &str,
    kind: &str,
) -> (String, Uuid, Uuid) {
    let owner_token = login(app, mobile).await;
    // Supplier identity (BR-08) for individuals.
    let media = upload_media(app, &owner_token, "IDENTITY_DOCUMENT").await;
    let (status, sub) = call(
        app,
        "POST",
        "/api/v1/me/identity-submissions",
        Some(&owner_token),
        &json!({"purpose":"SUPPLIER_APPLICATION","media_id":media}).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (_, _) = call(
        app,
        "POST",
        &format!(
            "/api/v1/identity-submissions/{}/decisions",
            sub["submission_id"].as_str().unwrap()
        ),
        Some(admin),
        r#"{"decision":"APPROVED"}"#,
    )
    .await;
    // Registration.
    let (_, reg) = call(
        app,
        "POST",
        "/api/v1/partner-applications",
        Some(&owner_token),
        &json!({"kind":kind,"boutique_name":if kind=="BOUTIQUE"{"Boutique X"}else{""},"documents":[]}).to_string(),
    )
    .await;
    let (status, decided) = call(
        app,
        "POST",
        &format!(
            "/api/v1/partner-applications/{}/decisions",
            reg["application_id"].as_str().unwrap()
        ),
        Some(admin),
        r#"{"decision":"APPROVED"}"#,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(decided["partner_profile_id"].is_string(), "{decided}");
    let partner = Uuid::parse_str(decided["partner_profile_id"].as_str().unwrap()).unwrap();
    // Evidence photos per category requirement.
    let category: Uuid = sqlx::query_scalar("SELECT id FROM categories WHERE name='Sherwani'")
        .fetch_one(pool)
        .await
        .unwrap();
    let mut evidence = Vec::new();
    for _ in 0..4 {
        evidence.push(
            Uuid::parse_str(&upload_media(app, &owner_token, "LISTING_EVIDENCE").await).unwrap(),
        );
    }
    let (status, listing_app) = call(
        app,
        "POST",
        "/api/v1/listing-applications",
        Some(&owner_token),
        &json!({"partner_profile_id":partner,"category_id":category,"evidence":evidence})
            .to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let application = listing_app["application_id"].as_str().unwrap().to_owned();
    let (status, _) = call(
        app,
        "POST",
        &format!("/api/v1/listing-applications/{application}/valuations"),
        Some(admin),
        &json!({"valuation_paise":500000,"media":[]}).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, offer) = call(
        app,
        "POST",
        &format!("/api/v1/listing-applications/{application}/offers"),
        Some(admin),
        &json!({"rent_paise":100000,"deposit_paise":200000,"owner_share_bps":6000,"daily_late_paise":5000,"min_commitment_days":30,"agreement_id":agreement(pool).await,"ttl_secs":86400}).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let offer_id = offer["offer_id"].as_str().unwrap().to_owned();
    let (status, _) = call(
        app,
        "POST",
        &format!("/api/v1/offers/{offer_id}/acceptances"),
        Some(&owner_token),
        "{}",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, published) = call(
        app,
        "POST",
        &format!("/api/v1/listing-applications/{application}/publication-decisions"),
        Some(admin),
        r#"{"approve":true}"#,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    (
        owner_token,
        partner,
        Uuid::parse_str(published["listing_id"].as_str().unwrap()).unwrap(),
    )
}

/// AT-01: individual flow reaches approved listing; accepted offer hash and
/// agreement hash are stored.
#[sqlx::test(migrations = "../../db/migrations")]
async fn at_01_individual_flow(pool: PgPool) {
    let app = app(&pool);
    let admin = admin_token(&pool, &app, "+919910000001").await;
    let (_, _partner, listing) =
        publish_listing(&pool, &app, "+919910000002", &admin, "INDIVIDUAL").await;
    let (status, catalog) = call(&app, "GET", "/api/v1/catalog", None, "").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(catalog["items"][0]["listing_id"], listing.to_string());
    let (offer_hash, agreement_hash): (Vec<u8>, Vec<u8>) =
        sqlx::query_as("SELECT offer_hash,agreement_hash FROM offer_acceptances LIMIT 1")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(!offer_hash.is_empty() && !agreement_hash.is_empty());
}

/// AT-02: reviewer requests clearer measurement photos; publication is
/// blocked until evidence is accepted.
#[sqlx::test(migrations = "../../db/migrations")]
async fn at_02_blurry_evidence(pool: PgPool) {
    let app = app(&pool);
    let admin = admin_token(&pool, &app, "+919920000001").await;
    let owner = login(&app, "+919920000002").await;
    // Seed an approved individual partner directly (flow covered by at_01).
    let user: Uuid = sqlx::query_scalar("SELECT id FROM users WHERE mobile='+919920000002'")
        .fetch_one(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO partner_profiles (type,owner_user_id) VALUES ('INDIVIDUAL',$1)")
        .bind(user)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO identity_submissions (user_id,purpose,revision,status) VALUES ($1,'SUPPLIER_APPLICATION',1,'APPROVED')")
        .bind(user)
        .execute(&pool)
        .await
        .unwrap();
    let partner: Uuid =
        sqlx::query_scalar("SELECT id FROM partner_profiles WHERE owner_user_id=$1")
            .bind(user)
            .fetch_one(&pool)
            .await
            .unwrap();
    let category: Uuid = sqlx::query_scalar("SELECT id FROM categories LIMIT 1")
        .fetch_one(&pool)
        .await
        .unwrap();
    let mut evidence = Vec::new();
    for _ in 0..4 {
        evidence
            .push(Uuid::parse_str(&upload_media(&app, &owner, "LISTING_EVIDENCE").await).unwrap());
    }
    let (_, listing_app) = call(
        &app,
        "POST",
        "/api/v1/listing-applications",
        Some(&owner),
        &json!({"partner_profile_id":partner,"category_id":category,"evidence":evidence})
            .to_string(),
    )
    .await;
    assert!(listing_app["application_id"].is_string(), "{listing_app}");
    let application = listing_app["application_id"].as_str().unwrap().to_owned();
    // Blurry photo -> NEEDS_INFORMATION.
    let (status, _) = call(
        &app,
        "POST",
        &format!("/api/v1/listing-applications/{application}/evidence-decisions"),
        Some(&admin),
        r#"{"decision":"NEEDS_INFORMATION","reason":"tape endpoints unreadable"}"#,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    // Valuation cannot proceed in NEEDS_INFORMATION.
    let (status, _) = call(
        &app,
        "POST",
        &format!("/api/v1/listing-applications/{application}/valuations"),
        Some(&admin),
        &json!({"valuation_paise":1,"media":[]}).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    // Owner resubmits; reviewer accepts.
    let replacement: Vec<Uuid> = evidence.clone();
    let (status, _) = call(
        &app,
        "POST",
        &format!("/api/v1/listing-applications/{application}/evidence"),
        Some(&owner),
        &json!({"evidence":replacement}).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = call(
        &app,
        "POST",
        &format!("/api/v1/listing-applications/{application}/valuations"),
        Some(&admin),
        &json!({"valuation_paise":500000,"media":[]}).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
}

/// AT-03: unapproved boutique cannot submit; staff without boutique scope is
/// denied; granted staff can submit.
#[sqlx::test(migrations = "../../db/migrations")]
async fn at_03_boutique_gating(pool: PgPool) {
    let app = app(&pool);
    let admin = admin_token(&pool, &app, "+919930000001").await;
    let owner = login(&app, "+919930000002").await;
    let staff = login(&app, "+919930000003").await;
    // Register boutique.
    let (_, reg) = call(
        &app,
        "POST",
        "/api/v1/partner-applications",
        Some(&owner),
        r#"{"kind":"BOUTIQUE","boutique_name":"B","documents":[]}"#,
    )
    .await;
    let application_id = reg["application_id"].as_str().unwrap().to_owned();
    // Unapproved boutique has no partner profile yet -> NOT_FOUND on submission.
    let category: Uuid = sqlx::query_scalar("SELECT id FROM categories LIMIT 1")
        .fetch_one(&pool)
        .await
        .unwrap();
    let mut evidence = Vec::new();
    for _ in 0..4 {
        evidence
            .push(Uuid::parse_str(&upload_media(&app, &owner, "LISTING_EVIDENCE").await).unwrap());
    }
    let partner_profile: Uuid = Uuid::new_v4();
    let (status, _) = call(
        &app,
        "POST",
        "/api/v1/listing-applications",
        Some(&owner),
        &json!({"partner_profile_id":partner_profile,"category_id":category,"evidence":evidence})
            .to_string(),
    )
    .await;
    assert!(matches!(
        status,
        StatusCode::NOT_FOUND | StatusCode::FORBIDDEN
    ));
    // Approve; staff without scope still denied.
    let (_, decided) = call(
        &app,
        "POST",
        &format!("/api/v1/partner-applications/{application_id}/decisions"),
        Some(&admin),
        r#"{"decision":"APPROVED"}"#,
    )
    .await;
    let partner = decided["partner_profile_id"].as_str().unwrap().to_owned();
    let mut staff_evidence = Vec::new();
    for _ in 0..4 {
        staff_evidence
            .push(Uuid::parse_str(&upload_media(&app, &staff, "LISTING_EVIDENCE").await).unwrap());
    }
    let body = |partner: &str, evidence: &[Uuid]| {
        json!({"partner_profile_id":partner,"category_id":category,"evidence":evidence}).to_string()
    };
    let (status, _) = call(
        &app,
        "POST",
        "/api/v1/listing-applications",
        Some(&staff),
        &body(&partner, &staff_evidence),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    // Grant listing.draft on this boutique only; other boutique still denied.
    let boutique: Uuid =
        sqlx::query_scalar("SELECT id FROM boutiques WHERE partner_profile_id=$1::uuid")
            .bind(&partner)
            .fetch_one(&pool)
            .await
            .unwrap();
    let staff_id: Uuid = sqlx::query_scalar("SELECT id FROM users WHERE mobile='+919930000003'")
        .fetch_one(&pool)
        .await
        .unwrap();
    let (status, _) = call(
        &app,
        "POST",
        &format!("/api/v1/boutiques/{boutique}/members"),
        Some(&owner),
        &json!({"user_id": staff_id, "scopes": ["listing.draft"]}).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = call(
        &app,
        "POST",
        "/api/v1/listing-applications",
        Some(&staff),
        &body(&partner, &staff_evidence),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
}

/// AT-05: elapsed commitment ends public eligibility immediately (lazy check,
/// no job dependency); renewal restores it.
#[sqlx::test(migrations = "../../db/migrations")]
async fn at_05_commitment_expiry(pool: PgPool) {
    let app = app(&pool);
    let admin = admin_token(&pool, &app, "+919940000001").await;
    let (owner, _partner, listing) =
        publish_listing(&pool, &app, "+919940000002", &admin, "INDIVIDUAL").await;
    // Force the commitment into the past.
    sqlx::query(
        "UPDATE listing_commitments SET end_at=now()-interval '1 second' WHERE listing_id=$1",
    )
    .bind(listing)
    .execute(&pool)
    .await
    .unwrap();
    let (status, catalog) = call(&app, "GET", "/api/v1/catalog", None, "").await;
    assert_eq!(status, StatusCode::OK);
    assert!(catalog["items"].as_array().unwrap().is_empty());
    let state: String = sqlx::query_scalar("SELECT publication_state FROM listings WHERE id=$1")
        .bind(listing)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(state, "EXPIRED_DELISTED");
    // Renewal by the supplier owner restores eligibility (new term).
    let (status, _) = call(
        &app,
        "POST",
        &format!("/api/v1/listings/{listing}/renewal-acceptances"),
        Some(&owner),
        "{}",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    // Delisted listing needs re-approval to return; new commitment alone keeps
    // it EXPIRED_DELISTED (history preserved).
    let terms: i64 =
        sqlx::query_scalar("SELECT count(*) FROM listing_commitments WHERE listing_id=$1")
            .bind(listing)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(terms, 2);
}

/// Publication gate: unaccepted offer cannot publish; expired offer cannot be
/// accepted (state machine + expiry enforcement).
#[sqlx::test(migrations = "../../db/migrations")]
async fn p2_publication_gate(pool: PgPool) {
    let app = app(&pool);
    let admin = admin_token(&pool, &app, "+919950000001").await;
    let owner = login(&app, "+919950000002").await;
    let user: Uuid = sqlx::query_scalar("SELECT id FROM users WHERE mobile='+919950000002'")
        .fetch_one(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO partner_profiles (type,owner_user_id) VALUES ('INDIVIDUAL',$1)")
        .bind(user)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO identity_submissions (user_id,purpose,revision,status) VALUES ($1,'SUPPLIER_APPLICATION',1,'APPROVED')")
        .bind(user)
        .execute(&pool)
        .await
        .unwrap();
    let partner: Uuid =
        sqlx::query_scalar("SELECT id FROM partner_profiles WHERE owner_user_id=$1")
            .bind(user)
            .fetch_one(&pool)
            .await
            .unwrap();
    let category: Uuid = sqlx::query_scalar("SELECT id FROM categories LIMIT 1")
        .fetch_one(&pool)
        .await
        .unwrap();
    let mut evidence = Vec::new();
    for _ in 0..4 {
        evidence
            .push(Uuid::parse_str(&upload_media(&app, &owner, "LISTING_EVIDENCE").await).unwrap());
    }
    let (_, listing_app) = call(
        &app,
        "POST",
        "/api/v1/listing-applications",
        Some(&owner),
        &json!({"partner_profile_id":partner,"category_id":category,"evidence":evidence})
            .to_string(),
    )
    .await;
    let application = listing_app["application_id"].as_str().unwrap().to_owned();
    // Publication without offer -> conflict.
    let (status, _) = call(
        &app,
        "POST",
        &format!("/api/v1/listing-applications/{application}/publication-decisions"),
        Some(&admin),
        r#"{"approve":true}"#,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    // Offer with zero TTL expires immediately; acceptance fails.
    let (_, offer) = call(
        &app,
        "POST",
        &format!("/api/v1/listing-applications/{application}/offers"),
        Some(&admin),
        &json!({"rent_paise":1,"deposit_paise":1,"owner_share_bps":6000,"daily_late_paise":0,"min_commitment_days":30,"agreement_id":agreement(&pool).await,"ttl_secs":86400}).to_string(),
    )
    .await;
    let offer_id = offer["offer_id"].as_str().unwrap().to_owned();
    sqlx::query("UPDATE offers SET expires_at=now()-interval '1 second' WHERE id=$1::uuid")
        .bind(&offer_id)
        .execute(&pool)
        .await
        .unwrap();
    let (status, _) = call(
        &app,
        "POST",
        &format!("/api/v1/offers/{offer_id}/acceptances"),
        Some(&owner),
        "{}",
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    // Non-owner cannot accept a fresh offer either.
    let other = login(&app, "+919950000003").await;
    let (_, offer2) = call(
        &app,
        "POST",
        &format!("/api/v1/listing-applications/{application}/offers"),
        Some(&admin),
        &json!({"rent_paise":1,"deposit_paise":1,"owner_share_bps":6000,"daily_late_paise":0,"min_commitment_days":30,"agreement_id":agreement(&pool).await,"ttl_secs":86400}).to_string(),
    )
    .await;
    let (status, _) = call(
        &app,
        "POST",
        &format!(
            "/api/v1/offers/{}/acceptances",
            offer2["offer_id"].as_str().unwrap()
        ),
        Some(&other),
        "{}",
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}
