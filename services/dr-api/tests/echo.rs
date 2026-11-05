#![cfg(all(feature = "db-tests", feature = "dev-routes"))]
use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use dr_api::{AppState, router};
use sqlx::PgPool;
use tower::ServiceExt;

#[sqlx::test(migrations = "../../db/migrations")]
async fn p0_idempotency_http_replay_and_conflict(pool: PgPool) {
    let app = router(AppState {
        pool,
        redis: redis::Client::open("redis://127.0.0.1:1").unwrap(),
    });
    for (body, status) in [
        ("{\"value\":1}", StatusCode::OK),
        ("{\"value\":1}", StatusCode::OK),
        ("{\"value\":2}", StatusCode::CONFLICT),
    ] {
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/__test/echo")
                    .header("idempotency-key", "same-key")
                    .header("content-type", "application/json")
                    .body(Body::from(body))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), status);
    }
}
