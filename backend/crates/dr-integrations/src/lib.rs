use async_trait::async_trait;
use serde::{Deserialize, Serialize};

pub mod analytics;
pub mod connector;
pub mod drivers;
pub mod probe;
pub mod s3;
pub mod secret_box;
pub mod settings;
pub mod webhook;

#[derive(Debug, thiserror::Error)]
#[error("PROVIDER_UNAVAILABLE")]
pub struct ProviderError;
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Outcome {
    Pending,
    Succeeded,
    Failed,
    Unknown,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Receipt {
    pub reference: String,
    pub outcome: Outcome,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Capabilities {
    pub idempotency: bool,
    pub lookup: bool,
}

#[async_trait]
pub trait OtpSender: Send + Sync {
    async fn send(&self, recipient: &str, code: &str) -> Result<(), ProviderError>;
}
#[async_trait]
pub trait ObjectStore: Send + Sync {
    async fn put(&self, key: &str, bytes: Vec<u8>) -> Result<(), ProviderError>;
    async fn get(&self, key: &str) -> Result<Vec<u8>, ProviderError>;
    async fn delete(&self, key: &str) -> Result<(), ProviderError>;
}
#[async_trait]
pub trait PaymentGateway: Send + Sync {
    fn capabilities(&self) -> Capabilities;
    async fn create_order(&self, key: &str, paise: i64) -> Result<Receipt, ProviderError>;
    async fn lookup(&self, reference: &str) -> Result<Receipt, ProviderError>;
    async fn refund(&self, key: &str, paise: i64) -> Result<Receipt, ProviderError>;
}
#[async_trait]
pub trait PayoutProvider: Send + Sync {
    fn capabilities(&self) -> Capabilities;
    async fn pay(&self, key: &str, paise: i64) -> Result<Receipt, ProviderError>;
    async fn lookup(&self, reference: &str) -> Result<Receipt, ProviderError>;
}
#[async_trait]
pub trait WhatsAppSender: Send + Sync {
    async fn send_template(&self, recipient: &str, template: &str) -> Result<(), ProviderError>;
}
#[async_trait]
pub trait TryOnProvider: Send + Sync {
    /// `idempotency`: re-submitting the same input creates no second render.
    /// `lookup`: a previously accepted render can be reconciled by input.
    fn capabilities(&self) -> Capabilities;
    async fn render(&self, input: &str) -> Result<Receipt, ProviderError>;
    /// Reconcile a render by its request input (used after a lost response so
    /// a result accepted provider-side can still be found and later erased).
    async fn lookup(&self, input: &str) -> Result<Receipt, ProviderError>;
    async fn delete(&self, reference: &str) -> Result<(), ProviderError>;
}

/// In-memory test adapter. It performs no network IO and never logs recipients or codes.
/// Clone shares the same recorded state, so a test can observe calls made
/// through a `Providers` registry holding a clone.
#[derive(Clone, Default)]
pub struct MockProvider {
    objects: std::sync::Arc<std::sync::Mutex<std::collections::BTreeMap<String, Vec<u8>>>>,
    commands: std::sync::Arc<std::sync::Mutex<std::collections::BTreeMap<String, (i64, Receipt)>>>,
    lose: std::sync::Arc<std::sync::Mutex<std::collections::BTreeSet<String>>>,
    calls: std::sync::Arc<std::sync::Mutex<std::collections::BTreeMap<String, u32>>>,
}
impl MockProvider {
    fn command(&self, operation: &str, key: &str, amount: i64) -> Result<Receipt, ProviderError> {
        if amount <= 0 {
            return Err(ProviderError);
        }
        let key = format!("{operation}:{key}");
        *self
            .calls
            .lock()
            .map_err(|_| ProviderError)?
            .entry(key.clone())
            .or_default() += 1;
        let mut commands = self.commands.lock().map_err(|_| ProviderError)?;
        if let Some((previous, receipt)) = commands.get(&key) {
            return if *previous == amount {
                Ok(receipt.clone())
            } else {
                Err(ProviderError)
            };
        }
        let mut receipt = Receipt {
            reference: key.clone(),
            outcome: Outcome::Pending,
        };
        // Test injection: the provider EXECUTES the command but the response
        // is lost (timeout after provider-side success).
        if self.lose.lock().map_err(|_| ProviderError)?.remove(&key) {
            receipt.outcome = Outcome::Succeeded;
            commands.insert(key, (amount, receipt));
            return Err(ProviderError);
        }
        commands.insert(key, (amount, receipt.clone()));
        Ok(receipt)
    }
    /// Make the next `operation:key` command succeed provider-side while its
    /// response is lost to the caller.
    pub fn lose_response_for(&self, operation: &str, key: &str) {
        if let Ok(mut lose) = self.lose.lock() {
            lose.insert(format!("{operation}:{key}"));
        }
    }
    /// How many times the provider was asked to run `operation:key` (tests
    /// assert a retry never creates a second provider-side effect).
    pub fn call_count(&self, operation: &str, key: &str) -> u32 {
        self.calls
            .lock()
            .ok()
            .and_then(|c| c.get(&format!("{operation}:{key}")).copied())
            .unwrap_or(0)
    }
    /// Provider-side distinct commands created for an operation.
    pub fn command_count(&self, operation: &str) -> usize {
        self.commands
            .lock()
            .map(|c| {
                c.keys()
                    .filter(|k| k.starts_with(&format!("{operation}:")))
                    .count()
            })
            .unwrap_or(0)
    }
    pub fn set_outcome(&self, reference: &str, outcome: Outcome) -> Result<(), ProviderError> {
        let mut commands = self.commands.lock().map_err(|_| ProviderError)?;
        commands.get_mut(reference).ok_or(ProviderError)?.1.outcome = outcome;
        Ok(())
    }
    fn fetch(&self, reference: &str) -> Result<Receipt, ProviderError> {
        self.commands
            .lock()
            .map_err(|_| ProviderError)?
            .get(reference)
            .map(|(_, r)| r.clone())
            .ok_or(ProviderError)
    }
}
#[async_trait]
impl OtpSender for MockProvider {
    async fn send(&self, _: &str, _: &str) -> Result<(), ProviderError> {
        Ok(())
    }
}
#[async_trait]
impl WhatsAppSender for MockProvider {
    async fn send_template(&self, recipient: &str, template: &str) -> Result<(), ProviderError> {
        let key = format!("whatsapp:{recipient}:{template}");
        *self
            .calls
            .lock()
            .map_err(|_| ProviderError)?
            .entry(key.clone())
            .or_default() += 1;
        // Test injection: a dropped response simulates a transient channel fault.
        if self.lose.lock().map_err(|_| ProviderError)?.remove(&key) {
            return Err(ProviderError);
        }
        Ok(())
    }
}
#[async_trait]
impl ObjectStore for MockProvider {
    async fn put(&self, key: &str, bytes: Vec<u8>) -> Result<(), ProviderError> {
        self.objects
            .lock()
            .map_err(|_| ProviderError)?
            .insert(key.into(), bytes);
        Ok(())
    }
    async fn get(&self, key: &str) -> Result<Vec<u8>, ProviderError> {
        self.objects
            .lock()
            .map_err(|_| ProviderError)?
            .get(key)
            .cloned()
            .ok_or(ProviderError)
    }
    async fn delete(&self, key: &str) -> Result<(), ProviderError> {
        self.objects.lock().map_err(|_| ProviderError)?.remove(key);
        Ok(())
    }
}
#[async_trait]
impl PaymentGateway for MockProvider {
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            idempotency: true,
            lookup: true,
        }
    }
    async fn create_order(&self, key: &str, paise: i64) -> Result<Receipt, ProviderError> {
        self.command("order", key, paise)
    }
    async fn refund(&self, key: &str, paise: i64) -> Result<Receipt, ProviderError> {
        self.command("refund", key, paise)
    }
    async fn lookup(&self, reference: &str) -> Result<Receipt, ProviderError> {
        self.fetch(reference)
    }
}
#[async_trait]
impl PayoutProvider for MockProvider {
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            idempotency: true,
            lookup: true,
        }
    }
    async fn pay(&self, key: &str, paise: i64) -> Result<Receipt, ProviderError> {
        self.command("payout", key, paise)
    }
    async fn lookup(&self, reference: &str) -> Result<Receipt, ProviderError> {
        self.fetch(reference)
    }
}
#[async_trait]
impl TryOnProvider for MockProvider {
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            idempotency: true,
            lookup: true,
        }
    }
    async fn render(&self, input: &str) -> Result<Receipt, ProviderError> {
        self.command("tryon", input, 1)
    }
    async fn lookup(&self, input: &str) -> Result<Receipt, ProviderError> {
        self.fetch(&format!("tryon:{input}"))
    }
    async fn delete(&self, reference: &str) -> Result<(), ProviderError> {
        *self
            .calls
            .lock()
            .map_err(|_| ProviderError)?
            .entry(format!("tryon.delete:{reference}"))
            .or_default() += 1;
        self.commands
            .lock()
            .map_err(|_| ProviderError)?
            .remove(reference);
        Ok(())
    }
}

