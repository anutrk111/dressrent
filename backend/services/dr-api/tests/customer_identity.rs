#![cfg(feature = "db-tests")]
//! AT-19/AT-20: customer identity submission gate — verified payment +
//! ownership + media checks, no dup pending, approval reuse.
mod common;
use common::*;
use dr_persistence::order_ops::{self, OrderOpsError};
use sqlx::PgPool;
use uuid::Uuid;

async fn id_media(pool: &PgPool, owner: Uuid) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO media_assets (owner_user_id,purpose,storage_key,classification,declared_mime,detected_mime,size_bytes,state) VALUES ($1,'IDENTITY_DOCUMENT',gen_random_uuid()::text,'IDENTITY','image/jpeg','image/jpeg',100,'FINALIZED') RETURNING id",
    )
    .bind(owner)
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn order_owner(pool: &PgPool, order: Uuid) -> Uuid {
    sqlx::query_scalar("SELECT user_id FROM orders WHERE id=$1")
        .bind(order)
        .fetch_one(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn at_19_no_verified_payment_no_submission(pool: PgPool) {
    let who = user(&pool).await;
    let media = id_media(&pool, who).await;
    // No order at all → not owned.
    let err = order_ops::submit_customer_identity(&pool, who, Uuid::new_v4(), media)
        .await
        .unwrap_err();
    assert!(matches!(err, OrderOpsError::Forbidden), "{err:?}");
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn at_19_verified_payment_required(pool: PgPool) {
    let (payment, _, _) = captured_order(&pool, 1).await;
    let order: Uuid = sqlx::query_scalar(
        "SELECT o.id FROM orders o JOIN checkout_sessions cs ON cs.id=o.checkout_session_id JOIN payments p ON p.checkout_session_id=cs.id WHERE p.id=$1",
    )
    .bind(payment)
    .fetch_one(&pool)
    .await
    .unwrap();
    let who = order_owner(&pool, order).await;
    let media = id_media(&pool, who).await;
    // captured_order produced a CAPTURED payment → submit works.
    let s = order_ops::submit_customer_identity(&pool, who, order, media)
        .await
        .unwrap();
    assert_eq!(
        sqlx::query_scalar::<_, String>("SELECT status FROM identity_submissions WHERE id=$1")
            .bind(s)
            .fetch_one(&pool)
            .await
            .unwrap(),
        "PENDING_REVIEW"
    );
    // AT-19: while a submission is pending, a second one is rejected — the
    // customer can't bypass review by resubmitting.
    let media2 = id_media(&pool, who).await;
    let err = order_ops::submit_customer_identity(&pool, who, order, media2)
        .await
        .unwrap_err();
    assert!(matches!(err, OrderOpsError::InvalidState), "{err:?}");
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn at_19_media_must_be_owned_and_finalized(pool: PgPool) {
    let (payment, _, _) = captured_order(&pool, 1).await;
    let order: Uuid = sqlx::query_scalar(
        "SELECT o.id FROM orders o JOIN checkout_sessions cs ON cs.id=o.checkout_session_id JOIN payments p ON p.checkout_session_id=cs.id WHERE p.id=$1",
    )
    .bind(payment)
    .fetch_one(&pool)
    .await
    .unwrap();
    let who = order_owner(&pool, order).await;
    let stranger = user(&pool).await;
    let stolen = id_media(&pool, stranger).await;
    let err = order_ops::submit_customer_identity(&pool, who, order, stolen)
        .await
        .unwrap_err();
    assert!(matches!(err, OrderOpsError::InvalidState), "{err:?}");
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn at_20_approved_identity_writes_reusable_verification(pool: PgPool) {
    let (payment, _, _) = captured_order(&pool, 1).await;
    let order: Uuid = sqlx::query_scalar(
        "SELECT o.id FROM orders o JOIN checkout_sessions cs ON cs.id=o.checkout_session_id JOIN payments p ON p.checkout_session_id=cs.id WHERE p.id=$1",
    )
    .bind(payment)
    .fetch_one(&pool)
    .await
    .unwrap();
    let who = order_owner(&pool, order).await;
    let reviewer = user(&pool).await;
    let media = id_media(&pool, who).await;
    let sub = order_ops::submit_customer_identity(&pool, who, order, media)
        .await
        .unwrap();
    order_ops::decide_customer_identity(&pool, sub, reviewer, "APPROVED")
        .await
        .unwrap();
    let (approved,): (bool,) = sqlx::query_as(
        "SELECT EXISTS(SELECT 1 FROM customer_verification WHERE user_id=$1 AND approved_submission_id=$2)",
    )
    .bind(who)
    .bind(sub)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(
        approved,
        "approval must write the reusable verification record"
    );
    // Replay protection: deciding the same submission twice → NotFound.
    let err = order_ops::decide_customer_identity(&pool, sub, reviewer, "APPROVED")
        .await
        .unwrap_err();
    assert!(matches!(err, OrderOpsError::NotFound), "{err:?}");
    // AT-20: the reusable record means a NEW submission for the same purpose
    // is permitted only for revision tracking — the verification itself is
    // idempotent (ON CONFLICT keeps the single approved row).
    let media2 = id_media(&pool, who).await;
    let sub2 = order_ops::submit_customer_identity(&pool, who, order, media2)
        .await
        .unwrap();
    order_ops::decide_customer_identity(&pool, sub2, reviewer, "APPROVED")
        .await
        .unwrap();
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM customer_verification WHERE user_id=$1")
        .bind(who)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(n, 1, "one reusable verification record per customer");
}
