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
    // Real drivers load from integration_configs when configured +
    // decryptable; everything else stays mock until its driver lands.
    let providers = load_providers(&pool).await;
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
    // (providers loaded above)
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

/// Build the provider registry. Real drivers load from
/// integration_configs when configured + decryptable; missing or
/// unusable config falls back to mock with a warning (dev flows keep
/// working; release guards reject mock adapters in staging/prod).
async fn load_providers(pool: &sqlx::PgPool) -> dr_integrations::Providers {
    let mock = dr_integrations::Providers::mock();
    let payment = match load_payment_gateway(pool).await {
        Ok(Some(g)) => std::sync::Arc::new(g),
        Ok(None) => mock.payment,
        Err(e) => {
            tracing::warn!(error = %e, "payment provider config present but unusable — mock fallback");
            mock.payment
        }
    };
    let whatsapp = match load_whatsapp(pool).await {
        Ok(Some(w)) => std::sync::Arc::new(w),
        Ok(None) => mock.whatsapp,
        Err(e) => {
            tracing::warn!(error = %e, "whatsapp provider config present but unusable — mock fallback");
            mock.whatsapp
        }
    };
    dr_integrations::Providers {
        payment,
        payout: mock.payout,
        whatsapp,
        tryon: mock.tryon,
    }
}

async fn load_payment_gateway(
    pool: &sqlx::PgPool,
) -> Result<Option<dr_integrations::drivers::razorpay::RazorpayGateway>, String> {
    use dr_integrations::drivers::razorpay::{RazorpayClient, RazorpayGateway};
    use dr_integrations::secret_box::{Keyring, aad};
    let stored = dr_persistence::integrations::get(pool, "PAYMENT")
        .await
        .map_err(|e| e.to_string())?;
    let Some(c) = stored else { return Ok(None) };
    if c.provider != "razorpay" {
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
            &aad("PAYMENT", "razorpay", &c.environment),
        )
        .map_err(|_| "secret decrypt failed".to_string())?;
    let (Some(key_id), Some(key_secret)) = (secrets.get("key_id"), secrets.get("key_secret"))
    else {
        return Err("razorpay key_id/key_secret missing".into());
    };
    let pool2 = pool.clone();
    let resolver = std::sync::Arc::new(
        move |business_ref: String| -> std::pin::Pin<
            Box<dyn std::future::Future<Output = Result<String, ()>> + Send>,
        > {
            let pool = pool2.clone();
            Box::pin(async move {
                // business_ref -> refund_requests.payment_id -> payments.provider_payment_id
                let row: Option<(Option<String>,)> = sqlx::query_as(
                    "SELECT p.provider_payment_id FROM refund_requests r JOIN payments p ON p.id=r.payment_id WHERE r.business_ref=$1",
                )
                .bind(&business_ref)
                .fetch_optional(&pool)
                .await
                .map_err(|_| ())?;
                row.and_then(|r| r.0).ok_or(())
            })
        },
    );
    Ok(Some(RazorpayGateway {
        client: RazorpayClient::new(key_id.clone(), key_secret.clone()),
        resolve_payment: resolver,
    }))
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
