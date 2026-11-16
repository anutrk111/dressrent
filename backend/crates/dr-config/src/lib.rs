use std::collections::BTreeMap;
use thiserror::Error;

pub type Values = BTreeMap<String, String>;
#[derive(Clone)]
pub struct Config {
    values: Values,
    pub production: bool,
    env: String,
}
#[derive(Debug, Error)]
#[error("STARTUP_GUARD:{0}")]
pub struct ConfigError(pub &'static str);

impl Config {
    pub fn from_env(dev_routes: bool) -> Result<Self, ConfigError> {
        Self::parse(std::env::vars().collect(), dev_routes)
    }
    pub fn parse(values: Values, dev_routes: bool) -> Result<Self, ConfigError> {
        // APP_ENV is mandatory — a missing value must never silently become
        // development. Only the four named environments are accepted.
        let env = values
            .get("APP_ENV")
            .cloned()
            .ok_or(ConfigError("MISSING_ENV"))?;
        if !["development", "test", "staging", "production"].contains(&env.as_str()) {
            return Err(ConfigError("INVALID_ENV"));
        }
        let config = Self {
            production: env == "production",
            env: env.clone(),
            values,
        };
        // Staging uses the production provider guard as well.
        if config.production || env == "staging" {
            config.validate_release(dev_routes)?;
        }
        Ok(config)
    }
    pub fn get(&self, key: &str) -> Option<&str> {
        self.values
            .get(key)
            .map(String::as_str)
            .filter(|v| !v.trim().is_empty())
    }
    pub fn required(&self, key: &str) -> Result<&str, ConfigError> {
        self.get(key).ok_or(ConfigError("MISSING_SECRET"))
    }
    pub fn enabled(&self, key: &str) -> Result<bool, ConfigError> {
        match self
            .get(key)
            .unwrap_or("false")
            .to_ascii_lowercase()
            .as_str()
        {
            "true" | "on" | "1" => Ok(true),
            "false" | "off" | "0" => Ok(false),
            _ => Err(ConfigError("INVALID_BOOLEAN")),
        }
    }
    pub fn adapter(&self, provider: &str) -> &str {
        self.get(&format!("{provider}_ADAPTER")).unwrap_or("mock")
    }
    /// The validated APP_ENV value (never a silent default).
    pub fn env_name(&self) -> &str {
        &self.env
    }
    /// Staging enforces the same provider/startup guards as production.
    pub fn release_env(&self) -> bool {
        self.production || self.env == "staging"
    }
    fn validate_release(&self, dev_routes: bool) -> Result<(), ConfigError> {
        for p in ["OTP", "STORAGE", "PAYMENT", "PAYOUT", "WHATSAPP"] {
            if matches!(self.adapter(p), "mock" | "disabled") {
                return Err(ConfigError("MOCK_PROVIDER"));
            }
        }
        if self.enabled("FEATURE_TRYON")? && matches!(self.adapter("TRYON"), "mock" | "disabled") {
            return Err(ConfigError("MOCK_PROVIDER"));
        }
        if self.values.contains_key("OTP_FIXED_CODE") {
            return Err(ConfigError("FIXED_OTP"));
        }
        if self.enabled("DEV_AUTH_BYPASS")? || self.enabled("ALLOW_IMPERSONATION")? {
            return Err(ConfigError("AUTH_BYPASS"));
        }
        if dev_routes || self.enabled("ENABLE_TEST_ROUTES")? {
            return Err(ConfigError("TEST_ROUTES"));
        }
        for key in [
            "DATABASE_URL",
            "REDIS_URL",
            "TOKEN_SIGNING_KEY",
            "STORAGE_ACCESS_KEY",
            "STORAGE_SECRET_KEY",
            "OTP_SECRET",
            "GATEWAY_KEY",
            "GATEWAY_SECRET",
            "GATEWAY_WEBHOOK_SECRET",
            "PAYOUT_KEY",
            "WHATSAPP_TOKEN",
        ] {
            let secret = self.required(key)?;
            if secret.starts_with("dev_") || secret.starts_with("dev-") || secret == "changeme" {
                return Err(ConfigError("DEVELOPMENT_SECRET"));
            }
        }
        if self.required("TOKEN_SIGNING_KEY")?.len() < 32 {
            return Err(ConfigError("WEAK_SIGNING_KEY"));
        }
        let encryption = self.required("INTEGRATIONS_ENCRYPTION_KEY")?;
        if encryption.len() != 64 || !encryption.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(ConfigError("WEAK_ENCRYPTION_KEY"));
        }
        if encryption == self.required("TOKEN_SIGNING_KEY")? {
            return Err(ConfigError("ENCRYPTION_KEY_REUSED"));
        }
        if self.enabled("FEATURE_TRYON")? {
            self.required("TRYON_KEY")?;
        }
        // Until P1+ supplies durable decision lookup, all business actions fail closed.
        if self.get("ENABLED_ACTIONS").is_some() {
            return Err(ConfigError("UNCONFIRMED_ACTION"));
        }
        Ok(())
    }
}

