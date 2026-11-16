//! Restricted declarative REST connector — SSRF-hardened.
//! Low-risk notification/analytics calls ONLY. Never used for payments,
//! payouts, OTP delivery, or private media (enforced by category allowlist).

/// Categories permitted for the generic REST connector.
pub const ALLOWED_CATEGORIES: &[&str] = &["NOTIFICATION", "ANALYTICS"];

/// Validate a connector base URL against SSRF rules. Returns Err on any
/// violation — callers must not proceed to fetch.
pub fn validate_rest_url(raw: &str) -> Result<(), &'static str> {
    let url = url::Url::parse(raw).map_err(|_| "INVALID_URL")?;
    if url.scheme() != "https" {
        return Err("HTTPS_ONLY");
    }
    let host = url.host_str().ok_or("INVALID_URL")?;
    // Reject obvious local/internal hostnames.
    let lower = host.to_ascii_lowercase();
    if lower == "localhost"
        || lower.ends_with(".local")
        || lower.ends_with(".internal")
        || lower == "metadata.google.internal"
    {
        return Err("FORBIDDEN_HOST");
    }
    // Reject literal private/link-local/multicast IPs — url::Host handles
    // bracketed IPv6 correctly (host_str keeps the brackets).
    match url.host() {
        Some(url::Host::Ipv4(ip)) if is_forbidden_ip(std::net::IpAddr::V4(ip)) => {
            return Err("FORBIDDEN_IP");
        }
        Some(url::Host::Ipv6(ip)) if is_forbidden_ip(std::net::IpAddr::V6(ip)) => {
            return Err("FORBIDDEN_IP");
        }
        _ => {}
    }
    Ok(())
}

fn is_forbidden_ip(ip: std::net::IpAddr) -> bool {
    use std::net::IpAddr;
    match ip {
        IpAddr::V4(v4) => {
            let o = v4.octets();
            o[0] == 0                       // 0.0.0.0/8
                || o[0] == 10               // private
                || o[0] == 127              // loopback
                || (o[0] == 169 && o[1] == 254) // link-local
                || (o[0] == 172 && (16..=31).contains(&o[1])) // private
                || (o[0] == 192 && o[1] == 168) // private
                || (o[0] == 100 && (64..=127).contains(&o[1])) // CGNAT
                || o[0] >= 224 // multicast/reserved
        }
        IpAddr::V6(v6) => {
            v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || (v6.segments()[0] & 0xffc0) == 0xfe80 // link-local
                || (v6.segments()[0] & 0xfe00) == 0xfc00 // unique-local
        }
    }
}

/// Build a validated probe request for the connector's health check.
/// The Transport contract is GET/HEAD-only today; real POST delivery lands
/// with the P3 notification drivers behind the same URL validation.
pub fn validated_probe_request(url: &str) -> Result<crate::probe::ProbeRequest, &'static str> {
    validate_rest_url(url)?;
    Ok(crate::probe::ProbeRequest {
        method: crate::probe::ProbeMethod::Get,
        url: url.to_string(),
        headers: vec![],
    })
}
