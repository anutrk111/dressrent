//! S3-compatible object store driver (P2) — works with AWS S3 and MinIO.
//! Path-style URLs (endpoint/bucket/key) for MinIO compatibility.
//! SigV4 signing per request with the real payload hash.
use crate::{ObjectStore, ProviderError};
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};
use std::time::{SystemTime, UNIX_EPOCH};

pub struct S3Store {
    endpoint: String, // e.g. https://s3.ap-south-1.amazonaws.com or http://localhost:59000
    bucket: String,
    region: String,
    access_key: String,
    secret_key: String,
    http: reqwest::Client,
}

impl S3Store {
    pub fn new(
        endpoint: String,
        bucket: String,
        region: String,
        access_key: String,
        secret_key: String,
    ) -> Self {
        Self {
            endpoint: endpoint.trim_end_matches('/').to_string(),
            bucket,
            region,
            access_key,
            secret_key,
            http: reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(30))
                .build()
                .unwrap_or_else(|_| reqwest::Client::new()),
        }
    }

    fn amz_date(&self) -> String {
        // YYYYMMDDTHHMMSSZ
        let secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        // civil-from-days algorithm (no chrono dep needed for UTC stamp)
        let days = secs / 86400;
        let rem = secs % 86400;
        let (y, m, d) = civil_from_days(days as i64);
        format!(
            "{y:04}{m:02}{d:02}T{:02}{:02}{:02}Z",
            rem / 3600,
            (rem % 3600) / 60,
            rem % 60
        )
    }

    pub(crate) fn sign(
        &self,
        method: &str,
        url_path: &str,
        payload: &[u8],
        amz_date: &str,
    ) -> String {
        let host = url::Url::parse(&format!("{}{}", self.endpoint, url_path))
            .ok()
            .and_then(|u| u.host_str().map(str::to_owned))
            .unwrap_or_default();
        let payload_hash = hex(&Sha256::digest(payload));
        let canonical_headers = format!("host:{host}\nx-amz-date:{amz_date}\n");
        let signed_names = "host;x-amz-date";
        let canonical_request =
            format!("{method}\n{url_path}\n\n{canonical_headers}\n{signed_names}\n{payload_hash}");
        let scope = format!("{}/{}/{}/aws4_request", &amz_date[..8], self.region, "s3");
        let string_to_sign = format!(
            "AWS4-HMAC-SHA256\n{amz_date}\n{scope}\n{}",
            hex(&Sha256::digest(canonical_request.as_bytes()))
        );
        let mut key = format!("AWS4{}", self.secret_key).into_bytes();
        for part in [&amz_date[..8], &self.region, "s3", "aws4_request"] {
            key = hmac(&key, part.as_bytes()).to_vec();
        }
        let signature = hex(&hmac(&key, string_to_sign.as_bytes()));
        format!(
            "AWS4-HMAC-SHA256 Credential={}/{scope},SignedHeaders={signed_names},Signature={signature}",
            self.access_key
        )
    }

    async fn send(
        &self,
        method: reqwest::Method,
        key: &str,
        body: Option<Vec<u8>>,
    ) -> Result<reqwest::Response, ProviderError> {
        let path = format!("/{}/{}", self.bucket, key);
        let url = format!("{}{}", self.endpoint, path);
        let amz = self.amz_date();
        let payload = body.clone().unwrap_or_default();
        let auth = self.sign(method.as_str(), &path, &payload, &amz);
        let mut req = self
            .http
            .request(method, &url)
            .header("authorization", auth)
            .header("x-amz-date", &amz)
            .header("x-amz-content-sha256", hex(&Sha256::digest(&payload)));
        if let Some(b) = body {
            req = req.body(b);
        }
        req.send().await.map_err(|_| ProviderError)
    }
}

#[async_trait::async_trait]
impl ObjectStore for S3Store {
    async fn put(&self, key: &str, bytes: Vec<u8>) -> Result<(), ProviderError> {
        let resp = self.send(reqwest::Method::PUT, key, Some(bytes)).await?;
        if resp.status().is_success() {
            Ok(())
        } else {
            Err(ProviderError)
        }
    }
    async fn get(&self, key: &str) -> Result<Vec<u8>, ProviderError> {
        let resp = self.send(reqwest::Method::GET, key, None).await?;
        if !resp.status().is_success() {
            return Err(ProviderError);
        }
        resp.bytes()
            .await
            .map(|b| b.to_vec())
            .map_err(|_| ProviderError)
    }
    async fn delete(&self, key: &str) -> Result<(), ProviderError> {
        let resp = self.send(reqwest::Method::DELETE, key, None).await?;
        if resp.status().is_success() || resp.status().as_u16() == 404 {
            Ok(())
        } else {
            Err(ProviderError)
        }
    }
}

fn hmac(key: &[u8], msg: &[u8]) -> Vec<u8> {
    let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(key).expect("hmac key");
    mac.update(msg);
    mac.finalize().into_bytes().to_vec()
}
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
/// Howard Hinnant's civil-from-days — UTC calendar date from unix days.
fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as i64;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as i64;
    (if m <= 2 { y + 1 } else { y }, m, d)
}
