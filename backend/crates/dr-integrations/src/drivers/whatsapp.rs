//! WhatsApp Business Cloud API driver (Meta) — P3.
//! send_template posts to graph.facebook.com/{version}/{phone_number_id}/messages
//! with an approved template. Delivery-status webhooks are verified by the
//! caller over raw bytes (X-Hub-Signature-256 = HMAC-SHA256 of body with
//! app secret) — see webhook.rs helpers on the P0 branch; the raw-body
//! contract is identical here.
use crate::{ProviderError, WhatsAppSender};

pub struct MetaWhatsAppSender {
    phone_number_id: String,
    access_token: String,
    template_name: String,
    template_language: String,
    api_version: String,
    http: reqwest::Client,
}

impl MetaWhatsAppSender {
    pub fn new(
        phone_number_id: String,
        access_token: String,
        template_name: String,
        template_language: String,
    ) -> Self {
        Self {
            phone_number_id,
            access_token,
            template_name,
            template_language,
            api_version: "v21.0".into(),
            http: reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(15))
                .build()
                .unwrap_or_else(|_| reqwest::Client::new()),
        }
    }

    /// Build the exact request body for an approved template send —
    /// separated for unit testing without network.
    pub fn template_payload(&self, recipient: &str) -> serde_json::Value {
        serde_json::json!({
            "messaging_product": "whatsapp",
            "to": recipient,
            "type": "template",
            "template": {
                "name": self.template_name,
                "language": { "code": self.template_language },
            }
        })
    }
}

#[async_trait::async_trait]
impl WhatsAppSender for MetaWhatsAppSender {
    async fn send_template(&self, recipient: &str, _template: &str) -> Result<(), ProviderError> {
        let url = format!(
            "https://graph.facebook.com/{}/{}/messages",
            self.api_version, self.phone_number_id
        );
        let resp = self
            .http
            .post(&url)
            .bearer_auth(&self.access_token)
            .json(&self.template_payload(recipient))
            .send()
            .await
            .map_err(|_| ProviderError)?;
        if resp.status().is_success() {
            Ok(())
        } else {
            Err(ProviderError)
        }
    }
}
