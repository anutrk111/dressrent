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

#[sqlx::test(migrations = "../../db/migrations")]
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

#[sqlx::test(migrations = "../../db/migrations")]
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

#[sqlx::test(migrations = "../../db/migrations")]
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

#[sqlx::test(migrations = "../../db/migrations")]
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

#[sqlx::test(migrations = "../../db/migrations")]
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

#[sqlx::test(migrations = "../../db/migrations")]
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

#[sqlx::test(migrations = "../../db/migrations")]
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
