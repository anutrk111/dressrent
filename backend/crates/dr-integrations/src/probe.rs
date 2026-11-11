//! Read-only connection probes. Only GET/HEAD requests can ever be issued;
//! bodies are never read and messages are built from our own constants plus
//! numeric HTTP status codes — never provider responses or credentials.
use async_trait::async_trait;
use base64::Engine;
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::time::Duration;

use crate::settings::{Category, Environment};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProbeMethod {
    Get,
    Head,
}
#[derive(Debug, Clone)]
pub struct ProbeRequest {
    pub method: ProbeMethod,
    pub url: String,
    pub headers: Vec<(String, String)>,
}
#[derive(Debug, Clone)]
pub struct ProbeResponse {
    pub status: u16,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransportError {
    Timeout,
    Unreachable,
}
#[async_trait]
pub trait Transport: Send + Sync {
    async fn send(&self, req: ProbeRequest) -> Result<ProbeResponse, TransportError>;
}

pub struct HttpTransport(reqwest::Client);
impl Default for HttpTransport {
    fn default() -> Self {
        Self::new()
    }
}
impl HttpTransport {
    pub fn new() -> Self {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .expect("reqwest client");
        Self(client)
    }
}
#[async_trait]
impl Transport for HttpTransport {
    async fn send(&self, req: ProbeRequest) -> Result<ProbeResponse, TransportError> {
        let mut builder = match req.method {
            ProbeMethod::Get => self.0.get(&req.url),
            ProbeMethod::Head => self.0.head(&req.url),
        };
        for (k, v) in &req.headers {
            builder = builder.header(k.as_str(), v.as_str());
        }
        match builder.send().await {
            Ok(resp) => Ok(ProbeResponse {
                status: resp.status().as_u16(),
            }),
            Err(e) if e.is_timeout() => Err(TransportError::Timeout),
            Err(_) => Err(TransportError::Unreachable),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Verified,
    Error,
    ConfiguredUntested,
}
impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Status::Verified => "VERIFIED",
            Status::Error => "ERROR",
            Status::ConfiguredUntested => "CONFIGURED_UNTESTED",
        }
    }
}
#[derive(Debug, Clone)]
pub struct TestOutcome {
    pub status: Status,
    pub code: &'static str,
    pub message: String,
    pub requests_sent: u32,
}
impl TestOutcome {
    fn verified(code: &'static str, message: &str, requests_sent: u32) -> Self {
        Self {
            status: Status::Verified,
            code,
            message: message.to_owned(),
            requests_sent,
        }
    }
    fn error(code: &'static str, message: String, requests_sent: u32) -> Self {
        Self {
            status: Status::Error,
            code,
            message,
            requests_sent,
        }
    }
    fn untested(code: &'static str, message: &str) -> Self {
        Self {
            status: Status::ConfiguredUntested,
            code,
            message: message.to_owned(),
            requests_sent: 0,
        }
    }
}

fn map_status(status: u16, requests_sent: u32) -> TestOutcome {
    match status {
        200 => TestOutcome::verified(
            "VERIFIED",
            "Provider accepted the credentials (read-only query; no order/payout created).",
            requests_sent,
        ),
        401 | 403 => TestOutcome::error(
            "AUTH_REJECTED",
            "Provider rejected the credentials (HTTP auth failure).".into(),
            requests_sent,
        ),
        429 => TestOutcome::error(
            "RATE_LIMITED",
            "Provider rate-limited the read-only check (HTTP 429).".into(),
            requests_sent,
        ),
        500..=599 => TestOutcome::error(
            "PROVIDER_UNAVAILABLE",
            format!("Provider unavailable (HTTP {status})."),
            requests_sent,
        ),
        other => TestOutcome::error(
            "UNEXPECTED_STATUS",
            format!("Provider returned HTTP {other}."),
            requests_sent,
        ),
    }
}
fn map_transport(e: TransportError, requests_sent: u32) -> TestOutcome {
    match e {
        TransportError::Timeout => TestOutcome::error(
            "TIMEOUT",
            "Provider did not respond in time.".into(),
            requests_sent,
        ),
        TransportError::Unreachable => TestOutcome::error(
            "UNREACHABLE",
            "Provider endpoint could not be reached.".into(),
            requests_sent,
        ),
    }
}