/// The adapters the worker dispatches against. One registry, one place to
/// select real adapters later; `validate_registry` + the dr-config startup
/// guard keep mocks out of production.
pub struct Providers {
    pub payment: std::sync::Arc<dyn PaymentGateway>,
    pub payout: std::sync::Arc<dyn PayoutProvider>,
    pub whatsapp: std::sync::Arc<dyn WhatsAppSender>,
    pub tryon: std::sync::Arc<dyn TryOnProvider>,
}
impl Providers {
    /// All-mock registry for development and deterministic tests.
    pub fn mock() -> Self {
        Self::of(std::sync::Arc::new(MockProvider::default()))
    }
    /// Registry whose every adapter is the given mock (tests observe calls).
    pub fn of(mock: std::sync::Arc<MockProvider>) -> Self {
        Self {
            payment: mock.clone(),
            payout: mock.clone(),
            whatsapp: mock.clone(),
            tryon: mock,
        }
    }
}
/// Prevent unimplemented real adapter names from being silently replaced with mocks.
pub fn validate_registry<'a>(
    adapters: impl IntoIterator<Item = &'a str>,
) -> Result<(), ProviderError> {
    if adapters
        .into_iter()
        .all(|a| matches!(a, "mock" | "disabled"))
    {
        Ok(())
    } else {
        Err(ProviderError)
    }
}
#[cfg(test)]
mod tests;
#[cfg(test)]
mod p0_tests {
    use super::*;
    #[tokio::test]
    async fn p0_mock_payment_idempotency_and_outcomes() {
        let p = MockProvider::default();
        let a = p.create_order("one", 100).await.unwrap();
        assert_eq!(a, p.create_order("one", 100).await.unwrap());
        assert!(p.create_order("one", 200).await.is_err());
        for outcome in [
            Outcome::Succeeded,
            Outcome::Succeeded,
            Outcome::Pending,
            Outcome::Unknown,
            Outcome::Failed,
        ] {
            p.set_outcome(&a.reference, outcome.clone()).unwrap();
            assert_eq!(
                PaymentGateway::lookup(&p, &a.reference)
                    .await
                    .unwrap()
                    .outcome,
                outcome
            );
        }
        assert!(p.refund("refund", -1).await.is_err());
        assert!(validate_registry(["unimplemented-real"]).is_err());
    }
    #[tokio::test]
    async fn p0_mock_storage_and_channels() {
        let p = MockProvider::default();
        p.put("a", vec![1]).await.unwrap();
        ObjectStore::delete(&p, "a").await.unwrap();
        OtpSender::send(&p, "recipient", "code").await.unwrap();
        p.send_template("recipient", "template").await.unwrap();
        let result = p.render("input").await.unwrap();
        TryOnProvider::delete(&p, &result.reference).await.unwrap();
        assert!(p.fetch(&result.reference).is_err());
        assert!(p.pay("payout", 1).await.is_ok());
    }
}
