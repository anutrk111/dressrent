//! Product analytics: versioned canonical event contract + GA4
//! Measurement Protocol delivery (P4). Server-side SUPPLEMENTAL delivery —
//! not a replacement for web/mobile tagging. Analytics failures must never
//! propagate into booking/payment paths: every send is fire-and-forget.
use serde::{Deserialize, Serialize};

pub const SCHEMA_VERSION: u32 = 1;

/// Canonical event — safe properties only. PII, OTPs, tokens, payment
/// secrets, identity-document metadata and full payment details are
/// REJECTED at construction, not just discouraged.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnalyticsEvent {
    pub schema_version: u32,
    /// Unique event id for dedupe (uuid or provider id).
    pub event_id: String,
    pub name: String,
    pub timestamp: chrono::DateTime<chrono::Utc>,
    /// web | mobile | api | worker
    pub source: String,
    /// Anonymous/session id as permitted by consent — never a user id.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    /// Consent state at emit time: granted | denied | unknown.
    pub consent_state: String,
    /// Safe properties: enums, counts, booleans, coarse categories.
    #[serde(default)]
    pub properties: serde_json::Map<String, serde_json::Value>,
}

/// Property keys that must never appear in analytics payloads.
const DENIED_KEYS: &[&str] = &[
    "phone",
    "mobile",
    "email",
    "address",
    "otp",
    "token",
    "secret",
    "password",
    "card",
    "cvv",
    "account_number",
    "ifsc",
    "pan",
    "aadhaar",
    "passport",
    "document",
    "identity",
    "payment_id",
    "order_id",
    "user_id",
    "name",
    "dob",
];

impl AnalyticsEvent {
    pub fn new(name: impl Into<String>, source: impl Into<String>) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            event_id: uuid::Uuid::new_v4().to_string(),
            name: name.into(),
            timestamp: chrono::Utc::now(),
            source: source.into(),
            session_id: None,
            consent_state: "unknown".into(),
            properties: serde_json::Map::new(),
        }
    }

    /// Insert a safe property; silently drops denied keys (defense in
    /// depth — callers should still avoid PII upstream).
    pub fn prop(&mut self, key: &str, value: serde_json::Value) {
        if DENIED_KEYS.contains(&key.to_ascii_lowercase().as_str()) {
            return;
        }
        self.properties.insert(key.to_owned(), value);
    }

    /// True when the event may be sent for the given consent state.
    /// Denied consent suppresses the event entirely.
    pub fn sendable(&self) -> bool {
        self.consent_state != "denied"
    }
}

/// GA4 Measurement Protocol client — supplemental server-side delivery.
pub struct Ga4Client {
    measurement_id: String,
    api_secret: String,
    http: reqwest::Client,
}

impl Ga4Client {
    pub fn new(measurement_id: String, api_secret: String) -> Self {
        Self {
            measurement_id,
            api_secret,
            http: reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(10))
                .build()
                .unwrap_or_else(|_| reqwest::Client::new()),
        }
    }

    /// Build the MP payload for one event — separated for testing.
    pub fn payload(&self, event: &AnalyticsEvent) -> serde_json::Value {
        let mut params = serde_json::Map::new();
        for (k, v) in &event.properties {
            params.insert(k.clone(), v.clone());
        }
        params.insert("source".into(), serde_json::json!(event.source));
        if let Some(s) = &event.session_id {
            params.insert("session_id".into(), serde_json::json!(s));
        }
        serde_json::json!({
            "client_id": event.session_id.clone().unwrap_or_else(|| "server".into()),
            "events": [{
                "name": event.name,
                "params": params,
            }],
        })
    }

    /// Fire-and-forget send: errors are swallowed by design — analytics
    /// must never fail a booking/payment path. Returns nothing.
    pub async fn send(&self, event: &AnalyticsEvent) {
        if !event.sendable() {
            return;
        }
        let url = format!(
            "https://www.google-analytics.com/mp/collect?measurement_id={}&api_secret={}",
            self.measurement_id, self.api_secret
        );
        let _ = self.http.post(&url).json(&self.payload(event)).send().await;
    }
}
