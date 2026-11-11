use sha2::{Digest, Sha256};
use uuid::Uuid;

pub fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn sha256(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

/// RFC 2104 HMAC-SHA256. Keys are environment secrets; no key stretching needed.
pub fn hmac_sha256(key: &[u8], message: &[u8]) -> [u8; 32] {
    const BLOCK: usize = 64;
    let mut padded = [0u8; BLOCK];
    if key.len() > BLOCK {
        padded[..32].copy_from_slice(&sha256(key));
    } else {
        padded[..key.len()].copy_from_slice(key);
    }
    let mut inner_input = Vec::with_capacity(BLOCK + message.len());
    inner_input.extend(padded.iter().map(|b| b ^ 0x36));
    inner_input.extend_from_slice(message);
    let inner = sha256(&inner_input);
    let mut outer_input = Vec::with_capacity(BLOCK + 32);
    outer_input.extend(padded.iter().map(|b| b ^ 0x5c));
    outer_input.extend_from_slice(&inner);
    sha256(&outer_input)
}

pub fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
pub fn b64url(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 4 / 3 + 2);
    for chunk in bytes.chunks(3) {
        let n = chunk.iter().fold(0u32, |acc, b| (acc << 8) | u32::from(*b));
        let shift = 24 - 8 * chunk.len();
        let n = n << shift;
        for i in 0..chunk.len() + 1 {
            out.push(B64[((n >> (18 - 6 * i)) & 63) as usize] as char);
        }
    }
    out
}
pub fn b64url_decode(text: &str) -> Option<Vec<u8>> {
    let mut table = [255u8; 256];
    for (i, c) in B64.iter().enumerate() {
        table[*c as usize] = i as u8;
    }
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() * 3 / 4);
    for chunk in bytes.chunks(4) {
        let mut n = 0u32;
        for (i, c) in chunk.iter().enumerate() {
            let v = table[*c as usize];
            if v == 255 {
                return None;
            }
            n |= u32::from(v) << (18 - 6 * i);
        }
        let keep = chunk.len() - 1;
        // Data sits in the TOP bits of n regardless of chunk size — no shift.
        for i in 0..keep {
            out.push((n >> (16 - 8 * i)) as u8);
        }
    }
    Some(out)
}

pub fn random_token() -> String {
    let mut bytes = [0u8; 32];
    bytes[..16].copy_from_slice(Uuid::new_v4().as_bytes());
    bytes[16..].copy_from_slice(Uuid::new_v4().as_bytes());
    b64url(&bytes)
}

/// Six-digit OTP via unbiased byte rejection sampling.
pub fn random_otp() -> String {
    let mut code = String::with_capacity(6);
    while code.len() < 6 {
        for byte in Uuid::new_v4().as_bytes().iter().copied() {
            if byte < 250 && code.len() < 6 {
                code.push(char::from(b'0' + byte % 10));
            }
        }
    }
    code
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn p1_crypto_roundtrip_and_hmac() {
        let data = b"hello-dressrent";
        assert_eq!(b64url_decode(&b64url(data)).as_deref(), Some(&data[..]));
        // Every tail length: a final 2-char chunk once dropped the last byte.
        for len in 0..=64usize {
            let data: Vec<u8> = (0..len).map(|i| i as u8).collect();
            assert_eq!(
                b64url_decode(&b64url(&data)).as_deref(),
                Some(&data[..]),
                "roundtrip fails at len {len}"
            );
        }
        let key = b"key";
        let mac = hmac_sha256(key, data);
        // RFC 4231 test vector: key="key"(0x6b6579), msg="The quick brown fox jumps over the lazy dog"
        let known = hmac_sha256(b"key", b"The quick brown fox jumps over the lazy dog");
        assert_eq!(
            hex(&known),
            "f7bc83f430538424b13298e6aa6fb143ef4d59a14946175997479dbc2d1a3cd8"
        );
        assert!(ct_eq(&mac, &hmac_sha256(key, data)));
        assert!(!ct_eq(&mac, &hmac_sha256(b"other", data)));
        assert_eq!(random_token().len(), 43);
        let otp = random_otp();
        assert_eq!(otp.len(), 6);
        assert!(otp.bytes().all(|b| b.is_ascii_digit()));
    }
    fn hex(bytes: &[u8]) -> String {
        to_hex(bytes)
    }
}
