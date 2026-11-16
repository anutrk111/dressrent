//! Provider catalog, field validation, masking and release readiness.
//! Error codes are fixed strings and never embed submitted values.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use utoipa::ToSchema;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Category {
    Payment,
    Payout,
    Whatsapp,
    Storage,
    Tryon,
    Otp,
    /// SMS/notification-channel providers (distinct from WhatsApp).
    Notification,
    /// Server-side analytics delivery (e.g. GA4 Measurement Protocol).
    Analytics,
}
impl Category {
    pub const ALL: [Category; 8] = [
        Category::Payment,
        Category::Payout,
        Category::Whatsapp,
        Category::Storage,
        Category::Tryon,
        Category::Otp,
        Category::Notification,
        Category::Analytics,
    ];
    /// DB/JSON uppercase form.
    pub fn as_str(self) -> &'static str {
        match self {
            Category::Payment => "PAYMENT",
            Category::Payout => "PAYOUT",
            Category::Whatsapp => "WHATSAPP",
            Category::Storage => "STORAGE",
            Category::Tryon => "TRYON",
            Category::Otp => "OTP",
            Category::Notification => "NOTIFICATION",
            Category::Analytics => "ANALYTICS",
        }
    }
    pub fn from_upper(s: &str) -> Option<Self> {
        Some(match s {
            "PAYMENT" => Category::Payment,
            "PAYOUT" => Category::Payout,
            "WHATSAPP" => Category::Whatsapp,
            "STORAGE" => Category::Storage,
            "TRYON" => Category::Tryon,
            "OTP" => Category::Otp,
            "NOTIFICATION" | "SMS" => Category::Notification,
            "ANALYTICS" => Category::Analytics,
            _ => return None,
        })
    }
    /// Path segment form.
    pub fn from_path(s: &str) -> Option<Self> {
        Self::from_upper(&s.to_ascii_uppercase())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Environment {
    Development,
    Sandbox,
    Live,
}
impl Environment {
    pub fn as_str(self) -> &'static str {
        match self {
            Environment::Development => "DEVELOPMENT",
            Environment::Sandbox => "SANDBOX",
            Environment::Live => "LIVE",
        }
    }
    pub fn from_upper(s: &str) -> Option<Self> {
        Some(match s {
            "DEVELOPMENT" => Environment::Development,
            "SANDBOX" => Environment::Sandbox,
            "LIVE" => Environment::Live,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "UPPERCASE")]
pub enum FieldKind {
    Text,
    Url,
    Bool,
    Identifier,
    Secret,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct FieldSpec {
    pub key: &'static str,
    pub label: &'static str,
    pub kind: FieldKind,
    pub required: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<&'static str>,
}
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ProviderSpec {
    pub key: &'static str,
    pub label: &'static str,
    pub candidate: bool,
    pub environments: Vec<Environment>,
    pub fields: Vec<FieldSpec>,
    pub testable: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<&'static str>,
}

const fn field(
    key: &'static str,
    label: &'static str,
    kind: FieldKind,
    required: bool,
) -> FieldSpec {
    FieldSpec {
        key,
        label,
        kind,
        required,
        hint: None,
    }
}

pub fn providers(category: Category) -> Vec<ProviderSpec> {
    let mock = ProviderSpec {
        key: "mock",
        label: "Mock adapter (development only)",
        candidate: false,
        environments: vec![Environment::Development],
        fields: vec![],
        testable: false,
        note: None,
    };
    let mut out = vec![mock];
    match category {
        Category::Payment => out.push(ProviderSpec {
            key: "razorpay",
            label: "Razorpay (candidate)",
            candidate: true,
            environments: vec![Environment::Sandbox, Environment::Live],
            fields: vec![
                field("key_id", "Key ID", FieldKind::Identifier, true),
                field("key_secret", "Key secret", FieldKind::Secret, true),
                FieldSpec {
                    hint: Some(
                        "required before webhook ingestion is switched to this provider",
                    ),
                    ..field("webhook_secret", "Webhook secret", FieldKind::Secret, false)
                },
            ],
            testable: true,
            note: None,
        }),
        Category::Payout => out.push(ProviderSpec {
            key: "razorpayx",
            label: "RazorpayX (candidate)",
            candidate: true,
            environments: vec![Environment::Sandbox, Environment::Live],
            fields: vec![
                field("key_id", "Key ID", FieldKind::Identifier, true),
                field("key_secret", "Key secret", FieldKind::Secret, true),
                field(
                    "account_number",
                    "Account number",
                    FieldKind::Identifier,
                    true,
                ),
                FieldSpec {
                    hint: Some(
                        "required before webhook ingestion is switched to this provider",
                    ),
                    ..field("webhook_secret", "Webhook secret", FieldKind::Secret, false)
                },
            ],
            testable: true,
            note: None,
        }),
        Category::Storage => out.push(ProviderSpec {
            key: "s3_compatible",
            label: "S3-compatible (AWS S3, MinIO)",
            candidate: false,
            environments: vec![
                Environment::Development,
                Environment::Sandbox,
                Environment::Live,
            ],
            fields: vec![
                field("endpoint", "Endpoint", FieldKind::Url, true),
                field("region", "Region", FieldKind::Text, true),
                field("private_bucket", "Private bucket", FieldKind::Text, true),
                field("catalog_bucket", "Catalog bucket", FieldKind::Text, true),
                field("path_style", "Path-style URLs", FieldKind::Bool, false),
                field("access_key_id", "Access key ID", FieldKind::Identifier, true),
                field("secret_access_key", "Secret access key", FieldKind::Secret, true),
            ],
            testable: true,
            note: None,
        }),
        Category::Whatsapp => {
            out.push(ProviderSpec {
                key: "meta_whatsapp",
                label: "Meta WhatsApp Business Cloud API",
                candidate: false,
                environments: vec![Environment::Sandbox, Environment::Live],
                fields: vec![
                    field("phone_number_id", "Phone number ID", FieldKind::Identifier, true),
                    field("template_name", "Approved template name", FieldKind::Text, true),
                    field("template_language", "Template language code", FieldKind::Text, true),
                    field("access_token", "Access token", FieldKind::Secret, true),
                    field("app_secret", "App secret (webhook verify)", FieldKind::Secret, false),
                ],
                testable: true,
                note: Some(
                    "Requires an approved message template and a WhatsApp Business account; delivery-status webhook verified over raw body.",
                ),
            });
            out.push(ProviderSpec {
            key: "other",
            label: "Other — provider not selected",
            candidate: false,
            environments: vec![Environment::Sandbox, Environment::Live],
            fields: vec![
                field("provider_name", "Provider name", FieldKind::Text, true),
                field("api_base_url", "API base URL", FieldKind::Url, true),
                field("sender_id", "Sender ID", FieldKind::Text, false),
                field("api_token", "API token", FieldKind::Secret, true),
            ],
            testable: false,
            note: Some(
                "Provider not selected (docs/11); credentials can be stored but cannot be verified.",
            ),
            });
        }
        Category::Tryon => out.push(ProviderSpec {
            key: "other",
            label: "Other — provider not selected",
            candidate: false,
            environments: vec![Environment::Sandbox, Environment::Live],
            fields: vec![
                field("provider_name", "Provider name", FieldKind::Text, true),
                field("api_base_url", "API base URL", FieldKind::Url, true),
                field("api_key", "API key", FieldKind::Secret, true),
                field("consent_required", "Consent required", FieldKind::Bool, false),
                field("retention_days", "Output retention days", FieldKind::Text, false),
            ],
            testable: false,
            note: Some(
                "Provider not selected (docs/11); input restricted to owner FINALIZED TRYON_INPUT/PRIVATE media, quota + erasure enforced. Credentials can be stored but cannot be verified; no driver ships until a vendor is chosen.",
            ),
        }),
        Category::Otp => out.push(ProviderSpec {
            key: "other",
            label: "Other — provider not selected",
            candidate: false,
            environments: vec![Environment::Sandbox, Environment::Live],
            fields: vec![
                field("provider_name", "Provider name", FieldKind::Text, true),
                field("api_base_url", "API base URL", FieldKind::Url, true),
                FieldSpec {
                    hint: Some("Sender ID or DLT entity ID once the provider is onboarded"),
                    ..field("sender_id", "Sender ID", FieldKind::Text, false)
                },
                field("api_token", "API token", FieldKind::Secret, true),
            ],
            testable: false,
            note: Some(
                "SMS/OTP sender and DLT onboarding unverified (docs/11); credentials can be stored but cannot be verified.",
            ),
        }),
        Category::Notification => out.push(ProviderSpec {
            key: "generic_rest",
            label: "Custom REST connector (restricted)",
            candidate: false,
            environments: vec![Environment::Sandbox],
            fields: vec![
                field("base_url", "Base URL (https only)", FieldKind::Text, true),
                field("api_key", "API key", FieldKind::Secret, true),
            ],
            testable: true,
            note: Some(
                "Restricted declarative connector — low-risk notifications only; never for payments, payouts, OTP, or private media.",
            ),
        }),
        Category::Analytics => out.push(ProviderSpec {
            key: "ga4_measurement_protocol",
            label: "GA4 Measurement Protocol",
            candidate: false,
            environments: vec![Environment::Sandbox, Environment::Live],
            fields: vec![
                field("measurement_id", "Measurement ID", FieldKind::Identifier, true),
                field("api_secret", "API secret", FieldKind::Secret, true),
            ],
            testable: true,
            note: Some("Server-side supplemental delivery only — not a replacement for web/mobile tagging."),
        }),
    }
    out
}

pub fn provider_spec(category: Category, provider: &str) -> Option<ProviderSpec> {
    providers(category).into_iter().find(|p| p.key == provider)
}

/// Field-name → fixed code. Codes never contain submitted values.
pub type FieldErrors = BTreeMap<String, &'static str>;

fn valid_url(value: &str, environment: Environment) -> Result<(), &'static str> {
    let parsed = url::Url::parse(value).map_err(|_| "INVALID_URL")?;
    match parsed.scheme() {
        "https" => {}
        "http" if environment == Environment::Development => {}
        "http" => return Err("HTTPS_REQUIRED"),
        _ => return Err("INVALID_URL"),
    }
    if parsed.host_str().is_none()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.query().is_some()
        || parsed.fragment().is_some()
    {
        return Err("INVALID_URL");
    }
    Ok(())
}

fn valid_bucket(value: &str) -> bool {
    let len = value.len();
    (3..=63).contains(&len)
        && value
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'.' || b == b'-')
        && value
            .bytes()
            .next()
            .is_some_and(|b| b.is_ascii_alphanumeric())
        && value
            .bytes()
            .last()
            .is_some_and(|b| b.is_ascii_alphanumeric())
}

fn check_field(
    spec: &FieldSpec,
    provider: &str,
    environment: Environment,
    value: &str,
) -> Result<(), &'static str> {
    if value.len() > 2048 {
        return Err("TOO_LONG");
    }
    match spec.kind {
        FieldKind::Text => match spec.key {
            "region"
                if value.is_empty()
                    || value.len() > 32
                    || !value
                        .bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-') =>
            {
                return Err("INVALID_FORMAT");
            }
            "private_bucket" | "catalog_bucket" if !valid_bucket(value) => {
                return Err("INVALID_FORMAT");
            }
            "provider_name" if value.is_empty() || value.len() > 64 => {
                return Err("INVALID_FORMAT");
            }
            _ => {}
        },
        FieldKind::Url => valid_url(value, environment)?,
        FieldKind::Bool => {
            if !matches!(value, "true" | "false") {
                return Err("INVALID_FORMAT");
            }
        }
        FieldKind::Identifier => match spec.key {
            "key_id" if matches!(provider, "razorpay" | "razorpayx") => {
                if !(14..=64).contains(&value.len())
                    || !value
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'_')
                {
                    return Err("INVALID_FORMAT");
                }
                let prefix = match environment {
                    Environment::Sandbox => "rzp_test_",
                    Environment::Live => "rzp_live_",
                    Environment::Development => "",
                };
                if !value.starts_with(prefix) {
                    return Err("PREFIX_MISMATCH");
                }
            }
            "account_number"
                if !(8..=32).contains(&value.len())
                    || !value.bytes().all(|b| b.is_ascii_digit()) =>
            {
                return Err("INVALID_FORMAT");
            }
            "access_key_id"
                if !(3..=128).contains(&value.len())
                    || value.bytes().any(|b| b.is_ascii_whitespace()) =>
            {
                return Err("INVALID_FORMAT");
            }
            _ => {}
        },
        FieldKind::Secret => {}
    }
    Ok(())
}

