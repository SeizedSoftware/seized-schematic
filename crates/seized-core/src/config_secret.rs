//! Passwords kept in the model (ADR-0183; spec ECM-025, ECA-042): encrypted and authenticated
//! with a key that is not in the model, so that a model file handed on gives none away.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use chacha20poly1305::aead::{Aead as _, KeyInit as _};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use sha2::{Digest as _, Sha256};

/// The variable naming the key; without it the program uses the key of the installation.
pub const KEY_VARIABLE: &str = "SEIZED_CONFIG_KEY";

/// What an encrypted value starts with, so that a later method can be told apart.
const MARK: &str = "x1:";
const NONCE: usize = 24;

fn cipher(key: &str) -> XChaCha20Poly1305 {
    // The key is any text; its hash has the length the cipher takes.
    let k: [u8; 32] = Sha256::digest(key.as_bytes()).into();
    XChaCha20Poly1305::new(&k.into())
}

/// A new key: 256 random bits as text.
pub fn new_key() -> String {
    // Two random identifiers hold 122 random bits each: their hash is no weaker.
    let mut h = Sha256::new();
    for _ in 0..3 {
        h.update(uuid::Uuid::new_v4().as_bytes());
    }
    BASE64.encode(h.finalize())
}

/// `text` encrypted with `key`; an empty one stays empty.
pub fn seal(key: &str, text: &str) -> Result<String, String> {
    if text.is_empty() {
        return Ok(String::new());
    }
    let mut nonce = [0u8; NONCE];
    nonce[..16].copy_from_slice(uuid::Uuid::new_v4().as_bytes());
    nonce[16..].copy_from_slice(&uuid::Uuid::new_v4().as_bytes()[..8]);
    let sealed = cipher(key)
        .encrypt(&XNonce::from(nonce), text.as_bytes())
        .map_err(|_| "The password cannot be encrypted")?;
    Ok(format!(
        "{MARK}{}",
        BASE64.encode([&nonce[..], &sealed].concat())
    ))
}

/// What `seal` encrypted. Without the key, or with another one, the password has to be entered
/// again.
pub fn open(key: Option<&str>, sealed: &str) -> Result<String, String> {
    if sealed.is_empty() {
        return Ok(String::new());
    }
    let elsewhere = || {
        format!(
            "Its password was encrypted on another computer: enter it again, or set {KEY_VARIABLE} \
             to the key used there"
        )
    };
    let bytes = sealed
        .strip_prefix(MARK)
        .and_then(|t| BASE64.decode(t).ok())
        .filter(|b| b.len() > NONCE)
        .ok_or("Its encrypted password is damaged: enter it again")?;
    let (nonce, body) = bytes.split_at(NONCE);
    let nonce: [u8; NONCE] = nonce.try_into().expect("split there");
    let plain = cipher(key.ok_or_else(elsewhere)?)
        .decrypt(&XNonce::from(nonce), body)
        .map_err(|_| elsewhere())?;
    String::from_utf8(plain).map_err(|_| elsewhere())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_password_opens_with_its_key_only() {
        let key = new_key();
        let a = seal(&key, "s3cret €").unwrap();
        assert!(!a.contains("s3cret"));
        assert_ne!(a, seal(&key, "s3cret €").unwrap(), "never twice the same");
        assert_eq!(open(Some(&key), &a).unwrap(), "s3cret €");
        assert!(open(Some(&new_key()), &a).unwrap_err().contains("another"));
        assert!(open(None, &a).unwrap_err().contains(KEY_VARIABLE));
        // A changed value is noticed, not decrypted into something else.
        let mut b = a.clone().into_bytes();
        let last = b.len() - 6;
        b[last] = if b[last] == b'A' { b'B' } else { b'A' };
        assert!(open(Some(&key), &String::from_utf8(b).unwrap()).is_err());
        assert_eq!(seal(&key, "").unwrap(), "");
        assert_eq!(open(None, "").unwrap(), "");
    }
}
