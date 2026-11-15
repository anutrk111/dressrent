#[tokio::main]
async fn main() {
    tracing_subscriber::fmt().json().with_target(false).init();
    if run().await.is_err() {
        eprintln!("WORKER_STARTUP_FAILED");
        std::process::exit(1);
    }
}
async fn run() -> Result<(), Box<dyn std::error::Error>> {
    let config = match dr_config::Config::from_env(false) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("{e}");
            return Err(e.into());
        }
    };
    let command = std::env::args().nth(1).unwrap_or_else(|| "run".into());
    if command == "check-config" {
        println!("CONFIG_VALID");
        return Ok(());
    }
    if command != "run" {
        return Err("UNKNOWN_COMMAND".into());
    }
    dr_integrations::validate_registry(
        ["OTP", "STORAGE", "PAYMENT", "PAYOUT", "WHATSAPP", "TRYON"].map(|p| config.adapter(p)),
    )?;
    let pool = dr_persistence::connect(config.required("DATABASE_URL")?).await?;
    // Only mock adapters exist; production start-up is rejected by
    // validate_registry above until real adapters are implemented (CR-2-08).
    let providers = dr_integrations::Providers::mock();
    let heartbeat_secs: u64 = std::env::var("WORKER_HEARTBEAT_SECS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(20)
        .clamp(15, 30);
    let worker_id = std::env::var("WORKER_ID").unwrap_or_else(|_| "worker-1".into());
    let mut tick = tokio::time::interval(std::time::Duration::from_secs(1));
    let mut heartbeat = tokio::time::interval(std::time::Duration::from_secs(heartbeat_secs));
    let shutdown = shutdown();
    tokio::pin!(shutdown);
    loop {
        tokio::select! {
            _ = &mut shutdown=>break,
            _ = heartbeat.tick()=>{
                for kind in ["scheduled","outbox","tryon_sweep"] {
                    let _ = dr_persistence::worker_heartbeat(&pool, &worker_id, kind).await;
                }
            }
            _ = tick.tick()=>{
                if !dr_persistence::worker_scope_paused_pub(&pool, "scheduled").await.unwrap_or(false)
                    && dr_persistence::dispatch_scheduled(&pool).await.is_err()
                {
                    tracing::warn!("scheduler_failed");
                }
                if !dr_persistence::worker_scope_paused_pub(&pool, "tryon_sweep").await.unwrap_or(false) {
                    match dr_persistence::notifications::expire_tryons(&pool).await {
                        Ok(0) => {},
                        Ok(n) => tracing::info!(expired = n, "tryon_retention_sweep"),
                        Err(_) => tracing::warn!("tryon_sweep_failed"),
                    }
                }
                if !dr_persistence::worker_scope_paused_pub(&pool, "outbox").await.unwrap_or(false) {
                    match dr_persistence::run_outbox_once(&pool, &providers).await {
                        Ok(Some((kind, false))) => tracing::warn!(kind = %kind, "outbox_item_failed"),
                        Ok(_) => {},
                        Err(_) => tracing::warn!("outbox_claim_failed"),
                    }
                }
            }
        }
    }
    pool.close().await;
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
