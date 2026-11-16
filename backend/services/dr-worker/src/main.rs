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
    // Provider selection is fail-closed: a real adapter selected via
    // *_ADAPTER must instantiate from a matching enabled integration_configs
    // row or startup fails. Mock is only reachable through mock/disabled
    // adapter names (rejected by the release guard in staging/prod).
    let providers = load_providers(&pool, &config).await?;
    // Optional GA4 supplemental analytics — fire-and-forget, never affects
    // worker processing. Unconfigured -> None.
    let analytics = match (
        std::env::var("GA4_MEASUREMENT_ID"),
        std::env::var("GA4_API_SECRET"),
    ) {
        (Ok(mid), Ok(sec)) => Some(std::sync::Arc::new(
            dr_integrations::analytics::Ga4Client::new(mid, sec),
        )),
        _ => None,
    };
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
                if !dr_persistence::worker_scope_paused_pub(&pool, "scheduled").await.unwrap_or(true)
                    && dr_persistence::dispatch_scheduled(&pool).await.is_err()
                {
                    tracing::warn!("scheduler_failed");
                }
                if !dr_persistence::worker_scope_paused_pub(&pool, "tryon_sweep").await.unwrap_or(true) {
                    match dr_persistence::notifications::expire_tryons(&pool).await {
                        Ok(0) => {},
                        Ok(n) => tracing::info!(expired = n, "tryon_retention_sweep"),
                        Err(_) => tracing::warn!("tryon_sweep_failed"),
                    }
                }
                if !dr_persistence::worker_scope_paused_pub(&pool, "outbox").await.unwrap_or(true) {
                    match dr_persistence::run_outbox_once(&pool, &providers).await {
                        Ok(Some((kind, ok))) => {
                            if ok
                                && let Some(ga) = analytics.clone()
                            {
                                let mut ev = dr_integrations::analytics::AnalyticsEvent::new(
                                    "outbox_item_processed",
                                    "worker",
                                );
                                ev.prop("kind", serde_json::json!(kind));
                                tokio::spawn(async move { ga.send(&ev).await });
                            }
                            if !ok {
                                tracing::warn!(kind = %kind, "outbox_item_failed");
                            }
                        }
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

/// Build the provider registry fail-closed. For each worker-served
/// category: `mock`/`disabled` adapter -> mock (dev/test only — the
/// release guard rejects those names in staging/prod); a real adapter
/// name -> the matching integration_configs row MUST exist, be enabled,
/// decrypt and instantiate, or startup fails. There is no silent mock
/// fallback: an outbox item can never be marked delivered by a mock the
/// operator did not select.
async fn load_providers(
    pool: &sqlx::PgPool,
    config: &dr_config::Config,
) -> Result<dr_integrations::Providers, Box<dyn std::error::Error>> {
    let mock = dr_integrations::Providers::mock();
    let release = config.production || config.get("APP_ENV") == Some("staging");

    // WHATSAPP: meta_whatsapp adapter requires a working Meta driver.
    let whatsapp: std::sync::Arc<dyn dr_integrations::WhatsAppSender> = match config
        .adapter("WHATSAPP")
    {
        "mock" | "disabled" => mock.whatsapp,
        "meta_whatsapp" => match load_whatsapp(pool).await {
            Ok(Some(w)) => std::sync::Arc::new(w),
            res => {
                let why = match res {
                    Ok(None) => "WHATSAPP_CONFIG_MISSING".to_string(),
                    Ok(Some(_)) => unreachable!("handled above"),
                    Err(e) => format!("WHATSAPP_CONFIG_UNUSABLE:{e}"),
                };
                if release {
                    return Err(why.into());
                }
                tracing::warn!(%why, "whatsapp real adapter selected but unusable — dev mock fallback");
                mock.whatsapp
            }
        },
        other => {
            // Unknown/unimplemented adapter — fail closed everywhere.
            return Err(format!("WHATSAPP_ADAPTER_UNSUPPORTED:{other}").into());
        }
    };

    // PAYMENT/PAYOUT/TRYON: real adapters are not wired in the worker yet
    // (payment gateway loading lands with its driver PR). Selecting one
    // fails closed rather than silently dispatching to mock.
    for (cat, adapter) in [
        ("PAYMENT", config.adapter("PAYMENT")),
        ("PAYOUT", config.adapter("PAYOUT")),
        ("TRYON", config.adapter("TRYON")),
    ] {
        if !matches!(adapter, "mock" | "disabled") {
            return Err(format!("{cat}_ADAPTER_NOT_WIRED:{adapter}").into());
        }
    }

    Ok(dr_integrations::Providers {
        payment: mock.payment,
        payout: mock.payout,
        whatsapp,
        tryon: mock.tryon,
    })
}

async fn load_whatsapp(
    pool: &sqlx::PgPool,
) -> Result<Option<dr_integrations::drivers::whatsapp::MetaWhatsAppSender>, String> {
    use dr_integrations::drivers::whatsapp::MetaWhatsAppSender;
    use dr_integrations::secret_box::{Keyring, aad};
    let stored = dr_persistence::integrations::get(pool, "WHATSAPP")
        .await
        .map_err(|e| e.to_string())?;
    let Some(c) = stored else { return Ok(None) };
    if c.provider != "meta_whatsapp" {
        return Ok(None);
    }
    let hex = std::env::var("INTEGRATIONS_ENCRYPTION_KEY")
        .map_err(|_| "INTEGRATIONS_ENCRYPTION_KEY unset".to_string())?;
    let keyring = Keyring::from_hex("k1", &hex, None)
        .map_err(|_| "bad INTEGRATIONS_ENCRYPTION_KEY".to_string())?;
    let secrets = keyring
        .open_map(
            c.key_id.as_deref(),
            c.secret_nonce.as_deref(),
            c.secret_ciphertext.as_deref(),
            &aad("WHATSAPP", "meta_whatsapp", &c.environment),
        )
        .map_err(|_| "secret decrypt failed".to_string())?;
    let (Some(token), Some(pnid), Some(tpl), Some(lang)) = (
        secrets.get("access_token"),
        secrets.get("phone_number_id"),
        c.settings.get("template_name"),
        c.settings.get("template_language"),
    ) else {
        return Err("meta_whatsapp config incomplete".into());
    };
    Ok(Some(MetaWhatsAppSender::new(
        pnid.clone(),
        token.clone(),
        tpl.clone(),
        lang.clone(),
    )))
}
