use dr_persistence::crypto::{b64url, b64url_decode, ct_eq, hmac_sha256};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Serialize, Deserialize)]
struct Claims {
    sub: Uuid,
    iat: i64,
    exp: i64,
    jti: Uuid,
    typ: String,
    /// Password version (forced-change tokens only).
    #[serde(default)]
    pwv: Option<i64>,
}

pub const ACCESS_TTL_SECS: i64 = 900;

pub fn sign_access(key: &[u8], user: Uuid) -> String {
    let now = chrono::Utc::now().timestamp();
    let claims = Claims {
        sub: user,
        iat: now,
        exp: now + ACCESS_TTL_SECS,
        jti: Uuid::new_v4(),
        typ: "access".into(),
        pwv: None,
    };
    let payload = b64url(&serde_json::to_vec(&claims).expect("claims serialize"));
    let sig = b64url(&hmac_sha256(key, payload.as_bytes()));
    format!("{payload}.{sig}")
}

fn decode_claims(key: &[u8], token: &str, typ: &str) -> Option<Claims> {
    let (payload, sig) = token.split_once('.')?;
    let expected = hmac_sha256(key, payload.as_bytes());
    let given = b64url_decode(sig)?;
    if !ct_eq(&expected, &given) {
        return None;
    }
    let claims: Claims = serde_json::from_slice(&b64url_decode(payload)?).ok()?;
    (claims.typ == typ && claims.exp > chrono::Utc::now().timestamp()).then_some(claims)
}

pub fn verify_access(key: &[u8], token: &str) -> Option<Uuid> {
    decode_claims(key, token, "access").map(|c| c.sub)
}

/// Short-lived token proving the first OTP factor passed for an admin login.
pub fn sign_factor(key: &[u8], user: Uuid, challenge: Uuid) -> String {
    let now = chrono::Utc::now().timestamp();
    let claims = Claims {
        sub: user,
        iat: now,
        exp: now + 300,
        jti: challenge,
        typ: "admin_factor".into(),
        pwv: None,
    };
    let payload = b64url(&serde_json::to_vec(&claims).expect("claims serialize"));
    let sig = b64url(&hmac_sha256(key, payload.as_bytes()));
    format!("{payload}.{sig}")
}

pub fn verify_factor(key: &[u8], token: &str) -> Option<(Uuid, Uuid)> {
    decode_claims(key, token, "admin_factor").map(|c| (c.sub, c.jti))
}

/// Ten-minute token authorising exactly one forced password change. `pwv`
/// is the password_updated_at epoch at issue time; the change endpoint
/// rejects the token once the stored version differs, so it is single-use.
pub fn sign_pw_change(key: &[u8], user: Uuid, pwv: i64) -> String {
    let now = chrono::Utc::now().timestamp();
    let claims = Claims {
        sub: user,
        iat: now,
        exp: now + 600,
        jti: Uuid::new_v4(),
        typ: "pw_change".into(),
        pwv: Some(pwv),
    };
    let payload = b64url(&serde_json::to_vec(&claims).expect("claims serialize"));
    let sig = b64url(&hmac_sha256(key, payload.as_bytes()));
    format!("{payload}.{sig}")
}

pub fn verify_pw_change(key: &[u8], token: &str) -> Option<(Uuid, i64)> {
    decode_claims(key, token, "pw_change").and_then(|c| c.pwv.map(|p| (c.sub, p)))
}

/// Signed media URLs: `sig = hmac(key, "media:{action}:{id}:{exp}")`.
pub fn media_signature(key: &[u8], action: &str, id: Uuid, exp: i64) -> String {
    b64url(&hmac_sha256(
        key,
        format!("media:{action}:{id}:{exp}").as_bytes(),
    ))
}

pub fn media_url_valid(key: &[u8], action: &str, id: Uuid, exp: i64, sig: &str) -> bool {
    if exp <= chrono::Utc::now().timestamp() {
        return false;
    }
    match b64url_decode(sig) {
        Some(given) => ct_eq(
            &hmac_sha256(key, format!("media:{action}:{id}:{exp}").as_bytes()),
            &given,
        ),
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn p1_token_roundtrip_and_tamper() {
        let key = b"test-signing-key-32-bytes-padded!!";
        let user = Uuid::new_v4();
        let token = sign_access(key, user);
        assert_eq!(verify_access(key, &token), Some(user));
        assert_eq!(
            verify_access(b"other-key-32-bytes-padded!!!!!!", &token),
            None
        );
        let tampered = format!("{token}x");
        assert_eq!(verify_access(key, &tampered), None);
        let exp = chrono::Utc::now().timestamp() + 300;
        let sig = media_signature(key, "download", user, exp);
        assert!(media_url_valid(key, "download", user, exp, &sig));
        assert!(!media_url_valid(key, "upload", user, exp, &sig));
        assert!(!media_url_valid(key, "download", user, exp - 400, &sig));
    }
}
