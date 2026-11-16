//! CR-2-07 Phase B: media-attachment validation for partner workflows.
#![cfg(feature = "db-tests")]
mod common;
use dr_persistence::{catalog, media};
use sqlx::PgPool;
use uuid::Uuid;

async fn media_asset(pool: &PgPool, owner: Uuid, class: &str, state: &str) -> Uuid {
    let purpose = match class {
        "IDENTITY" => "IDENTITY_DOCUMENT",
        _ => "LISTING_EVIDENCE",
    };
    let a = media::create_asset(pool, owner, purpose, class, "image/jpeg")
        .await
        .unwrap();
    if state == "FINALIZED" {
        sqlx::query("UPDATE media_assets SET state='FINALIZED' WHERE id=$1")
            .bind(a.id)
            .execute(pool)
            .await
            .unwrap();
    }
    a.id
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn cr2b_registration_rejects_foreign_and_unfinalized_documents(pool: PgPool) {
    let me = common::user(&pool).await;
    let other = common::user(&pool).await;
    let foreign = media_asset(&pool, other, "IDENTITY", "FINALIZED").await;
    let r = catalog::create_registration(&pool, me, "INDIVIDUAL", None, &[foreign]).await;
    assert!(matches!(r, Err(catalog::CatalogError::Validation)));
    let stale = media_asset(&pool, me, "IDENTITY", "PENDING").await;
    let r = catalog::create_registration(&pool, me, "INDIVIDUAL", None, &[stale]).await;
    assert!(matches!(r, Err(catalog::CatalogError::Validation)));
    let ok = media_asset(&pool, me, "EVIDENCE", "FINALIZED").await; // boutique docs are not all IDENTITY
    assert!(
        catalog::create_registration(&pool, me, "BOUTIQUE", Some("B"), &[ok])
            .await
            .is_ok()
    );
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn cr2b_resubmit_rejects_wrong_class_short_checklist_and_foreign(pool: PgPool) {
    let (partner, user, application) = seed_listing_needs_info(&pool).await;
    let foreign = media_asset(&pool, common::user(&pool).await, "EVIDENCE", "FINALIZED").await;
    assert!(
        catalog::resubmit_evidence(&pool, application, user, &[foreign])
            .await
            .is_err()
    );
    let identity = media_asset(&pool, user, "IDENTITY", "FINALIZED").await;
    assert!(
        catalog::resubmit_evidence(&pool, application, user, &[identity])
            .await
            .is_err(),
        "IDENTITY media is not listing evidence"
    );
    let ev = media_asset(&pool, user, "EVIDENCE", "FINALIZED").await;
    let need: i64 = sqlx::query_scalar(
        "SELECT COALESCE((c.measurement_rules->>'required_photos')::bigint,0) FROM listing_applications a JOIN categories c ON c.id=a.category_id WHERE a.id=$1",
    )
    .bind(application)
    .fetch_one(&pool)
    .await
    .unwrap();
    if need > 1 {
        assert!(
            catalog::resubmit_evidence(&pool, application, user, &[ev])
                .await
                .is_err(),
            "short checklist rejected"
        );
    }
    let mut ids = vec![ev];
    for _ in 1..need.max(1) {
        ids.push(media_asset(&pool, user, "EVIDENCE", "FINALIZED").await);
    }
    assert!(
        catalog::resubmit_evidence(&pool, application, user, &ids)
            .await
            .is_ok()
    );
    let _ = partner;
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn cr2b_duplicate_evidence_id_cannot_fill_two_slots(pool: PgPool) {
    let (_p, user, application) = seed_listing_needs_info(&pool).await;
    let need: i64 = sqlx::query_scalar(
        "SELECT COALESCE((c.measurement_rules->>'required_photos')::bigint,0) FROM listing_applications a JOIN categories c ON c.id=a.category_id WHERE a.id=$1",
    )
    .bind(application)
    .fetch_one(&pool)
    .await
    .unwrap();
    let ev = media_asset(&pool, user, "EVIDENCE", "FINALIZED").await;
    // Fill the required count with the same id repeated — must not pass.
    let dup = vec![ev; need.max(1) as usize];
    assert!(
        catalog::resubmit_evidence(&pool, application, user, &dup)
            .await
            .is_err(),
        "repeated media id must not satisfy the required-photo count"
    );
}

/// Listing application in NEEDS_INFORMATION state.
async fn seed_listing_needs_info(pool: &PgPool) -> (Uuid, Uuid, Uuid) {
    let user = common::user(pool).await;
    let partner: Uuid = sqlx::query_scalar(
        "INSERT INTO partner_profiles (type,owner_user_id) VALUES ('INDIVIDUAL',$1) RETURNING id",
    )
    .bind(user)
    .fetch_one(pool)
    .await
    .unwrap();
    let category: Uuid = sqlx::query_scalar("SELECT id FROM categories LIMIT 1")
        .fetch_one(pool)
        .await
        .unwrap();
    let app: Uuid = sqlx::query_scalar(
        "INSERT INTO listing_applications (partner_profile_id,category_id,submitted_by,state) VALUES ($1,$2,$3,'NEEDS_INFORMATION') RETURNING id",
    )
    .bind(partner)
    .bind(category)
    .bind(user)
    .fetch_one(pool)
    .await
    .unwrap();
    (partner, user, app)
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn cr2b_concurrent_resubmit_single_winner(pool: PgPool) {
    let (_p, user, application) = seed_listing_needs_info(&pool).await;
    let need: i64 = sqlx::query_scalar(
        "SELECT COALESCE((c.measurement_rules->>'required_photos')::bigint,0) FROM listing_applications a JOIN categories c ON c.id=a.category_id WHERE a.id=$1",
    )
    .bind(application)
    .fetch_one(&pool)
    .await
    .unwrap();
    // Enough unique finalized assets for a valid resubmission.
    let mut ids = Vec::new();
    for _ in 0..need.max(1) {
        ids.push(media_asset(&pool, user, "EVIDENCE", "FINALIZED").await);
    }
    let rev_before: i32 =
        sqlx::query_scalar("SELECT revision FROM listing_applications WHERE id=$1")
            .bind(application)
            .fetch_one(&pool)
            .await
            .unwrap();
    let (a, b) = tokio::join!(
        catalog::resubmit_evidence(&pool, application, user, &ids),
        catalog::resubmit_evidence(&pool, application, user, &ids),
    );
    let wins = a.is_ok() as i32 + b.is_ok() as i32;
    assert_eq!(wins, 1, "exactly one resubmit wins ({a:?}, {b:?})");
    let rev_after: i32 =
        sqlx::query_scalar("SELECT revision FROM listing_applications WHERE id=$1")
            .bind(application)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(
        rev_after,
        rev_before + 1,
        "revision increments exactly once"
    );
    let state: String = sqlx::query_scalar("SELECT state FROM listing_applications WHERE id=$1")
        .bind(application)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(state, "VALUATION_PENDING");
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn cr2b_finalize_idempotent_repeat_ok(pool: PgPool) {
    let user = common::user(&pool).await;
    let m = media::create_asset(&pool, user, "LISTING_EVIDENCE", "EVIDENCE", "image/jpeg")
        .await
        .unwrap();
    // Upload then finalize twice — repeated finalize must succeed.
    sqlx::query("UPDATE media_assets SET state='UPLOADED' WHERE id=$1")
        .bind(m.id)
        .execute(&pool)
        .await
        .unwrap();
    media::finalize(&pool, m.id).await.unwrap();
    media::finalize(&pool, m.id).await.unwrap();
    let state: String = sqlx::query_scalar("SELECT state FROM media_assets WHERE id=$1")
        .bind(m.id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(state, "FINALIZED");
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn cr2b_my_partner_payable_shape(pool: PgPool) {
    use dr_persistence::order_ops::my_partner;
    let user = common::user(&pool).await;
    let res = my_partner(&pool, user).await.unwrap();
    // payable carries the three money buckets, listings publication_state.
    let payable = res["payable"].as_object().unwrap();
    for k in ["funded_paise", "reserved_paise", "completed_paise"] {
        assert!(payable.contains_key(k), "payable.{k} missing: {res}");
    }
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn cr2b_my_partner_includes_listing_apps_and_offers(pool: PgPool) {
    use dr_persistence::order_ops::my_partner;
    let user = common::user(&pool).await;
    let res = my_partner(&pool, user).await.unwrap();
    for k in [
        "listing_applications",
        "offers",
        "payable",
        "applications",
        "listings",
    ] {
        assert!(
            res.as_object().unwrap().contains_key(k),
            "my_partner.{k} missing"
        );
    }
    assert!(res["listing_applications"].is_array() && res["offers"].is_array());
}

/// Offer on a listing application owned by `owner`, optionally expired.
async fn seed_offer(pool: &PgPool, owner: Uuid, expired: bool) -> Uuid {
    let partner: Uuid = sqlx::query_scalar(
        "INSERT INTO partner_profiles (type,owner_user_id) VALUES ('INDIVIDUAL',$1) RETURNING id",
    )
    .bind(owner)
    .fetch_one(pool)
    .await
    .unwrap();
    let category: Uuid = sqlx::query_scalar("SELECT id FROM categories LIMIT 1")
        .fetch_one(pool)
        .await
        .unwrap();
    let app: Uuid = sqlx::query_scalar(
        "INSERT INTO listing_applications (partner_profile_id,category_id,submitted_by,state) VALUES ($1,$2,$3,'VALUATION_PENDING') RETURNING id",
    )
    .bind(partner)
    .bind(category)
    .bind(owner)
    .fetch_one(pool)
    .await
    .unwrap();
    sqlx::query_scalar(
        "INSERT INTO offers (application_id,rent_paise,deposit_paise,owner_share_bps,daily_late_paise,min_commitment_days,agreement_id,expires_at,state) VALUES ($1,1000,2000,6000,50,7,(SELECT id FROM agreement_versions LIMIT 1),$2,'OPEN') RETURNING id",
    )
    .bind(app)
    .bind(if expired {
        chrono::Utc::now() - chrono::Duration::days(1)
    } else {
        chrono::Utc::now() + chrono::Duration::days(30)
    })
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn cr2b_owner_accept_and_unauthorized_reject(pool: PgPool) {
    let owner = common::user(&pool).await;
    let offer = seed_offer(&pool, owner, false).await;
    // A boutique member is not the owner — rejection expected.
    let member = common::user(&pool).await;
    assert!(matches!(
        catalog::accept_offer(&pool, offer, member).await,
        Err(catalog::CatalogError::Forbidden)
    ));
    // The real owner accepts; state moves to APPROVAL_PENDING.
    catalog::accept_offer(&pool, offer, owner).await.unwrap();
    let state: String = sqlx::query_scalar("SELECT state FROM offers WHERE id=$1")
        .bind(offer)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(state, "ACCEPTED");
    // Re-acceptance is refused (state machine).
    assert!(catalog::accept_offer(&pool, offer, owner).await.is_err());
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn cr2b_expired_offer_marks_expired_and_fails(pool: PgPool) {
    let owner = common::user(&pool).await;
    let offer = seed_offer(&pool, owner, true).await;
    assert!(matches!(
        catalog::accept_offer(&pool, offer, owner).await,
        Err(catalog::CatalogError::OfferExpired)
    ));
    let state: String = sqlx::query_scalar("SELECT state FROM offers WHERE id=$1")
        .bind(offer)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(state, "EXPIRED");
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn cr2b_unrelated_user_cannot_resubmit(pool: PgPool) {
    let (_p, _u, application) = seed_listing_needs_info(&pool).await;
    let stranger = common::user(&pool).await;
    let ev = media_asset(&pool, stranger, "EVIDENCE", "FINALIZED").await;
    assert!(
        catalog::resubmit_evidence(&pool, application, stranger, &[ev])
            .await
            .is_err(),
        "an account with no ownership or membership must not resubmit"
    );
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn cr2b_revoked_member_cannot_resubmit(pool: PgPool) {
    // Boutique partner owned by owner; member submits then is revoked.
    let owner = common::user(&pool).await;
    let member = common::user(&pool).await;
    let partner: Uuid = sqlx::query_scalar(
        "INSERT INTO partner_profiles (type,owner_user_id) VALUES ('BOUTIQUE',$1) RETURNING id",
    )
    .bind(owner)
    .fetch_one(&pool)
    .await
    .unwrap();
    let boutique: Uuid = sqlx::query_scalar(
        "INSERT INTO boutiques (partner_profile_id,status) VALUES ($1,'APPROVED') RETURNING id",
    )
    .bind(partner)
    .fetch_one(&pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO boutique_memberships (boutique_id,user_id) VALUES ($1,$2)")
        .bind(boutique)
        .bind(member)
        .execute(&pool)
        .await
        .unwrap();
    let category: Uuid = sqlx::query_scalar("SELECT id FROM categories LIMIT 1")
        .fetch_one(&pool)
        .await
        .unwrap();
    let app: Uuid = sqlx::query_scalar(
        "INSERT INTO listing_applications (partner_profile_id,category_id,submitted_by,state) VALUES ($1,$2,$3,'NEEDS_INFORMATION') RETURNING id",
    )
    .bind(partner)
    .bind(category)
    .bind(member)
    .fetch_one(&pool)
    .await
    .unwrap();
    // An ACTIVE member can resubmit (proves the membership join works).
    let active_ev = media_asset(&pool, member, "EVIDENCE", "FINALIZED").await;
    let need: i64 = sqlx::query_scalar(
        "SELECT COALESCE((c.measurement_rules->>'required_photos')::bigint,0) FROM categories c WHERE c.id=$1",
    )
    .bind(category)
    .fetch_one(&pool)
    .await
    .unwrap();
    let mut ids = vec![active_ev];
    for _ in 1..need.max(1) {
        ids.push(media_asset(&pool, member, "EVIDENCE", "FINALIZED").await);
    }
    assert!(
        catalog::resubmit_evidence(&pool, app, member, &ids)
            .await
            .is_ok(),
        "an active boutique member must be able to resubmit evidence"
    );
    // Reset back to NEEDS_INFORMATION, then revoke the member — resubmit must fail.
    sqlx::query("UPDATE listing_applications SET state='NEEDS_INFORMATION' WHERE id=$1")
        .bind(app)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE boutique_memberships SET revoked_at=now() WHERE boutique_id=$1 AND user_id=$2",
    )
    .bind(boutique)
    .bind(member)
    .execute(&pool)
    .await
    .unwrap();
    // Post-revocation: a full set of unique finalized photos still fails —
    // the rejection is authorization, not photo count or media validity.
    let mut ev = Vec::new();
    for _ in 0..need.max(1) {
        ev.push(media_asset(&pool, member, "EVIDENCE", "FINALIZED").await);
    }
    let rev_before: i32 =
        sqlx::query_scalar("SELECT revision FROM listing_applications WHERE id=$1")
            .bind(app)
            .fetch_one(&pool)
            .await
            .unwrap();
    let ev_before: String =
        sqlx::query_scalar("SELECT evidence::text FROM listing_applications WHERE id=$1")
            .bind(app)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(
        catalog::resubmit_evidence(&pool, app, member, &ev)
            .await
            .is_err(),
        "a revoked boutique member must not resubmit evidence"
    );
    let (rev_after, ev_after): (i32, String) =
        sqlx::query_as("SELECT revision,evidence::text FROM listing_applications WHERE id=$1")
            .bind(app)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(
        rev_after, rev_before,
        "rejected resubmit must not bump revision"
    );
    assert_eq!(
        ev_after, ev_before,
        "rejected resubmit must not alter evidence"
    );

    // The partner owner recovers the member-submitted application — must
    // succeed explicitly with state + revision advancing.
    let mut oe = Vec::new();
    for _ in 0..need.max(1) {
        oe.push(media_asset(&pool, owner, "EVIDENCE", "FINALIZED").await);
    }
    assert!(
        catalog::resubmit_evidence(&pool, app, owner, &oe)
            .await
            .is_ok(),
        "partner owner must be able to correct a member-submitted application"
    );
    let (rev2, state2): (i32, String) =
        sqlx::query_as("SELECT revision,state FROM listing_applications WHERE id=$1")
            .bind(app)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(rev2, rev_after + 1, "owner recovery advances revision once");
    assert_eq!(state2, "VALUATION_PENDING");
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn cr2b_agreement_read_scoped_to_visible_offer(pool: PgPool) {
    use axum::{
        body::Body,
        http::{Request, StatusCode},
    };
    use dr_api::{AppState, router};
    use tower::ServiceExt;
    let app = router(AppState::for_tests(pool.clone()));
    let owner = common::user(&pool).await;
    let offer = seed_offer(&pool, owner, false).await;
    let agreement: Uuid = sqlx::query_scalar("SELECT agreement_id FROM offers WHERE id=$1")
        .bind(offer)
        .fetch_one(&pool)
        .await
        .unwrap();
    let mobile: String = sqlx::query_scalar("SELECT mobile FROM users WHERE id=$1")
        .bind(owner)
        .fetch_one(&pool)
        .await
        .unwrap();
    let tok = common::login_token(&app, &pool, &mobile).await;
    let req = |t: &str, id: Uuid| {
        Request::builder()
            .method("GET")
            .uri(format!("/api/v1/agreements/{id}"))
            .header("authorization", format!("Bearer {t}"))
            .body(Body::empty())
            .unwrap()
    };
    let resp = app.clone().oneshot(req(&tok, agreement)).await.unwrap();
    assert_eq!(
        resp.status(),
        StatusCode::OK,
        "offer-linked owner reads the agreement"
    );
    let bytes = axum::body::to_bytes(resp.into_body(), 1 << 20)
        .await
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert!(
        v["body"].as_str().unwrap().contains("Supplier Agreement"),
        "readable body returned"
    );

    // A user with no visible offer gets NOT_FOUND (existence not leaked).
    let stranger = common::login_token(&app, &pool, "+919912349999").await;
    let resp = app
        .clone()
        .oneshot(req(&stranger, agreement))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn cr2b_agreement_body_hash_consistent_and_immutable(pool: PgPool) {
    // Every version's stored hash must equal sha256(body).
    let bad: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM agreement_versions WHERE body_hash != digest(body,'sha256')",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(bad, 0, "every agreement body_hash must match its body");
    // Published versions are immutable — the trigger rejects updates. The
    // error must come from our trigger, not any SQL syntax issue.
    let target: Uuid = sqlx::query_scalar("SELECT id FROM agreement_versions LIMIT 1")
        .fetch_one(&pool)
        .await
        .unwrap();
    let r = sqlx::query("UPDATE agreement_versions SET body='tampered' WHERE id=$1")
        .bind(target)
        .execute(&pool)
        .await;
    let e = r.expect_err("published agreement content cannot be updated");
    assert!(
        e.to_string().contains("immutable"),
        "rejection must come from the immutability trigger, got: {e}"
    );
}
