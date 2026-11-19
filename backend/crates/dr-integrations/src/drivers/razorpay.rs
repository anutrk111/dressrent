//! Razorpay payment driver (P1).
//! Docs: https://razorpay.com/docs — webhook signature is hex HMAC-SHA256 of
//! the RAW request body keyed by the webhook secret; checkout signature is
//! HMAC-SHA256("{order_id}|{payment_id}") keyed by the key secret.
//! Sandbox and LIVE share api.razorpay.com — environment is determined by
//! the key pair, not the host.
use hmac::{Hmac, Mac};
use sha2::Sha256;

type HmacSha256 = Hmac<Sha256>;

#[derive(Debug, thiserror::Error)]
pub enum RazorpayError {
    #[error("auth rejected")]
    Auth,
    #[error("rate limited")]
    RateLimited,
    #[error("provider server error")]
    Server,
    #[error("network/timeout")]
    Network,
    #[error("invalid response")]
    InvalidResponse,
    #[error("invalid signature")]
    BadSignature,
}

fn hmac_hex(key: &[u8], msg: &str) -> String {
    let mut mac = HmacSha256::new_from_slice(key).expect("hmac key");
    mac.update(msg.as_bytes());
    hex_lower(&mac.finalize().into_bytes())
}

fn hex_lower(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn decode_hex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok())
        .collect()
}

/// Verify `X-Razorpay-Signature` = hex HMAC-SHA256(webhook_secret, raw_body).
/// Call BEFORE parsing the body. Constant-time via hmac verify.
pub fn verify_webhook_signature(
    webhook_secret: &[u8],
    raw_body: &[u8],
    signature_hex: &str,
) -> bool {
    let Some(sig) = decode_hex(signature_hex.trim()) else {
        return false;
    };
    let Ok(mut mac) = HmacSha256::new_from_slice(webhook_secret) else {
        return false;
    };
    mac.update(raw_body);
    mac.verify_slice(&sig).is_ok()
}

/// Verify checkout signature = hex HMAC-SHA256(key_secret, "{order}|{payment}").
pub fn verify_payment_signature(
    key_secret: &[u8],
    order_id: &str,
    payment_id: &str,
    signature_hex: &str,
) -> bool {
    let expected = hmac_hex(key_secret, &format!("{order_id}|{payment_id}"));
    // constant-time-ish: compare decoded bytes
    match (decode_hex(signature_hex.trim()), decode_hex(&expected)) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

/// Razorpay order create request (amount in paise, currency INR).
#[derive(Debug, serde::Serialize)]
pub struct CreateOrderRequest {
    pub amount: i64,
    pub currency: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub receipt: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<serde_json::Value>,
}

#[derive(Debug, serde::Deserialize)]
pub struct OrderResponse {
    pub id: String,
    pub amount: i64,
    pub currency: String,
    pub status: String,
}

/// Minimal typed client — real network calls happen here; all provider
/// quirks stay inside this module.
pub struct RazorpayClient {
    key_id: String,
    key_secret: String,
    /// API base — overridable via RAZORPAY_BASE_URL for tests/local
    /// stubs only; dr-config rejects the variable in staging/prod.
    base_url: String,
    http: reqwest::Client,
}

impl RazorpayClient {
    pub fn new(key_id: String, key_secret: String) -> Self {
        let base_url = std::env::var("RAZORPAY_BASE_URL")
            .ok()
            .filter(|u| !u.trim().is_empty())
            .unwrap_or_else(|| "https://api.razorpay.com".into());
        Self::with_base_url(key_id, key_secret, base_url)
    }

    /// Explicit base URL — used by the API when AppState carries a
    /// test-only override; production always passes the default.
    pub fn with_base_url(key_id: String, key_secret: String, base_url: String) -> Self {
        Self {
            key_id,
            key_secret,
            base_url: base_url.trim_end_matches('/').to_string(),
            http: reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(15))
                .build()
                .unwrap_or_else(|_| reqwest::Client::new()),
        }
    }

    async fn post(
        &self,
        path: &str,
        body: &serde_json::Value,
    ) -> Result<serde_json::Value, RazorpayError> {
        let resp = self
            .http
            .post(format!("{}{path}", self.base_url))
            .basic_auth(&self.key_id, Some(&self.key_secret))
            .json(body)
            .send()
            .await
            .map_err(|_| RazorpayError::Network)?;
        match resp.status().as_u16() {
            200..=299 => resp
                .json()
                .await
                .map_err(|_| RazorpayError::InvalidResponse),
            401 | 403 => Err(RazorpayError::Auth),
            429 => Err(RazorpayError::RateLimited),
            s if s >= 500 => Err(RazorpayError::Server),
            _ => Err(RazorpayError::InvalidResponse),
        }
    }

    /// Create a provider order tied to our checkout session receipt.
    /// Returns the provider order id (order_...) for checkout handoff.
    pub async fn create_order(
        &self,
        amount_paise: i64,
        receipt: &str,
    ) -> Result<String, RazorpayError> {
        let body = serde_json::json!(CreateOrderRequest {
            amount: amount_paise,
            currency: "INR".into(),
            receipt: Some(receipt.to_string()),
            notes: None,
        });
        let v = self.post("/v1/orders", &body).await?;
        v.get("id")
            .and_then(|i| i.as_str())
            .map(str::to_string)
            .ok_or(RazorpayError::InvalidResponse)
    }

    /// Refund a captured payment. `receipt` = our business_ref — Razorpay
    /// dedupes on it, giving provider-side idempotency for retries.
    pub async fn refund(
        &self,
        payment_id: &str,
        amount_paise: i64,
        receipt: &str,
    ) -> Result<String, RazorpayError> {
        let body = serde_json::json!({
            "amount": amount_paise,
            "receipt": receipt,
        });
        let v = self
            .post(&format!("/v1/payments/{payment_id}/refund"), &body)
            .await?;
        v.get("id")
            .and_then(|i| i.as_str())
            .map(str::to_string)
            .ok_or(RazorpayError::InvalidResponse)
    }

    /// Fetch a payment by id — used for reconciliation after lost responses.
    pub async fn fetch_payment(
        &self,
        payment_id: &str,
    ) -> Result<serde_json::Value, RazorpayError> {
        let resp = self
            .http
            .get(format!("{}/v1/payments/{payment_id}", self.base_url))
            .basic_auth(&self.key_id, Some(&self.key_secret))
            .send()
            .await
            .map_err(|_| RazorpayError::Network)?;
        match resp.status().as_u16() {
            200..=299 => resp
                .json()
                .await
                .map_err(|_| RazorpayError::InvalidResponse),
            401 | 403 => Err(RazorpayError::Auth),
            429 => Err(RazorpayError::RateLimited),
            s if s >= 500 => Err(RazorpayError::Server),
            _ => Err(RazorpayError::InvalidResponse),
        }
    }
}