/// Remove sensitive fields recursively. Logs otherwise use an explicit field allowlist.
pub fn redact(value: &serde_json::Value) -> serde_json::Value {
    match value {
        serde_json::Value::Object(map) => serde_json::Value::Object(
            map.iter()
                .map(|(key, v)| {
                    let lower = key.to_ascii_lowercase();
                    let sensitive = [
                        "otp",
                        "code",
                        "token",
                        "authorization",
                        "secret",
                        "password",
                        "signature",
                        "id_document",
                        "url",
                    ]
                    .iter()
                    .any(|part| lower.contains(part));
                    (
                        key.clone(),
                        if sensitive {
                            serde_json::Value::String("[REDACTED]".into())
                        } else {
                            redact(v)
                        },
                    )
                })
                .collect(),
        ),
        serde_json::Value::Array(items) => items.iter().map(redact).collect(),
        _ => value.clone(),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn valid() -> Values {
        let mut v = Values::new();
        v.insert("APP_ENV".into(), "production".into());
        for p in ["OTP", "STORAGE", "PAYMENT", "PAYOUT", "WHATSAPP"] {
            v.insert(format!("{p}_ADAPTER"), "real".into());
        }
        for k in [
            "DATABASE_URL",
            "REDIS_URL",
            "TOKEN_SIGNING_KEY",
            "STORAGE_ACCESS_KEY",
            "STORAGE_SECRET_KEY",
            "OTP_SECRET",
            "GATEWAY_KEY",
            "GATEWAY_SECRET",
            "GATEWAY_WEBHOOK_SECRET",
            "PAYOUT_KEY",
            "WHATSAPP_TOKEN",
        ] {
            v.insert(
                k.into(),
                "production-shaped-test-value-with-32-chars".into(),
            );
        }
        v.insert(
            "INTEGRATIONS_ENCRYPTION_KEY".into(),
            "0123456789abcdef".repeat(4),
        );
        v
    }
    #[test]
    fn p0_config_guard_rules() {
        assert!(Config::parse(valid(), false).is_ok());
        for (key, val, code) in [
            ("PAYMENT_ADAPTER", "mock", "MOCK_PROVIDER"),
            ("OTP_FIXED_CODE", "", "FIXED_OTP"),
            ("DEV_AUTH_BYPASS", "true", "AUTH_BYPASS"),
            ("ENABLE_TEST_ROUTES", "true", "TEST_ROUTES"),
            ("GATEWAY_KEY", "", "MISSING_SECRET"),
            ("GATEWAY_WEBHOOK_SECRET", "", "MISSING_SECRET"),
            (
                "GATEWAY_WEBHOOK_SECRET",
                "dev-webhook-secret",
                "DEVELOPMENT_SECRET",
            ),
            ("ENABLED_ACTIONS", "checkout", "UNCONFIRMED_ACTION"),
            ("INTEGRATIONS_ENCRYPTION_KEY", "", "MISSING_SECRET"),
            (
                "INTEGRATIONS_ENCRYPTION_KEY",
                "short",
                "WEAK_ENCRYPTION_KEY",
            ),
            (
                "INTEGRATIONS_ENCRYPTION_KEY",
                "not-hex-but-long-enough-padded-to-64-chars-0000000000",
                "WEAK_ENCRYPTION_KEY",
            ),
            (
                "INTEGRATIONS_ENCRYPTION_KEY",
                "production-shaped-test-value-with-32-chars",
                "WEAK_ENCRYPTION_KEY",
            ),
        ] {
            let mut v = valid();
            v.insert(key.into(), val.into());
            assert_eq!(Config::parse(v, false).err().unwrap().0, code);
        }
        assert_eq!(Config::parse(valid(), true).err().unwrap().0, "TEST_ROUTES");
        let mut v = valid();
        v.insert("TOKEN_SIGNING_KEY".into(), "0123456789abcdef".repeat(4));
        assert_eq!(
            Config::parse(v, false).err().unwrap().0,
            "ENCRYPTION_KEY_REUSED"
        );
    }
    #[test]
    fn app_env_is_required_and_validated() {
        // Missing APP_ENV fails closed — never defaults to development.
        let mut v = valid();
        v.remove("APP_ENV");
        assert_eq!(Config::parse(v, false).err().unwrap().0, "MISSING_ENV");
        // Invalid values rejected.
        for bad in ["prod", "PRODUCTION", "", "local"] {
            let mut v = valid();
            v.insert("APP_ENV".into(), bad.into());
            assert_eq!(Config::parse(v, false).err().unwrap().0, "INVALID_ENV");
        }
        // development/test skip the release guard; staging/production apply it.
        for (env, ok) in [
            ("development", true),
            ("test", true),
            ("staging", true), // valid() satisfies release guards
            ("production", true),
        ] {
            let mut v = valid();
            v.insert("APP_ENV".into(), env.into());
            let c = Config::parse(v, false).unwrap();
            assert_eq!(c.env_name(), env);
            assert_eq!(c.release_env(), env == "staging" || env == "production");
            assert!(ok);
        }
        // A mock adapter passes in development but fails the release guard.
        let mut v = valid();
        v.insert("APP_ENV".into(), "development".into());
        v.insert("PAYMENT_ADAPTER".into(), "mock".into());
        assert!(Config::parse(v, false).is_ok());
        let mut v = valid();
        v.insert("PAYMENT_ADAPTER".into(), "mock".into());
        assert_eq!(Config::parse(v, false).err().unwrap().0, "MOCK_PROVIDER");
    }
    #[test]
    fn p0_redaction_nested_fields() {
        let v=redact(&serde_json::json!({"otp":"123456","nested":{"authorization":"Bearer sensitive","id_document_url":"private"},"request_id":"safe"})).to_string();
        assert!(!v.contains("123456"));
        assert!(!v.contains("Bearer sensitive"));
        assert!(!v.contains("private"));
        assert!(v.contains("safe"));
    }
}
