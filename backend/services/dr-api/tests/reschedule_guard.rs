#![cfg(feature = "db-tests")]
//! AT-27 safety: no customer may silently extend or alter a paid booking
//! without team approval and a captured additional payment.
mod common;
use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use dr_api::{AppState, router};
use sqlx::PgPool;
use tower::ServiceExt;

#[sqlx::test(migrations = "../../../db/migrations")]
async fn at_27_unpaid_direct_reschedule_keeps_original_booking(pool: PgPool) {
    let (_payment, items, _amount) = common::captured_order(&pool, 1).await;
    let item = items[0];
    let original: String =
        sqlx::query_scalar("SELECT rental_range::text FROM order_items WHERE id=$1")
            .bind(item)
            .fetch_one(&pool)
            .await
            .unwrap();
    let mobile: String = sqlx::query_scalar(
        "SELECT u.mobile FROM users u JOIN orders o ON o.user_id=u.id
         JOIN order_items oi ON oi.order_id=o.id WHERE oi.id=$1",
    )
    .bind(item)
    .fetch_one(&pool)
    .await
    .unwrap();
    let app = router(AppState::for_tests(pool.clone()));
    let token = common::login_token(&app, &pool, &mobile).await;
    let new_start = (chrono::Utc::now() + chrono::Duration::days(7)).to_rfc3339();
    let new_end = (chrono::Utc::now() + chrono::Duration::days(13)).to_rfc3339();
    let response = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/order-items/{item}/reschedule"))
                .header("authorization", format!("Bearer {token}"))
                .header("content-type", "application/json")
                .body(Body::from(
                    serde_json::json!({
                        "rental_start": new_start, "rental_end": new_end
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CONFLICT);
    let bytes = to_bytes(response.into_body(), 1 << 20).await.unwrap();
    let payload: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(
        payload["code"],
        "RESCHEDULE_REQUIRES_TEAM_APPROVAL_AND_SETTLED_PAYMENT"
    );
    let after: String =
        sqlx::query_scalar("SELECT rental_range::text FROM order_items WHERE id=$1")
            .bind(item)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(
        after, original,
        "unpaid extension must not change accepted dates"
    );
    let changes: i64 =
        sqlx::query_scalar("SELECT count(*) FROM change_requests WHERE order_item_id=$1")
            .bind(item)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(changes, 0, "unapproved change request must not be applied");
}
