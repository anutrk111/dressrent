//! Provider webhook verification over RAW request bytes — before any JSON
//! parsing. Drivers supply their documented algorithm; this module provides
//! the shared HMAC-SHA256 building block used by several providers.
use hmac::{Hmac, Mac};
use sha2::Sha256;

type HmacSha256 = Hmac<Sha256>;

/// Verify `signature` (hex) = HMAC-SHA256(secret, raw_body). Constant-time
/// comparison; returns false on malformed input — never panics.
pub fn verify_hmac_sha256_hex(secret: &[u8], raw_body: &[u8], signature_hex: &str) -> bool {
    let sig = match decode_hex(signature_hex.trim()) {
        Some(b) => b,
        None => return false,
    };
    let Ok(mut mac) = HmacSha256::new_from_slice(secret) else {
        return false;
    };
    mac.update(raw_body);
    mac.verify_slice(&sig).is_ok()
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

/// Extract a signature from a common header shape: `t=timestamp,v1=sig`.
/// Returns (timestamp, signature) when both parts are present.
pub fn parse_slack_style_header(header: &str) -> Option<(&str, &str)> {
    let mut ts = None;
    let mut sig = None;
    for part in header.split(',') {
        let mut kv = part.trim().splitn(2, '=');
        match (kv.next(), kv.next()) {
            (Some("t"), Some(v)) => ts = Some(v),
            (Some("v1"), Some(v)) => sig = Some(v),
            _ => {}
        }
    }
    ts.zip(sig)
}
