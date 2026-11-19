use dr_api::{ApiDoc, AppState, integrations::IntegrationsRuntime};
use dr_integrations::secret_box::Keyring;
use dr_integrations::settings::{self, Category};
use std::collections::BTreeMap;
use std::sync::Arc;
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
    if !matches!(
        command.as_str(),
        "serve" | "migrate" | "check-invariants" | "rotate-integrations-key" | "set-password"
    ) {
        return Err("UNKNOWN_COMMAND".into());
    }
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(10)
        .acquire_timeout(std::time::Duration::from_secs(5))
        .connect_lazy(config.required("DATABASE_URL")?)?;
    if command == "set-password" {
        // Operator tool: set-password <mobile> <login_id> (password via
        // DR_NEW_PASSWORD env so it never lands in shell history/argv).
        let mobile = std::env::args().nth(2).ok_or("MOBILE_REQUIRED")?;
        let login = std::env::args().nth(3).ok_or("LOGIN_ID_REQUIRED")?;
        let password = std::env::var("DR_NEW_PASSWORD").map_err(|_| "DR_NEW_PASSWORD_REQUIRED")?;
        let user: uuid::Uuid = sqlx::query_scalar("SELECT id FROM users WHERE mobile=$1")
            .bind(&mobile)
            .fetch_one(&pool)
            .await?;
        dr_persistence::identity::set_credentials(&pool, user, &login, &password)
            .await
            .map_err(|e| e.to_string())?;
        println!("CREDENTIALS_SET");
        return Ok(());
    }
    if command == "migrate" {
        if let Err(e) = dr_persistence::migrate(&pool).await {
            eprintln!("MIGRATE_FAILED: {e}");
            return Err(e.into());
        }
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
    if command == "rotate-integrations-key" {
        let keyring = integration_keyring(&config)?
            .filter(|k| k.previous.is_some())
            .ok_or("INTEGRATION_KEY_PREVIOUS_MISSING")?;
        let rotated = dr_persistence::integrations::rotate_key(&pool, &keyring.current.0, |row| {
            let aad =
                dr_integrations::secret_box::aad(&row.category, &row.provider, &row.environment);
            let plain = keyring
                .open(
                    row.key_id.as_deref().unwrap_or_default(),
                    row.secret_nonce
                        .as_deref()
                        .and_then(|n| <&[u8; 12]>::try_from(n).ok())
                        .unwrap_or(&[0u8; 12]),
                    row.secret_ciphertext.as_deref().unwrap_or_default(),
                    &aad,
                )
                .map_err(|_| "INTEGRATION_SECRET_UNREADABLE")?;
            let sealed = keyring.seal(&aad, &plain);
            Ok::<_, &'static str>((sealed.nonce.to_vec(), sealed.ciphertext, sealed.key_id))
        })
        .await
        .map_err(|_| "INTEGRATION_KEY_ROTATION_FAILED")?;
        println!("{}", serde_json::json!({"rotated": rotated}));
        return Ok(());
    }
    dr_integrations::validate_registry(
        ["OTP", "STORAGE", "PAYMENT", "PAYOUT", "WHATSAPP", "TRYON"].map(|p| config.adapter(p)),
    )?;
    let release_env = config.production || config.get("APP_ENV") == Some("staging");
    let keyring = integration_keyring(&config)?;
    // Every enabled saved config must decrypt and validate at startup; a
    // corrupt or tampered row fails the boot rather than failing later.
    let mut loaded = BTreeMap::new();
    let rows = dr_persistence::integrations::list(&pool).await?;
    for row in &rows {
        if !row.enabled {
            continue;
        }
        let (Some(keyring), Some(category)) =
            (keyring.as_ref(), Category::from_upper(&row.category))
        else {
            eprintln!("INTEGRATION_CONFIG_UNREADABLE");
            return Err("INTEGRATION_CONFIG_UNREADABLE".into());
        };
        let secrets = keyring
            .open_map(
                row.key_id.as_deref(),
                row.secret_nonce.as_deref(),
                row.secret_ciphertext.as_deref(),
                &dr_integrations::secret_box::aad(&row.category, &row.provider, &row.environment),
            )
            .map_err(|_| {
                eprintln!("INTEGRATION_CONFIG_UNREADABLE");
                "INTEGRATION_CONFIG_UNREADABLE"
            })?;
        settings::validate(
            category,
            &row.provider,
            &row.environment,
            &row.settings,
            &secrets,
            release_env,
        )
        .map_err(|_| {
            eprintln!("INTEGRATION_CONFIG_INVALID");
            "INTEGRATION_CONFIG_INVALID"
        })?;
        loaded.insert(category, row.revision);
    }
    if release_env {
        let summaries: Vec<settings::RowSummary> = rows
            .iter()
            .filter_map(|r| {
                Some(settings::RowSummary {
                    category: Category::from_upper(&r.category)?,
                    provider: r.provider.clone(),
                    environment: settings::Environment::from_upper(&r.environment)?,
                    status: r.status.clone(),
                    enabled: r.enabled,
                    revision: r.revision,
                    verified_revision: r.verified_revision,
                })
            })
            .collect();
        if let Err(code) = settings::release_ready(&summaries, config.enabled("FEATURE_TRYON")?) {
            eprintln!("{code}");
            return Err(code.into());
        }
    }
    let redis = redis::Client::open(config.required("REDIS_URL")?)?;
    // Mock provider for OTP; storage selects a real S3-compatible driver
    // when STORAGE_ADAPTER=s3 with S3_* env credentials, else mock (dev).
    let provider = std::sync::Arc::new(dr_integrations::MockProvider::default());
    let storage = load_storage(&pool, keyring.as_ref(), &config).await?;
    let waha = dr_integrations::drivers::waha::WahaClient::from_env().map(std::sync::Arc::new);
    let waha_transfer_otp = matches!(
        config.get("WAHA_TRANSFER_OTP"),
        Some(v) if v == "true" || v == "1"
    );
    let queue_runner = config.get("WAHA_QUEUE_RUNNER").unwrap_or("api");
    if queue_runner == "api" {
        if let Some(client) = waha.clone() {
            let pool_bg = pool.clone();
            tokio::spawn(async move {
                loop {
                    if let Err(e) =
                        dr_persistence::whatsapp_outbound::run_once(&pool_bg, &client).await
                    {
                        tracing::warn!(error = %e, "whatsapp_outbound_tick_failed");
                    }
                    let wake =
                        dr_persistence::whatsapp_outbound::next_wake_at(&pool_bg, &client.session)
                            .await
                            .ok()
                            .flatten();
                    let delay = dr_persistence::whatsapp_outbound::sleep_for_wake(wake);
                    tokio::time::sleep(delay).await;
                }
            });
        }
    }
    let app = dr_api::router(AppState {
        pool,
        redis,
        signing_key: config
            .required("TOKEN_SIGNING_KEY")?
            .as_bytes()
            .to_vec()
            .into(),
        otp: provider.clone(),
        storage: storage.clone(),
        otp_fixed_code: config.get("OTP_FIXED_CODE").map(str::to_owned),
        webhook_secret: config
            .get("GATEWAY_WEBHOOK_SECRET")
            .map(|v| v.as_bytes().to_vec().into()),
        analytics: match (
            config.get("GA4_MEASUREMENT_ID"),
            config.get("GA4_API_SECRET"),
        ) {
            (Some(mid), Some(sec)) => Some(std::sync::Arc::new(
                dr_integrations::analytics::Ga4Client::new(mid.to_owned(), sec.to_owned()),
            )),
            _ => None,
        },
        waha,
        waha_transfer_otp,
        integrations: Arc::new(IntegrationsRuntime {
            keyring,
            transport: Arc::new(dr_integrations::probe::HttpTransport::new()),
            release_env,
            adapters: Category::ALL
                .into_iter()
                .map(|c| (c, config.adapter(c.as_str()).to_owned()))
                .collect(),
            loaded,
        }),
    });
    let listener =
        tokio::net::TcpListener::bind(config.get("API_ADDR").unwrap_or("127.0.0.1:8787")).await?;
    tracing::info!("api_started");
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown())
        .await?;
    Ok(())
}
/// Build the integration keyring from env; None when no key is configured
/// (development), which degrades writes/tests to ENCRYPTION_KEY_UNAVAILABLE.
fn integration_keyring(
    config: &dr_config::Config,
) -> Result<Option<Keyring>, Box<dyn std::error::Error>> {
    let Some(hex) = config.get("INTEGRATIONS_ENCRYPTION_KEY") else {
        return Ok(None);
    };
    let id = config.get("INTEGRATIONS_ENCRYPTION_KEY_ID").unwrap_or("k1");
    let previous = config.get("INTEGRATIONS_ENCRYPTION_KEY_PREVIOUS").map(|h| {
        (
            config
                .get("INTEGRATIONS_ENCRYPTION_KEY_PREVIOUS_ID")
                .unwrap_or("k0")
                .to_owned(),
            h.to_owned(),
        )
    });
    let keyring = Keyring::from_hex(
        id,
        hex,
        previous.as_ref().map(|(pid, h)| (pid.as_str(), h.as_str())),
    )
    .map_err(|_| "WEAK_ENCRYPTION_KEY")?;
    Ok(Some(keyring))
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

/// Storage driver selection: integration_configs STORAGE/s3_compatible
/// (secrets decrypted via keyring) takes precedence; S3_* env vars are the
/// fallback; otherwise mock for development.
async fn load_storage(
    pool: &sqlx::PgPool,
    keyring: Option<&dr_integrations::secret_box::Keyring>,
    config: &dr_config::Config,
) -> Result<std::sync::Arc<dyn dr_integrations::ObjectStore>, Box<dyn std::error::Error>> {
    use dr_integrations::secret_box::aad;
    if let Ok(Some(stored)) = dr_persistence::integrations::get(pool, "STORAGE").await
        && stored.provider == "s3_compatible"
        && let Some(kr) = keyring
        && let Ok(secrets) = kr.open_map(
            stored.key_id.as_deref(),
            stored.secret_nonce.as_deref(),
            stored.secret_ciphertext.as_deref(),
            &aad("STORAGE", "s3_compatible", &stored.environment),
        )
        && let (Some(ak), Some(sk)) = (
            secrets.get("access_key_id"),
            secrets.get("secret_access_key"),
        )
        && let (Some(endpoint), Some(bucket)) = (
            stored.settings.get("endpoint"),
            stored
                .settings
                .get("private_bucket")
                .or(stored.settings.get("catalog_bucket")),
        )
    {
        return Ok(std::sync::Arc::new(dr_integrations::s3::S3Store::new(
            endpoint.clone(),
            bucket.clone(),
            stored
                .settings
                .get("region")
                .cloned()
                .unwrap_or_else(|| "us-east-1".to_string()),
            ak.clone(),
            sk.clone(),
        )));
    }
    if config.adapter("STORAGE") == "s3" {
        let endpoint = config.required("S3_ENDPOINT")?;
        let bucket = config.required("S3_BUCKET")?;
        let region = config.get("S3_REGION").unwrap_or("us-east-1").to_owned();
        let access_key = config.required("S3_ACCESS_KEY")?;
        let secret_key = config.required("S3_SECRET_KEY")?;
        return Ok(std::sync::Arc::new(dr_integrations::s3::S3Store::new(
            endpoint.to_owned(),
            bucket.to_owned(),
            region,
            access_key.to_owned(),
            secret_key.to_owned(),
        )));
    }
    Ok(std::sync::Arc::new(dr_integrations::MockProvider::default()))
}
