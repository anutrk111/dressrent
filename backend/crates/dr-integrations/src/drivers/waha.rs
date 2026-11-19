//! WAHA (WhatsApp HTTP API) text sender — OTP / operational messages only.
use crate::ProviderError;
use serde::Deserialize;

#[derive(Clone)]
pub struct WahaClient {
    base: String,
    api_key: String,
    pub session: String,
    http: reqwest::Client,
}

#[derive(Debug, Deserialize)]
struct SessionResponse {
    status: Option<String>,
}

impl WahaClient {
    pub fn from_env() -> Option<Self> {
        let base = std::env::var("WAHA_BASE_URL").ok()?;
        let api_key = std::env::var("WAHA_API_KEY").ok()?;
        if base.is_empty() || api_key.is_empty() {
            return None;
        }
        let session = std::env::var("WAHA_SESSION_NAME").unwrap_or_else(|_| "outfixx-main".into());
        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(30))
            .build()
            .ok()?;
        Some(Self {
            base: base.trim_end_matches('/').to_owned(),
            api_key,
            session,
            http,
        })
    }

    pub fn delay_bounds_ms() -> (u64, u64) {
        let min = std::env::var("WAHA_MESSAGE_DELAY_MIN_MS")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(5000)
            .clamp(1000, 120_000);
        let max = std::env::var("WAHA_MESSAGE_DELAY_MAX_MS")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(7000)
            .clamp(min, 120_000);
        (min, max)
    }

    /// Indian mobile `+91…` / 10-digit → `91XXXXXXXXXX@c.us`
    pub fn chat_id(mobile: &str) -> String {
        let digits: String = mobile.chars().filter(|c| c.is_ascii_digit()).collect();
        let e164 = if digits.len() == 10 {
            format!("91{digits}")
        } else {
            digits
        };
        format!("{e164}@c.us")
    }

    pub async fn session_status(&self) -> Result<String, ProviderError> {
        let url = format!("{}/api/sessions/{}", self.base, self.session);
        let resp = self
            .http
            .get(&url)
            .header("X-Api-Key", &self.api_key)
            .send()
            .await
            .map_err(|_| ProviderError)?;
        if !resp.status().is_success() {
            return Err(ProviderError);
        }
        let body: SessionResponse = resp.json().await.map_err(|_| ProviderError)?;
        Ok(body.status.unwrap_or_else(|| "UNKNOWN".into()))
    }

    /// Start or create the configured session. Never restarts a `WORKING` session.
    pub async fn ensure_session_started(&self) -> Result<String, ProviderError> {
        if let Ok(status) = self.session_status().await
            && status == "WORKING"
        {
            return Ok(status);
        }
        let create_url = format!("{}/api/sessions", self.base);
        let _ = self
            .http
            .post(&create_url)
            .header("X-Api-Key", &self.api_key)
            .header("content-type", "application/json")
            .json(&serde_json::json!({"name": self.session, "start": true}))
            .send()
            .await;
        let start_url = format!("{}/api/sessions/{}/start", self.base, self.session);
        let resp = self
            .http
            .post(&start_url)
            .header("X-Api-Key", &self.api_key)
            .send()
            .await
            .map_err(|_| ProviderError)?;
        if !resp.status().is_success() {
            return Err(ProviderError);
        }
        self.session_status().await
    }

    /// Pairing QR PNG bytes from WAHA (`format=image`).
    pub async fn auth_qr_png(&self) -> Result<Vec<u8>, ProviderError> {
        let url = format!("{}/api/{}/auth/qr?format=image", self.base, self.session);
        let resp = self
            .http
            .get(&url)
            .header("X-Api-Key", &self.api_key)
            .header("accept", "image/png")
            .send()
            .await
            .map_err(|_| ProviderError)?;
        if !resp.status().is_success() {
            return Err(ProviderError);
        }
        resp.bytes()
            .await
            .map(|b| b.to_vec())
            .map_err(|_| ProviderError)
    }

    pub async fn send_text(&self, chat_id: &str, text: &str) -> Result<String, ProviderError> {
        let url = format!("{}/api/sendText", self.base);
        let resp = self
            .http
            .post(&url)
            .header("X-Api-Key", &self.api_key)
            .json(&serde_json::json!({
                "session": self.session,
                "chatId": chat_id,
                "text": text,
            }))
            .send()
            .await
            .map_err(|_| ProviderError)?;
        if resp.status() == reqwest::StatusCode::TOO_MANY_REQUESTS {
            return Err(ProviderError);
        }
        if !resp.status().is_success() {
            return Err(ProviderError);
        }
        let v: serde_json::Value = resp.json().await.map_err(|_| ProviderError)?;
        Ok(v.get("id")
            .and_then(|x| x.as_str())
            .unwrap_or("ok")
            .to_owned())
    }
}
