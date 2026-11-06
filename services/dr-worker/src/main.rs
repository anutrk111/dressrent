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
    let mut tick = tokio::time::interval(std::time::Duration::from_secs(1));
    let shutdown = shutdown();
    tokio::pin!(shutdown);
    loop {
        tokio::select! {
            _ = &mut shutdown=>break,
            _ = tick.tick()=>{
                if dr_persistence::dispatch_scheduled(&pool).await.is_err(){tracing::warn!("scheduler_failed");}
                match dr_persistence::claim(&pool).await{
                    Ok(Some(event))=>{
                        let result=match event.kind.as_str(){
                            "foundation.noop"=>dr_persistence::consume_noop(&pool,&event).await,
                            _=>Err(sqlx::Error::RowNotFound),
                        };
                        let outcome=if result.is_ok(){dr_persistence::ack(&pool,&event).await}else{dr_persistence::fail(&pool,&event).await};
                        if outcome.is_err(){tracing::warn!("outbox_update_failed");}
                    },
                    Ok(None)=>{},
                    Err(_)=>tracing::warn!("outbox_claim_failed"),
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
