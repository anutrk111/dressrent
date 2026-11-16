//! Admin integrations surface: per-category provider configuration with
//! encrypted-at-rest secrets, read-only connection probes and explicit
//! enablement. No response field can ever carry a secret value.
use crate::{
    ApiError, AppState, RequestId,
    access::{AuthUser, require_permission},
};
use axum::{
    Extension, Json,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use dr_integrations::{
    probe::{self, Transport},
    secret_box::{Keyring, aad, encode_secrets},
    settings::{self, Category, Environment, FieldKind, Mode, ProviderSpec},
};
use dr_persistence::integrations::{self as store, ConfigError, StoredConfig};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;
use utoipa::ToSchema;
use uuid::Uuid;

/// Runtime state for the integrations surface.
pub struct IntegrationsRuntime {
    /// None in development when INTEGRATIONS_ENCRYPTION_KEY is unset; writes
    /// and tests then fail ENCRYPTION_KEY_UNAVAILABLE while reads keep working.
    pub keyring: Option<Keyring>,
    pub transport: Arc<dyn Transport>,
    pub release_env: bool,
    /// `*_ADAPTER` names at startup; only mock/disabled exist today.
    pub adapters: BTreeMap<Category, String>,
    /// Revision of each enabled row that decrypted+validated at startup.
    pub loaded: BTreeMap<Category, i64>,
}
impl IntegrationsRuntime {
    pub fn for_tests() -> Arc<Self> {
        Self::for_tests_with(Arc::new(UnreachableTransport), false)
    }
    pub fn for_tests_with(transport: Arc<dyn Transport>, release_env: bool) -> Arc<Self> {
        Arc::new(Self {
            keyring: Some(test_keyring()),
            transport,
            release_env,
            adapters: Category::ALL
                .into_iter()
                .map(|c| (c, "mock".to_owned()))
                .collect(),
            loaded: BTreeMap::new(),
        })
    }
    /// Same as for_tests but without an encryption key (503 on writes/tests).
    pub fn for_tests_no_keyring() -> Arc<Self> {
        Arc::new(Self {
            keyring: None,
            transport: Arc::new(UnreachableTransport),
            release_env: false,
            adapters: Category::ALL
                .into_iter()
                .map(|c| (c, "mock".to_owned()))
                .collect(),
            loaded: BTreeMap::new(),
        })
    }
}

/// Obviously-fake fixed test key (also used by db tests to decrypt rows).
pub const TEST_ENCRYPTION_KEY_ID: &str = "k1";
pub const TEST_ENCRYPTION_KEY_HEX: &str =
    "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
pub fn test_keyring() -> Keyring {
    Keyring::from_hex(TEST_ENCRYPTION_KEY_ID, TEST_ENCRYPTION_KEY_HEX, None)
        .expect("fixed test keyring")
}

struct UnreachableTransport;
#[async_trait::async_trait]
impl Transport for UnreachableTransport {
    async fn send(
        &self,
        _req: probe::ProbeRequest,
    ) -> Result<probe::ProbeResponse, probe::TransportError> {
        Err(probe::TransportError::Unreachable)
    }
}

fn err(code: &str, status: StatusCode, id: RequestId) -> Response {
    ApiError::response(code, status, id)
}

#[derive(Serialize, ToSchema)]
pub struct SecretView {
    pub key: String,
    pub present: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub masked: Option<String>,
}
#[derive(Serialize, ToSchema)]
pub struct RuntimeView {
    pub adapter: String,
    pub loaded_revision: Option<i64>,
    /// Always false today: real provider adapters are not implemented.
    pub active: bool,
    pub restart_required: bool,
    pub message: String,
}
#[derive(Serialize, ToSchema)]
pub struct IntegrationView {
    pub category: Category,
    /// NOT_CONFIGURED | CONFIGURED_UNTESTED | TESTING | VERIFIED | ERROR
    pub status: String,
    pub mode: Mode,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub environment: Option<Environment>,
    pub enabled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub revision: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verified_revision: Option<i64>,
    /// Non-secret settings only.
    pub settings: BTreeMap<String, String>,
    /// One entry per IDENTIFIER/SECRET field of the provider spec.
    pub secrets: Vec<SecretView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_test_at: Option<chrono::DateTime<chrono::Utc>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_test_code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_test_message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub created_at: Option<chrono::DateTime<chrono::Utc>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<chrono::DateTime<chrono::Utc>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub updated_by: Option<Uuid>,
    pub runtime: RuntimeView,
}
#[derive(Serialize, ToSchema)]
pub struct CatalogEntry {
    pub category: Category,
    pub providers: Vec<ProviderSpec>,
}
#[derive(Serialize, ToSchema)]
pub struct IntegrationsListResponse {
    pub integrations: Vec<IntegrationView>,
    pub catalog: Vec<CatalogEntry>,
    pub request_id: Uuid,
}
#[derive(Serialize, ToSchema)]
pub struct IntegrationResponse {
    pub integration: IntegrationView,
    pub request_id: Uuid,
}
#[derive(Deserialize, ToSchema)]
pub struct IntegrationUpsert {
    pub provider: String,
    pub environment: String,
    #[serde(default)]
    pub settings: BTreeMap<String, String>,
    /// key omitted = keep, string = replace, null = remove.
    #[serde(default)]
    pub secrets: BTreeMap<String, Option<String>>,
    pub expected_revision: Option<i64>,
}
#[derive(Deserialize, ToSchema)]
pub struct EnablementRequest {
    pub enabled: bool,
    pub confirm_live: Option<bool>,
}
#[derive(Serialize, ToSchema)]
pub struct TestResult {
    pub status: String,
    pub code: String,
    pub message: String,
    pub mock: bool,
    pub verified: bool,
}
#[derive(Serialize, ToSchema)]
pub struct IntegrationTestResponse {
    pub integration: IntegrationView,
    pub test: TestResult,
    pub request_id: Uuid,
}

fn view(state: &AppState, category: Category, stored: Option<&StoredConfig>) -> IntegrationView {
    let adapter = state
        .integrations
        .adapters
        .get(&category)
        .cloned()
        .unwrap_or_else(|| "mock".into());
    let loaded_revision = state.integrations.loaded.get(&category).copied();
    let (secrets, mode, status) = match stored {
        Some(row) => {
            let spec = settings::provider_spec(category, &row.provider);
            let secrets = spec
                .map(|spec| {
                    spec.fields
                        .iter()
                        .filter(|f| matches!(f.kind, FieldKind::Identifier | FieldKind::Secret))
                        .map(|f| SecretView {
                            key: f.key.to_owned(),
                            present: row.secret_hints.contains_key(f.key),
                            masked: row.secret_hints.get(f.key).cloned(),
                        })
                        .collect()
                })
                .unwrap_or_default();
            let env = Environment::from_upper(&row.environment);
            (
                secrets,
                settings::mode(
                    Some(&row.provider),
                    env,
                    Some(&row.status),
                    Some(row.revision),
                    row.verified_revision,
                ),
                row.status.clone(),
            )
        }
        None => (Vec::new(), Mode::None, "NOT_CONFIGURED".to_owned()),
    };
    let (enabled, revision) = stored
        .map(|r| (r.enabled, Some(r.revision)))
        .unwrap_or((false, None));
    let active =
        !matches!(adapter.as_str(), "mock" | "disabled") && enabled && loaded_revision == revision;
    let restart_required = enabled && loaded_revision != revision;
    let real_adapters = "real provider adapters are not implemented yet; activation requires a service restart once the adapter ships";
    let message = match stored {
        None => "No configuration saved for this category.".to_owned(),
        Some(_) if !enabled => {
            format!("Running adapter: {adapter}. Saved configuration is disabled; {real_adapters}.")
        }
        Some(_) if active => format!("Running adapter: {adapter}. Saved configuration is active."),
        Some(_) => format!(
            "Running adapter: {adapter}. Saved configuration is not active: {real_adapters}."
        ),
    };
    IntegrationView {
        category,
        status,
        mode,
        provider: stored.map(|r| r.provider.clone()),
        environment: stored.and_then(|r| Environment::from_upper(&r.environment)),
        enabled,
        revision,
        verified_revision: stored.and_then(|r| r.verified_revision),
        settings: stored.map(|r| r.settings.clone()).unwrap_or_default(),
        secrets,
        last_test_at: stored.and_then(|r| r.last_test_at),
        last_test_code: stored.and_then(|r| r.last_test_code.clone()),
        last_test_message: stored.and_then(|r| r.last_test_message.clone()),
        created_at: stored.map(|r| r.created_at),
        updated_at: stored.map(|r| r.updated_at),
        updated_by: stored.and_then(|r| r.updated_by),
        runtime: RuntimeView {
            adapter,
            loaded_revision,
            active,
            restart_required,
            message,
        },
    }
}

enum BuildError {
    Validation(settings::FieldErrors),
    Unreadable,
}

fn map_store_error<E>(
    e: ConfigError<E>,
    id: RequestId,
    build: impl FnOnce(E) -> Response,
) -> Response {
    match e {
        ConfigError::NotConfigured => err("NOT_CONFIGURED", StatusCode::NOT_FOUND, id),
        ConfigError::RevisionConflict | ConfigError::Stale => {
            err("REVISION_CONFLICT", StatusCode::CONFLICT, id)
        }
        ConfigError::TestInProgress => err("TEST_IN_PROGRESS", StatusCode::CONFLICT, id),
        ConfigError::InvalidState => err("INVALID_STATE", StatusCode::CONFLICT, id),
        ConfigError::NotVerified => err("NOT_VERIFIED", StatusCode::CONFLICT, id),
        ConfigError::LiveConfirmationRequired => err(
            "LIVE_CONFIRMATION_REQUIRED",
            StatusCode::UNPROCESSABLE_ENTITY,
            id,
        ),
        ConfigError::MockNotAllowed => err("MOCK_NOT_ALLOWED", StatusCode::CONFLICT, id),
        ConfigError::Build(b) => build(b),
        ConfigError::Database(_) => {
            err("DATABASE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id)
        }
    }
}
fn map_build_error(b: BuildError, id: RequestId) -> Response {
    match b {
        BuildError::Validation(fields) => ApiError::with_fields(
            "VALIDATION_FAILED",
            StatusCode::UNPROCESSABLE_ENTITY,
            serde_json::to_value(fields).unwrap_or_default(),
            id,
        ),
        BuildError::Unreadable => err(
            "INTEGRATION_SECRET_UNREADABLE",
            StatusCode::SERVICE_UNAVAILABLE,
            id,
        ),
    }
}

fn category_or_404(raw: &str, id: RequestId) -> Result<Category, Box<Response>> {
    Category::from_path(raw)
        .ok_or_else(|| Box::new(err("UNKNOWN_CATEGORY", StatusCode::NOT_FOUND, id)))
}

async fn perm(state: &AppState, user: AuthUser, id: RequestId) -> Result<(), Response> {
    require_permission(state, user, "integrations.manage", None, None, id).await
}

/// All five categories (NOT_CONFIGURED placeholders included) plus the
/// provider catalog.
#[utoipa::path(get, path = "/api/v1/admin/integrations", responses((status = 200, body = IntegrationsListResponse)))]
pub async fn list_integrations(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
) -> Response {
    if let Err(r) = perm(&state, user, id).await {
        return r;
    }
    let rows = match store::list(&state.pool).await {
        Ok(rows) => rows,
        Err(_) => return err("DATABASE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id),
    };
    let integrations = Category::ALL
        .iter()
        .map(|c| view(&state, *c, rows.iter().find(|r| r.category == c.as_str())))
        .collect();
    let catalog = Category::ALL
        .iter()
        .map(|c| CatalogEntry {
            category: *c,
            providers: settings::providers(*c),
        })
        .collect();
    Json(IntegrationsListResponse {
        integrations,
        catalog,
        request_id: id.0,
    })
    .into_response()
}

#[utoipa::path(get, path = "/api/v1/admin/integrations/{category}", responses((status = 200, body = IntegrationResponse)))]
pub async fn get_integration(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Path(category): Path<String>,
) -> Response {
    if let Err(r) = perm(&state, user, id).await {
        return r;
    }
    let category = match category_or_404(&category, id) {
        Ok(c) => c,
        Err(r) => return *r,
    };
    let stored = match store::get(&state.pool, category.as_str()).await {
        Ok(s) => s,
        Err(_) => return err("DATABASE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id),
    };
    Json(IntegrationResponse {
        integration: view(&state, category, stored.as_ref()),
        request_id: id.0,
    })
    .into_response()
}

/// Create or replace a category configuration. Secrets are encrypted at rest;
/// changing provider or environment drops all previously stored secrets.
#[utoipa::path(put, path = "/api/v1/admin/integrations/{category}", request_body = IntegrationUpsert, responses((status = 200, body = IntegrationResponse)))]
pub async fn put_integration(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Path(category): Path<String>,
    body: Result<Json<IntegrationUpsert>, axum::extract::rejection::JsonRejection>,
) -> Response {
    if let Err(r) = perm(&state, user, id).await {
        return r;
    }
    let category = match category_or_404(&category, id) {
        Ok(c) => c,
        Err(r) => return *r,
    };
    let Json(body) = match body {
        Ok(b) => b,
        // Never echo rejection details: serde messages can quote submitted values.
        Err(_) => return err("INVALID_JSON", StatusCode::BAD_REQUEST, id),
    };
    let Some(keyring) = state.integrations.keyring.as_ref() else {
        return err(
            "ENCRYPTION_KEY_UNAVAILABLE",
            StatusCode::SERVICE_UNAVAILABLE,
            id,
        );
    };
    let release_env = state.integrations.release_env;
    let outcome = store::upsert(
        &state.pool,
        category.as_str(),
        user.0,
        body.expected_revision,
        |existing| {
            // Secrets carry over only when provider AND environment are unchanged.
            let keep = existing
                .is_some_and(|e| e.provider == body.provider && e.environment == body.environment);
            let mut merged = if keep {
                keyring
                    .open_map(
                        existing.and_then(|e| e.key_id.as_deref()),
                        existing.and_then(|e| e.secret_nonce.as_deref()),
                        existing.and_then(|e| e.secret_ciphertext.as_deref()),
                        &aad(category.as_str(), &body.provider, &body.environment),
                    )
                    .map_err(|_| BuildError::Unreadable)?
            } else {
                BTreeMap::new()
            };
            let mut replaced = Vec::new();
            let mut removed = Vec::new();
            for (key, value) in &body.secrets {
                match value {
                    Some(v) if v.is_empty() => {
                        if merged.remove(key).is_some() {
                            removed.push(key.clone());
                        }
                    }
                    Some(v) => {
                        merged.insert(key.clone(), v.clone());
                        replaced.push(key.clone());
                    }
                    None => {
                        if merged.remove(key).is_some() {
                            removed.push(key.clone());
                        }
                    }
                }
            }
            settings::validate(
                category,
                &body.provider,
                &body.environment,
                &body.settings,
                &merged,
                release_env,
            )
            .map_err(BuildError::Validation)?;
            let empty = BTreeMap::new();
            let old_settings = existing.map(|e| &e.settings).unwrap_or(&empty);
            let changed_settings: Vec<String> = body
                .settings
                .keys()
                .chain(old_settings.keys())
                .filter(|k| old_settings.get(*k) != body.settings.get(*k))
                .cloned()
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .collect();
            // Re-seal only when there is anything to store; an empty map
            // produces no ciphertext and NULL key columns.
            let (ciphertext, nonce, key_id, hints) = if merged.is_empty() {
                (None, None, None, BTreeMap::new())
            } else {
                let sealed = keyring.seal(
                    &aad(category.as_str(), &body.provider, &body.environment),
                    &encode_secrets(&merged),
                );
                let spec = settings::provider_spec(category, &body.provider);
                let hints = merged
                    .iter()
                    .map(|(k, v)| {
                        let kind = spec
                            .as_ref()
                            .and_then(|s| s.fields.iter().find(|f| f.key == k))
                            .map(|f| f.kind)
                            .unwrap_or(FieldKind::Secret);
                        (k.clone(), settings::mask(kind, v))
                    })
                    .collect();
                (
                    Some(sealed.ciphertext),
                    Some(sealed.nonce.to_vec()),
                    Some(sealed.key_id),
                    hints,
                )
            };
            Ok(store::PreparedConfig {
                provider: body.provider,
                environment: body.environment,
                settings: body.settings,
                secret_hints: hints,
                secret_ciphertext: ciphertext,
                secret_nonce: nonce,
                key_id,
                changed_settings,
                secrets_replaced: replaced,
                secrets_removed: removed,
            })
        },
    )
    .await;
    match outcome {
        Ok(stored) => Json(IntegrationResponse {
            integration: view(&state, category, Some(&stored)),
            request_id: id.0,
        })
        .into_response(),
        Err(e) => map_store_error(e, id, |b| map_build_error(b, id)),
    }
}

#[utoipa::path(delete, path = "/api/v1/admin/integrations/{category}", responses((status = 200, body = IntegrationResponse)))]
pub async fn delete_integration(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Path(category): Path<String>,
) -> Response {
    if let Err(r) = perm(&state, user, id).await {
        return r;
    }
    let category = match category_or_404(&category, id) {
        Ok(c) => c,
        Err(r) => return *r,
    };
    match store::delete(&state.pool, category.as_str(), user.0).await {
        Ok(()) => Json(IntegrationResponse {
            integration: view(&state, category, None),
            request_id: id.0,
        })
        .into_response(),
        Err(e) => map_store_error(e, id, |_| unreachable!("no build step")),
    }
}

/// Run the read-only probe. The request happens outside any transaction;
/// results are applied only when the row is unchanged since the test began.
#[utoipa::path(post, path = "/api/v1/admin/integrations/{category}/test", responses((status = 200, body = IntegrationTestResponse)))]
pub async fn test_integration(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Path(category): Path<String>,
) -> Response {
    if let Err(r) = perm(&state, user, id).await {
        return r;
    }
    let category = match category_or_404(&category, id) {
        Ok(c) => c,
        Err(r) => return *r,
    };
    let Some(keyring) = state.integrations.keyring.as_ref() else {
        return err(
            "ENCRYPTION_KEY_UNAVAILABLE",
            StatusCode::SERVICE_UNAVAILABLE,
            id,
        );
    };
    let stored = match store::begin_test(&state.pool, category.as_str(), user.0).await {
        Ok(s) => s,
        Err(e) => return map_store_error(e, id, |_| unreachable!("no build step")),
    };
    let environment =
        Environment::from_upper(&stored.environment).unwrap_or(Environment::Development);
    let secrets = match keyring.open_map(
        stored.key_id.as_deref(),
        stored.secret_nonce.as_deref(),
        stored.secret_ciphertext.as_deref(),
        &aad(&stored.category, &stored.provider, &stored.environment),
    ) {
        Ok(s) => s,
        Err(_) => {
            return err(
                "INTEGRATION_SECRET_UNREADABLE",
                StatusCode::SERVICE_UNAVAILABLE,
                id,
            );
        }
    };
    let outcome = probe::run(
        category,
        &stored.provider,
        environment,
        &stored.settings,
        &secrets,
        state.integrations.transport.as_ref(),
    )
    .await;
    // Connectivity probe success is CONNECTION_VERIFIED only — never
    // VERIFIED/FLOW_VERIFIED. Real-flow verification (and therefore
    // verified_revision + LIVE enablement) requires provider drivers.
    let stored_status = if outcome.status == probe::Status::Verified {
        "CONNECTION_VERIFIED"
    } else {
        outcome.status.as_str()
    };
    match store::finish_test(
        &state.pool,
        category.as_str(),
        user.0,
        stored.revision,
        stored_status,
        outcome.code,
        &outcome.message,
    )
    .await
    {
        Ok(updated) => Json(IntegrationTestResponse {
            integration: view(&state, category, Some(&updated)),
            test: TestResult {
                status: outcome.status.as_str().to_owned(),
                code: outcome.code.to_owned(),
                message: outcome.message,
                mock: stored.provider == "mock",
                verified: outcome.status == probe::Status::Verified,
            },
            request_id: id.0,
        })
        .into_response(),
        Err(e) => map_store_error(e, id, |_| unreachable!("no build step")),
    }
}

#[utoipa::path(post, path = "/api/v1/admin/integrations/{category}/enablement", request_body = EnablementRequest, responses((status = 200, body = IntegrationResponse)))]
pub async fn set_enablement(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Path(category): Path<String>,
    body: Result<Json<EnablementRequest>, axum::extract::rejection::JsonRejection>,
) -> Response {
    if let Err(r) = perm(&state, user, id).await {
        return r;
    }
    let category = match category_or_404(&category, id) {
        Ok(c) => c,
        Err(r) => return *r,
    };
    let Json(body) = match body {
        Ok(b) => b,
        Err(_) => return err("INVALID_JSON", StatusCode::BAD_REQUEST, id),
    };
    match store::set_enabled(
        &state.pool,
        category.as_str(),
        user.0,
        body.enabled,
        body.confirm_live.unwrap_or(false),
        state.integrations.release_env,
    )
    .await
    {
        Ok(stored) => Json(IntegrationResponse {
            integration: view(&state, category, Some(&stored)),
            request_id: id.0,
        })
        .into_response(),
        Err(e) => map_store_error(e, id, |_| unreachable!("no build step")),
    }
}

/// Ops Console test-event: emits a synthetic analytics event through the
/// configured GA4 client. Honest about limits — send() is fire-and-forget,
/// so this reports "queued" not "delivered". 503 when analytics is not
/// configured; never fakes success.
#[utoipa::path(post, path = "/api/v1/admin/integrations/analytics/test-event", responses((status = 200, body = serde_json::Value)))]
pub async fn analytics_test_event(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
) -> Response {
    if let Err(r) = require_permission(&state, user, "integrations.manage", None, None, id).await {
        return r;
    }
    let Some(ga) = state.analytics.clone() else {
        return ApiError::response(
            "ANALYTICS_NOT_CONFIGURED",
            StatusCode::SERVICE_UNAVAILABLE,
            id,
        );
    };
    let mut ev = dr_integrations::analytics::AnalyticsEvent::new("ops_test_event", "api");
    ev.consent_state = "granted".into();
    ev.prop("source_detail", serde_json::json!("ops_console"));
    let client = ga.clone();
    tokio::spawn(async move { client.send(&ev).await });
    Json(serde_json::json!({
        "queued": true,
        "note": "fire-and-forget — delivery not confirmed",
        "request_id": id.0,
    }))
    .into_response()
}
