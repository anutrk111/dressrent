mod admin;
mod catalog;
mod db;
mod error;
mod models;
mod orders;
mod seed;

use axum::{routing::get, Router};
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
    check_secrets(std::env::var("OUTFIX_ENV").ok().as_deref())
        .unwrap_or_else(|e| panic!("secret guard: {e}"));

    let pool = db::connect(&database_url)
        .await
        .expect("database connect failed");
    db::migrate(&pool).await.expect("migrations failed");
    // RBAC backfill: the env-configured bootstrap admin is the only
    // SUPER_ADMIN; every other account defaults to least-privilege SUPPORT.
    if let Ok(bid) = std::env::var("OUTFIX_ADMIN_ID") {
        let _ = sqlx::query("UPDATE admin_users SET role='SUPER_ADMIN' WHERE login_id=$1")
            .bind(&bid)
            .execute(&pool)
            .await;
        let _ = sqlx::query(
            "UPDATE admin_users SET role='SUPPORT' WHERE role='SUPER_ADMIN' AND login_id<>$1",
        )
        .bind(&bid)
        .execute(&pool)
        .await;
    }
    seed::seed_if_empty(&pool).await.expect("seed failed");
    admin::ensure_bootstrap_admin(&pool)
        .await
        .expect("RBAC bootstrap failed");

    let app = Router::new()
        .route("/health", get(|| async { "ok" }))
        .route("/api/v1/catalog", get(catalog::catalog))
        .route("/api/v1/categories", get(catalog::categories))
        .route("/api/v1/products/:slug", get(catalog::product_by_slug))
        .route(
            "/api/v1/products/:slug/reviews",
            get(catalog::product_reviews),
        )
        .route(
            "/api/v1/reviews",
            axum::routing::post(orders::submit_review),
        )
        .route("/api/v1/orders", axum::routing::post(orders::create_order))
        .route(
            "/api/v1/coupons/validate",
            axum::routing::post(orders::validate_coupon),
        )
        .route(
            "/api/v1/orders/lookup",
            axum::routing::post(orders::order_lookup),
        )
        .route("/api/v1/orders/:id", get(orders::order_detail))
        .route(
            "/api/v1/orders/:id/cancel",
            axum::routing::post(orders::cancel_own_order),
        )
        .merge(admin::admin_router(pool.clone()))
        .layer(
            CorsLayer::new()
                .allow_origin(Any)
                .allow_methods(Any)
                .allow_headers(Any),
        )
        .with_state(pool);

    let listener = tokio::net::TcpListener::bind(("0.0.0.0", port))
        .await
        .expect("bind failed");
    tracing::info!(port, "outfix backend listening");
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .await
    .expect("serve failed");
}

/// Fail-closed secret validation. Only an explicit development environment
/// permits development-grade secrets; anything else (including unset or
/// unrecognized OUTFIX_ENV) is treated as production.
fn check_secrets(outfix_env: Option<&str>) -> Result<(), String> {
    const DEV_ENVS: [&str; 3] = ["development", "dev", "local"];
    let is_dev = outfix_env.map(|e| DEV_ENVS.contains(&e)).unwrap_or(false);
    if is_dev {
        return Ok(());
    }
    let placeholders = [
        "change-me",
        "outfix-dev",
        "outfix-admin",
        "dev-secret",
        "example",
    ];
    let jwt = std::env::var("JWT_SECRET").unwrap_or_default();
    if jwt.len() < 32 {
        return Err("JWT_SECRET missing or shorter than 32 chars".into());
    }
    // reject low-entropy secrets: must be cryptographically random.
    // repeated-char runs and <8 distinct chars are obvious non-random values.
    let distinct: std::collections::HashSet<char> = jwt.chars().collect();
    if distinct.len() < 8 {
        return Err(
            "JWT_SECRET has too few distinct characters — use a cryptographically random value"
                .into(),
        );
    }
    if jwt.chars().all(|c| c == jwt.chars().next().unwrap()) {
        return Err("JWT_SECRET is a single repeated character".into());
    }
    if placeholders.iter().any(|p| jwt.contains(p)) {
        return Err("JWT_SECRET matches a documented placeholder".into());
    }
    for k in ["OUTFIX_ADMIN_ID", "OUTFIX_ADMIN_KEY"] {
        let v = std::env::var(k).unwrap_or_default();
        if v.is_empty() {
            return Err(format!("{k} is required outside development"));
        }
        if placeholders.iter().any(|p| v.contains(p)) {
            return Err(format!("{k} matches a documented placeholder"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn missing_env_is_production() {
        let _g = ENV_LOCK.lock().unwrap();
        std::env::remove_var("JWT_SECRET");
        std::env::remove_var("OUTFIX_ADMIN_ID");
        std::env::remove_var("OUTFIX_ADMIN_KEY");
        assert!(check_secrets(None).is_err());
        assert!(check_secrets(Some("staging")).is_err());
        assert!(check_secrets(Some("production")).is_err());
        assert!(check_secrets(Some("bogus")).is_err());
    }

    #[test]
    fn explicit_dev_permits() {
        assert!(check_secrets(Some("development")).is_ok());
        assert!(check_secrets(Some("dev")).is_ok());
        assert!(check_secrets(Some("local")).is_ok());
    }

    #[test]
    fn placeholders_rejected() {
        let _g = ENV_LOCK.lock().unwrap();
        for env in [None, Some("production")] {
            std::env::set_var("JWT_SECRET", "change-me-32-bytes-minimum!!");
            std::env::set_var("OUTFIX_ADMIN_ID", "admin");
            std::env::set_var("OUTFIX_ADMIN_KEY", "change-me");
            assert!(
                check_secrets(env).is_err(),
                "placeholder accepted for {env:?}"
            );
        }
        std::env::remove_var("JWT_SECRET");
        std::env::remove_var("OUTFIX_ADMIN_ID");
        std::env::remove_var("OUTFIX_ADMIN_KEY");
    }

    #[test]
    fn weak_jwt_rejected() {
        let _g = ENV_LOCK.lock().unwrap();
        std::env::set_var("JWT_SECRET", "short");
        std::env::set_var("OUTFIX_ADMIN_ID", "ops-admin");
        std::env::set_var("OUTFIX_ADMIN_KEY", "strong-admin-pass-123");
        assert!(check_secrets(Some("production")).is_err());
        std::env::set_var("JWT_SECRET", "a".repeat(40).as_str());
        assert!(
            check_secrets(Some("production")).is_err(),
            "repeated-char JWT accepted"
        );
        std::env::set_var("JWT_SECRET", "xK9#mQ2$vL8@nP4&hJ7*wR5!tY3(uI6Z9");
        assert!(check_secrets(Some("production")).is_ok());
        std::env::remove_var("JWT_SECRET");
        std::env::remove_var("OUTFIX_ADMIN_ID");
        std::env::remove_var("OUTFIX_ADMIN_KEY");
    }
}