fn basic(key_id: &str, key_secret: &str) -> String {
    format!(
        "Basic {}",
        base64::engine::general_purpose::STANDARD.encode(format!("{key_id}:{key_secret}"))
    )
}

/// AWS SigV4 Authorization header value. Generic over method/path/query so it
/// can be verified against the published AWS test vector.
#[allow(clippy::too_many_arguments)]
pub fn sigv4_authorization(
    method: &str,
    host: &str,
    path: &str,
    query: &str,
    headers: &[(String, String)],
    access_key: &str,
    secret: &str,
    region: &str,
    service: &str,
    amz_date: &str,
) -> String {
    let mut signed: Vec<(String, String)> = headers
        .iter()
        .map(|(k, v)| (k.to_ascii_lowercase(), v.trim().to_owned()))
        .collect();
    if !signed.iter().any(|(k, _)| k == "host") {
        signed.push(("host".to_owned(), host.to_owned()));
    }
    signed.sort();
    let names: Vec<&str> = signed.iter().map(|(k, _)| k.as_str()).collect();
    let canonical_headers: String = signed.iter().map(|(k, v)| format!("{k}:{v}\n")).collect();
    let signed_names = names.join(";");
    let payload_hash = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
    let canonical_request =
        format!("{method}\n{path}\n{query}\n{canonical_headers}\n{signed_names}\n{payload_hash}");
    let scope = format!("{}/{region}/{service}/aws4_request", &amz_date[..8]);
    let string_to_sign = format!(
        "AWS4-HMAC-SHA256\n{amz_date}\n{scope}\n{}",
        hex(&Sha256::digest(canonical_request.as_bytes()))
    );
    let mut key = format!("AWS4{secret}").into_bytes();
    for part in [&amz_date[..8], region, service, "aws4_request"] {
        key = hmac(&key, part.as_bytes()).to_vec();
    }
    let signature = hex(&hmac(&key, string_to_sign.as_bytes()));
    format!(
        "AWS4-HMAC-SHA256 Credential={access_key}/{scope},SignedHeaders={signed_names},Signature={signature}"
    )
}
fn hmac(key: &[u8], msg: &[u8]) -> Vec<u8> {
    let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(key).expect("hmac key");
    mac.update(msg);
    mac.finalize().into_bytes().to_vec()
}
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn s3_probe_requests(
    settings: &BTreeMap<String, String>,
    secrets: &BTreeMap<String, String>,
) -> Option<Vec<ProbeRequest>> {
    let endpoint = settings.get("endpoint")?;
    let region = settings.get("region")?;
    let access_key = secrets.get("access_key_id")?;
    let secret = secrets.get("secret_access_key")?;
    let parsed = url::Url::parse(endpoint).ok()?;
    let path_style = settings.get("path_style").map(String::as_str) != Some("false");
    let amz_date = chrono::Utc::now().format("%Y%m%dT%H%M%SZ").to_string();
    let mut requests = Vec::new();
    for bucket in [
        settings.get("private_bucket")?,
        settings.get("catalog_bucket")?,
    ] {
        let (url, host, path) = if path_style {
            let base = endpoint.trim_end_matches('/');
            (
                format!("{base}/{bucket}"),
                parsed.host_str()?.to_owned(),
                format!("{}/{bucket}", parsed.path().trim_end_matches('/')),
            )
        } else {
            let host = format!("{bucket}.{}", parsed.host_str()?);
            (
                format!("{}://{host}/", parsed.scheme()),
                host,
                "/".to_owned(),
            )
        };
        let mut headers = vec![
            ("host".to_owned(), host.clone()),
            (
                "x-amz-content-sha256".to_owned(),
                "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855".to_owned(),
            ),
            ("x-amz-date".to_owned(), amz_date.clone()),
        ];
        if let Some(port) = parsed.port() {
            headers[0].1 = format!("{host}:{port}");
        }
        let auth = sigv4_authorization(
            "HEAD",
            &headers[0].1,
            &path,
            "",
            &headers,
            access_key,
            secret,
            region,
            "s3",
            &amz_date,
        );
        headers.push(("authorization".to_owned(), auth));
        requests.push(ProbeRequest {
            method: ProbeMethod::Head,
            url,
            headers,
        });
    }
    Some(requests)
}

