//! CR-2-07 Phase C P2: financial-correctness acceptance tests.
#![cfg(feature = "db-tests")]
mod common;
use dr_persistence::{catalog, checkout};
use sqlx::PgPool;
use uuid::Uuid;

#[sqlx::test(migrations = "../../db/migrations")]
async fn at46_cumulative_refund_capped_at_capture(pool: PgPool) {
    // Captured order, then an earlier partial refund; a second refund must
    // not push the total past the captured amount.
    let who = common::user(&pool).await;
    let (payment, items, amount) = common::captured_order(&pool, 1).await;
    let item = items[0];
    let first = amount / 3;
    let (r1, created) = checkout::reserve_refund(&pool, payment, first, "AT46-P1", (item, "RENT"))
        .await
        .unwrap();
    assert!(created, "first partial refund reserves");
    let _ = who;
    // Second refund for the full original amount must be capped.
    let over = checkout::reserve_refund(&pool, payment, amount, "AT46-P2", (item, "RENT")).await;
    match over {
        Err(_) => {} // refused entirely — acceptable ceiling
        Ok((_, _)) => {
            let total: i64 = sqlx::query_scalar(
                "SELECT COALESCE(sum(amount_paise),0) FROM refund_requests WHERE payment_id=$1 AND state NOT IN ('FAILED','CANCELLED')",
            )
            .bind(payment)
            .fetch_one(&pool)
            .await
            .unwrap();
            assert!(total <= amount, "refunds {total} exceed capture {amount}");
        }
    }
    let _ = r1;
}

#[sqlx::test(migrations = "../../db/migrations")]
async fn at47_duplicate_approval_single_settlement(pool: PgPool) {
    // Two concurrent approvals of the same listing application must yield
    // one decision + one ledger/state outcome, not two.
    let (_p, user, application) = {
        let u = common::user(&pool).await;
        let partner: Uuid = sqlx::query_scalar(
            "INSERT INTO partner_profiles (type,owner_user_id) VALUES ('INDIVIDUAL',$1) RETURNING id",
        )
        .bind(u)
        .fetch_one(&pool)
        .await
        .unwrap();
        let category: Uuid = sqlx::query_scalar("SELECT id FROM categories LIMIT 1")
            .fetch_one(&pool)
            .await
            .unwrap();
        let app: Uuid = sqlx::query_scalar(
            "INSERT INTO listing_applications (partner_profile_id,category_id,submitted_by,state) VALUES ($1,$2,$3,'APPROVAL_PENDING') RETURNING id",
        )
        .bind(partner)
        .bind(category)
        .bind(u)
        .fetch_one(&pool)
        .await
        .unwrap();
        (partner, u, app)
    };
    let reviewer = common::user(&pool).await;
    let (a, b) = tokio::join!(
        catalog::publication_decision(&pool, application, reviewer, true),
        catalog::publication_decision(&pool, application, reviewer, true),
    );
    // At most one succeeds; the loser sees a state conflict, not a double write.
    let wins = a.is_ok() as i32 + b.is_ok() as i32;
    assert!(
        wins <= 1,
        "concurrent approvals must not both succeed ({a:?}, {b:?})"
    );
    let state: String = sqlx::query_scalar("SELECT state FROM listing_applications WHERE id=$1")
        .bind(application)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(
        matches!(state.as_str(), "APPROVED" | "APPROVAL_PENDING"),
        "single decision applied: {state}"
    );
    let _ = user;
}