/// Validate a proposed configuration. `settings` holds non-secret fields;
/// `secrets` is the merged final secret/identifier map (submitted + kept).
pub fn validate(
    category: Category,
    provider: &str,
    environment: &str,
    settings: &BTreeMap<String, String>,
    secrets: &BTreeMap<String, String>,
    release_env: bool,
) -> Result<(), FieldErrors> {
    let mut errors = FieldErrors::new();
    let Some(spec) = provider_spec(category, provider) else {
        errors.insert("provider".into(), "UNSUPPORTED_PROVIDER");
        return Err(errors);
    };
    if release_env && provider == "mock" {
        errors.insert("provider".into(), "MOCK_NOT_ALLOWED");
    }
    let Some(env) = Environment::from_upper(environment) else {
        errors.insert("environment".into(), "UNSUPPORTED_ENVIRONMENT");
        return Err(errors);
    };
    if release_env && env == Environment::Development {
        errors.insert("environment".into(), "DEVELOPMENT_NOT_ALLOWED");
    }
    if !spec.environments.contains(&env) {
        errors.insert("environment".into(), "UNSUPPORTED_ENVIRONMENT");
    }
    for spec_field in &spec.fields {
        let secret_kind = matches!(spec_field.kind, FieldKind::Identifier | FieldKind::Secret);
        if secret_kind {
            if settings.contains_key(spec_field.key) {
                errors.insert(format!("settings.{}", spec_field.key), "UNKNOWN_FIELD");
            }
            let value = secrets.get(spec_field.key);
            if spec_field.required && value.is_none_or(|v| v.is_empty()) {
                errors.insert(format!("secrets.{}", spec_field.key), "REQUIRED");
            }
            if let Some(v) = value.filter(|v| !v.is_empty())
                && let Err(code) = check_field(spec_field, provider, env, v)
            {
                errors.insert(format!("secrets.{}", spec_field.key), code);
            }
        } else {
            if secrets.contains_key(spec_field.key) {
                errors.insert(format!("secrets.{}", spec_field.key), "UNKNOWN_FIELD");
            }
            match settings.get(spec_field.key) {
                None if spec_field.required => {
                    errors.insert(format!("settings.{}", spec_field.key), "REQUIRED");
                }
                Some(v) => {
                    if let Err(code) = check_field(spec_field, provider, env, v) {
                        errors.insert(format!("settings.{}", spec_field.key), code);
                    }
                }
                None => {}
            }
        }
    }
    for key in settings.keys() {
        if !spec.fields.iter().any(|f| f.key == key) {
            errors.insert(format!("settings.{key}"), "UNKNOWN_FIELD");
        }
    }
    for key in secrets.keys() {
        if !spec.fields.iter().any(|f| f.key == key) {
            errors.insert(format!("secrets.{key}"), "UNKNOWN_FIELD");
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

/// Display masking: identifiers keep a recognizable prefix, secrets never do.
pub fn mask(kind: FieldKind, value: &str) -> String {
    match kind {
        FieldKind::Secret => "••••••••".into(),
        FieldKind::Identifier => {
            if value.len() <= 8 {
                return "••••".into();
            }
            let prefix = if let Some(p) = ["rzp_test_", "rzp_live_"]
                .into_iter()
                .find(|p| value.starts_with(p))
            {
                p.to_owned()
            } else {
                value.chars().take(2).collect()
            };
            let last: String = value
                .chars()
                .rev()
                .take(4)
                .collect::<String>()
                .chars()
                .rev()
                .collect();
            format!("{prefix}…{last}")
        }
        _ => value.to_owned(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Mode {
    None,
    Mock,
    Development,
    Sandbox,
    LiveUnverified,
    LiveVerified,
}
pub fn mode(
    provider: Option<&str>,
    environment: Option<Environment>,
    status: Option<&str>,
    revision: Option<i64>,
    verified_revision: Option<i64>,
) -> Mode {
    let (Some(provider), Some(env)) = (provider, environment) else {
        return Mode::None;
    };
    match env {
        Environment::Development if provider == "mock" => Mode::Mock,
        Environment::Development => Mode::Development,
        Environment::Sandbox => Mode::Sandbox,
        Environment::Live => {
            if status == Some("VERIFIED") && verified_revision == revision {
                Mode::LiveVerified
            } else {
                Mode::LiveUnverified
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct RowSummary {
    pub category: Category,
    pub provider: String,
    pub environment: Environment,
    pub status: String,
    pub enabled: bool,
    pub revision: i64,
    pub verified_revision: Option<i64>,
}

/// Release gate: every required category needs an enabled, verified LIVE row
/// on a real provider. Returns `INTEGRATION_NOT_READY:<CATEGORY>`.
pub fn release_ready(rows: &[RowSummary], feature_tryon: bool) -> Result<(), String> {
    let mut required = vec![
        Category::Payment,
        Category::Payout,
        Category::Whatsapp,
        Category::Storage,
        Category::Otp,
    ];
    if feature_tryon {
        required.push(Category::Tryon);
    }
    for category in required {
        let ok = rows.iter().any(|r| {
            r.category == category
                && r.enabled
                && r.provider != "mock"
                && r.environment == Environment::Live
                && r.status == "VERIFIED"
                && r.verified_revision == Some(r.revision)
        });
        if !ok {
            return Err(format!("INTEGRATION_NOT_READY:{}", category.as_str()));
        }
    }
    Ok(())
}