/// Run the provider-appropriate read-only probe. `mock` and `other` never
/// send a request and can never reach VERIFIED.
pub async fn run(
    category: Category,
    provider: &str,
    _environment: Environment,
    settings: &BTreeMap<String, String>,
    secrets: &BTreeMap<String, String>,
    transport: &dyn Transport,
) -> TestOutcome {
    match provider {
        "mock" => TestOutcome::untested(
            "MOCK_NO_EXTERNAL_CHECK",
            "Mock adapter: no external request was made. This is not a provider verification.",
        ),
        "other" => TestOutcome::untested(
            "VERIFICATION_UNAVAILABLE",
            "Credentials saved; verification requires a selected provider and sandbox account. No request was sent.",
        ),
        "razorpay" | "razorpayx" => {
            let (Some(key_id), Some(key_secret)) =
                (secrets.get("key_id"), secrets.get("key_secret"))
            else {
                return TestOutcome::untested("VERIFICATION_UNAVAILABLE", "Missing credentials.");
            };
            let url = match provider {
                "razorpay" => "https://api.razorpay.com/v1/orders?count=1",
                _ => "https://api.razorpay.com/v1/contacts?count=1",
            };
            let req = ProbeRequest {
                method: ProbeMethod::Get,
                url: url.into(),
                headers: vec![("authorization".to_owned(), basic(key_id, key_secret))],
            };
            match transport.send(req).await {
                Ok(resp) => map_status(resp.status, 1),
                Err(e) => map_transport(e, 1),
            }
        }
        "s3_compatible" => {
            let _ = category;
            let Some(requests) = s3_probe_requests(settings, secrets) else {
                return TestOutcome::untested(
                    "VERIFICATION_UNAVAILABLE",
                    "Missing storage settings or credentials.",
                );
            };
            let mut sent = 0u32;
            for req in requests {
                sent += 1;
                match transport.send(req).await {
                    Ok(resp) => match resp.status {
                        200 => {}
                        404 => {
                            return TestOutcome::error(
                                "BUCKET_NOT_FOUND",
                                "A configured bucket was not found (HTTP 404).".into(),
                                sent,
                            );
                        }
                        403 => {
                            return TestOutcome::error(
                                "ACCESS_DENIED",
                                "Storage denied access (HTTP 403).".into(),
                                sent,
                            );
                        }
                        301 | 400 => {
                            return TestOutcome::error(
                                "WRONG_REGION_OR_ENDPOINT",
                                format!("Storage rejected the request (HTTP {}).", resp.status),
                                sent,
                            );
                        }
                        other => {
                            return TestOutcome::error(
                                "UNEXPECTED_STATUS",
                                format!("Provider returned HTTP {other}."),
                                sent,
                            );
                        }
                    },
                    Err(e) => return map_transport(e, sent),
                }
            }
            TestOutcome::verified(
                "VERIFIED",
                "Both buckets reachable (HEAD only; nothing uploaded).",
                sent,
            )
        }
        _ => TestOutcome::untested(
            "VERIFICATION_UNAVAILABLE",
            "No verification probe exists for this provider.",
        ),
    }
}
