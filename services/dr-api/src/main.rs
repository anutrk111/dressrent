use dr_api::{ApiDoc, AppState};
use utoipa::OpenApi;

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt().json().with_target(false).init();
    if run().await.is_err() {
        eprintln!("API_STARTUP_FAILED");
        std::process::exit(1);
    }
}
async fn run() -> Result<(), Box<dyn std::error::Error>> {
    let command = std::env::args().nth(1).unwrap_or_else(|| "serve".into());
    if command == "openapi" {
        println!("{}", ApiDoc::openapi().to_pretty_json()?);
        return Ok(());
    }
    let config = match dr_config::Config::from_env(cfg!(feature = "dev-routes")) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("{e}");
            return Err(e.into());
        }
    };
    if command == "check-config" {
        println!("CONFIG_VALID");
        return Ok(());
    }
    if !matches!(command.as_str(), "serve" | "migrate" | "check-invariants") {
        return Err("UNKNOWN_COMMAND".into());
    }
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(10)
        .acquire_timeout(std::time::Duration::from_secs(5))
        .connect_lazy(config.required("DATABASE_URL")?)?;
    if command == "migrate" {
        dr_persistence::migrate(&pool).await?;
        println!("MIGRATIONS_CURRENT");
        return Ok(());
    }
    if command == "check-invariants" {
        let report = dr_persistence::invariants::check(&pool).await?;
        println!(
            "{}",
            serde_json::json!({
                "postgres_version": report.postgres_version,
                "migration_version": report.migration_version,
                "violations": report.violations.iter().map(|(c, n)| serde_json::json!({"code": c, "count": n})).collect::<Vec<_>>(),
            })
        );
        if !report.violations.is_empty() {
            return Err("INVARIANT_VIOLATION".into());
        }
        return Ok(());
    }
    dr_integrations::validate_registry(
        ["OTP", "STORAGE", "PAYMENT", "PAYOUT", "WHATSAPP", "TRYON"].map(|p| config.adapter(p)),
    )?;
    let redis = redis::Client::open(config.required("REDIS_URL")?)?;
    // Only mock adapters exist in P1; real adapters are validated at build time
    // by validate_registry and wired here when implemented.
    let provider = std::sync::Arc::new(dr_integrations::MockProvider::default());
    let app = dr_api::router(AppState {
        pool,
        redis,
        signing_key: config
            .required("TOKEN_SIGNING_KEY")?
            .as_bytes()
            .to_vec()
            .into(),
        otp: provider.clone(),
        storage: provider,
        otp_fixed_code: config.get("OTP_FIXED_CODE").map(str::to_owned),
        webhook_secret: config
            .get("GATEWAY_WEBHOOK_SECRET")
            .map(|v| v.as_bytes().to_vec().into()),
    });
    let listener =
        tokio::net::TcpListener::bind(config.get("API_ADDR").unwrap_or("127.0.0.1:8787")).await?;
    tracing::info!("api_started");
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown())
        .await?;
    Ok(())
}
async fn shutdown() {
    #[cfg(unix)]
    {
        let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("SIGTERM handler");
        tokio::select! {_ = tokio::signal::ctrl_c()=>{},_ = term.recv()=>{}}
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}
