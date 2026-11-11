mod admin;
mod catalog;
mod db;
mod error;
mod models;
mod orders;
mod seed;

use axum::{routing::get, Router};
use sqlx::PgPool;
use tower_http::cors::{Any, CorsLayer};
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() {
    dotenvy::dotenv().ok();
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();

    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(8788);
    let database_url = std::env::var("DATABASE_URL").expect("DATABASE_URL required");
    // secret guard: no placeholder/missing secrets outside development
    let is_dev = std::env::var("OUTFIX_ENV").unwrap_or_else(|_| "development".into()) == "development";
    if !is_dev {
        for (k, placeholder) in [
            ("JWT_SECRET", "outfix-dev"),
            ("OUTFIX_ADMIN_KEY", "outfix-admin"),
        ] {
            let v = std::env::var(k).unwrap_or_default();
            assert!(!v.is_empty() && !v.contains(placeholder), "{k} missing or set to documented placeholder — refusing to start outside development");
        }
    }

    let pool = db::connect(&database_url)
        .await
        .expect("database connect failed");
    db::migrate(&pool).await.expect("migrations failed");
    seed::seed_if_empty(&pool).await.expect("seed failed");

    let app = Router::new()
        .route("/health", get(|| async { "ok" }))
        .route("/api/v1/catalog", get(catalog::catalog))
        .route("/api/v1/categories", get(catalog::categories))
        .route("/api/v1/products/:slug", get(catalog::product_by_slug))
        .route("/api/v1/products/:slug/reviews", get(catalog::product_reviews))
        .route("/api/v1/reviews", axum::routing::post(orders::submit_review))
        .route("/api/v1/orders", axum::routing::post(orders::create_order))
        .route("/api/v1/coupons/validate", axum::routing::post(orders::validate_coupon))
        .route("/api/v1/orders/lookup", get(orders::order_lookup))
        .route("/api/v1/orders/:id", get(orders::order_detail))
        .route("/api/v1/orders/:id/cancel", axum::routing::post(orders::cancel_own_order))
        .merge(admin::admin_router(pool.clone()))
        .layer(CorsLayer::new().allow_origin(Any).allow_methods(Any).allow_headers(Any))
        .with_state(pool);

    let listener = tokio::net::TcpListener::bind(("0.0.0.0", port))
        .await
        .expect("bind failed");
    tracing::info!(port, "outfix backend listening");
    axum::serve(listener, app).await.expect("serve failed");
}