/// Async resolver: business_ref -> provider payment id.
#[allow(clippy::type_complexity)]
pub type PaymentResolver = std::sync::Arc<
    dyn Fn(
            String,
        )
            -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<String, ()>> + Send>>
        + Send
        + Sync,
>;

/// PaymentGateway impl backed by RazorpayClient. `payment_ref` resolution:
/// the trait's `key` is our business_ref; the provider payment id is looked
/// up by the caller-supplied resolver (DB-backed in production wiring).
pub struct RazorpayGateway {
    pub client: RazorpayClient,
    /// Resolves business_ref -> provider payment id ("pay_...").
    pub resolve_payment: PaymentResolver,
}

#[async_trait::async_trait]
impl crate::PaymentGateway for RazorpayGateway {
    fn capabilities(&self) -> crate::Capabilities {
        crate::Capabilities {
            idempotency: true, // receipt = business_ref dedupes provider-side
            lookup: true,      // fetch_payment reconciles by provider id
        }
    }
    async fn create_order(
        &self,
        key: &str,
        paise: i64,
    ) -> Result<crate::Receipt, crate::ProviderError> {
        let id = self
            .client
            .create_order(paise, key)
            .await
            .map_err(|_| crate::ProviderError)?;
        Ok(crate::Receipt {
            reference: id,
            outcome: crate::Outcome::Pending,
        })
    }
    async fn lookup(&self, reference: &str) -> Result<crate::Receipt, crate::ProviderError> {
        let v = self
            .client
            .fetch_payment(reference)
            .await
            .map_err(|_| crate::ProviderError)?;
        let status = v["status"].as_str().unwrap_or("");
        let outcome = match status {
            "captured" => crate::Outcome::Succeeded,
            "failed" => crate::Outcome::Failed,
            _ => crate::Outcome::Pending,
        };
        Ok(crate::Receipt {
            reference: reference.to_string(),
            outcome,
        })
    }
    async fn refund(&self, key: &str, paise: i64) -> Result<crate::Receipt, crate::ProviderError> {
        let payment_id = (self.resolve_payment)(key.to_string())
            .await
            .map_err(|_| crate::ProviderError)?;
        let id = self
            .client
            .refund(&payment_id, paise, key)
            .await
            .map_err(|_| crate::ProviderError)?;
        Ok(crate::Receipt {
            reference: id,
            outcome: crate::Outcome::Pending,
        })
    }
}
