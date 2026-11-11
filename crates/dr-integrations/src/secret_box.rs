//! AES-256-GCM envelope for integration secrets. The AAD binds each
//! ciphertext to its (category, provider, environment) row context so a blob
//! cannot be replayed into a different row.
use ring::aead::{Aad, BoundKey, Nonce, NonceSequence, OpeningKey, SealingKey, UnboundKey};
use ring::error::Unspecified;
use ring::rand::{SecureRandom, SystemRandom};
use std::collections::BTreeMap;
use std::fmt;

#[derive(Debug, thiserror::Error)]
#[error("INVALID_KEY")]
pub struct KeyError;
#[derive(Debug, thiserror::Error)]
#[error("SECRET_UNREADABLE")]
pub struct SecretError;

pub struct Keyring {
    pub current: (String, [u8; 32]),
    pub previous: Option<(String, [u8; 32])>,
}
impl fmt::Debug for Keyring {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Keyring")
            .field("current_key_id", &self.current.0)
            .field("previous_key_id", &self.previous.as_ref().map(|(id, _)| id))
            .finish()
    }
}
fn parse_key(hex: &str) -> Result<[u8; 32], KeyError> {
    if hex.len() != 64 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(KeyError);
    }
    let mut key = [0u8; 32];
    for (i, b) in key.iter_mut().enumerate() {
        *b = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).map_err(|_| KeyError)?;
    }
    if key.iter().all(|&b| b == key[0]) {
        return Err(KeyError);
    }
    Ok(key)
}
impl Keyring {
    pub fn from_hex(id: &str, hex: &str, previous: Option<(&str, &str)>) -> Result<Self, KeyError> {
        let current = (id.to_owned(), parse_key(hex)?);
        let previous = previous
            .map(|(pid, phex)| parse_key(phex).map(|k| (pid.to_owned(), k)))
            .transpose()?;
        Ok(Self { current, previous })
    }
    /// AES-256-GCM seal with a fresh random nonce under the current key.
    pub fn seal(&self, aad: &[u8], plaintext: &[u8]) -> Sealed {
        let rng = SystemRandom::new();
        let mut nonce_bytes = [0u8; 12];
        rng.fill(&mut nonce_bytes).expect("system randomness");
        struct OneNonce(Option<Nonce>);
        impl NonceSequence for OneNonce {
            fn advance(&mut self) -> Result<Nonce, Unspecified> {
                self.0.take().ok_or(Unspecified)
            }
        }
        let unbound =
            UnboundKey::new(&ring::aead::AES_256_GCM, &self.current.1).expect("256-bit key");
        let mut sealing = SealingKey::new(
            unbound,
            OneNonce(Some(Nonce::assume_unique_for_key(nonce_bytes))),
        );
        let mut ciphertext = plaintext.to_vec();
        sealing
            .seal_in_place_append_tag(Aad::from(aad), &mut ciphertext)
            .expect("seal");
        Sealed {
            key_id: self.current.0.clone(),
            nonce: nonce_bytes,
            ciphertext,
        }
    }
    pub fn open(
        &self,
        key_id: &str,
        nonce: &[u8; 12],
        ciphertext: &[u8],
        aad: &[u8],
    ) -> Result<Vec<u8>, SecretError> {
        let key = if key_id == self.current.0 {
            &self.current.1
        } else if let Some((id, k)) = &self.previous
            && id == key_id
        {
            k
        } else {
            return Err(SecretError);
        };
        struct OneNonce(Option<Nonce>);
        impl NonceSequence for OneNonce {
            fn advance(&mut self) -> Result<Nonce, Unspecified> {
                self.0.take().ok_or(Unspecified)
            }
        }
        let unbound = UnboundKey::new(&ring::aead::AES_256_GCM, key).map_err(|_| SecretError)?;
        let mut opening = OpeningKey::new(
            unbound,
            OneNonce(Some(Nonce::assume_unique_for_key(*nonce))),
        );
        let mut data = ciphertext.to_vec();
        let plain = opening
            .open_in_place(Aad::from(aad), &mut data)
            .map_err(|_| SecretError)?;
        Ok(plain.to_vec())
    }
    /// Decrypt a stored secrets JSON map, or an empty map when no blob exists.
    pub fn open_map(
        &self,
        key_id: Option<&str>,
        nonce: Option<&[u8]>,
        ciphertext: Option<&[u8]>,
        aad: &[u8],
    ) -> Result<BTreeMap<String, String>, SecretError> {
        let (Some(key_id), Some(nonce), Some(ciphertext)) = (key_id, nonce, ciphertext) else {
            return Ok(BTreeMap::new());
        };
        let nonce: &[u8; 12] = nonce.try_into().map_err(|_| SecretError)?;
        let plain = self.open(key_id, nonce, ciphertext, aad)?;
        serde_json::from_slice(&plain).map_err(|_| SecretError)
    }
}

pub struct Sealed {
    pub key_id: String,
    pub nonce: [u8; 12],
    pub ciphertext: Vec<u8>,
}

/// Additional authenticated data binding a blob to its row context.
pub fn aad(category: &str, provider: &str, environment: &str) -> Vec<u8> {
    format!("dressrent:integration:{category}:{provider}:{environment}").into_bytes()
}

/// Serialize the plaintext payload: a sorted map of secret/identifier fields.
pub fn encode_secrets(secrets: &BTreeMap<String, String>) -> Vec<u8> {
    serde_json::to_vec(secrets).expect("BTreeMap<String,String> serializes")
}
