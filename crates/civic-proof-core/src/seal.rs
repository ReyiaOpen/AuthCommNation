//! Lookup identifier and proof sealing derived from the marker's reference secret.
//!
//! A resolver stores proofs so that markers can stay short. To keep the resolver from
//! becoming a registry of who said what, it only ever sees:
//!
//! * a *lookup identifier* – a one-way derivation of the reference secret, and
//! * a *sealed proof* – the proof object encrypted and authenticated under a key that
//!   is also derived from the reference secret.
//!
//! Someone holding only the resolver's database therefore learns neither the issuer,
//! the claim, the message digest nor the dates of any proof, and cannot test guesses
//! of short messages against stored digests. Whoever can read a published marker can
//! open its proof, which is exactly the audience the proof is meant for.
//!
//! Derivation (HKDF-SHA-256, salt `civic-proof/v1`, input the 16-byte secret):
//! `lookup = HKDF(info = "lookup", 16 bytes)`, `key = HKDF(info = "seal", 32 bytes)`.
//! Sealing is XChaCha20-Poly1305 with a random nonce:
//! `0x01 || nonce(24) || ciphertext+tag`, with the lookup identifier as associated data.

use crate::marker::SECRET_LEN;
use crate::{b64, Error};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use hkdf::Hkdf;
use sha2::Sha256;
use zeroize::Zeroize;

const SALT: &[u8] = b"civic-proof/v1";
const SEAL_VERSION: u8 = 0x01;
const NONCE_LEN: usize = 24;

/// Largest sealed proof a client should accept from, or send to, a resolver.
pub const MAX_SEALED_BYTES: usize = 4096;

fn derive(secret: &[u8; SECRET_LEN], info: &[u8], out: &mut [u8]) {
    Hkdf::<Sha256>::new(Some(SALT), secret).expand(info, out).expect("HKDF output length is valid");
}

fn lookup_bytes(secret: &[u8; SECRET_LEN]) -> [u8; 16] {
    let mut out = [0u8; 16];
    derive(secret, b"lookup", &mut out);
    out
}

/// The identifier under which the sealed proof is stored at a resolver.
pub fn lookup_id(secret: &[u8; SECRET_LEN]) -> String {
    b64::encode(lookup_bytes(secret))
}

/// Returns true if `id` has the shape of a lookup identifier.
pub fn is_lookup_id(id: &str) -> bool {
    id.len() == 22 && b64::decode_array::<16>(id).is_ok()
}

/// Seals `plaintext` under the key derived from the reference secret.
pub fn seal(secret: &[u8; SECRET_LEN], plaintext: &[u8]) -> Result<Vec<u8>, Error> {
    let mut key = [0u8; 32];
    derive(secret, b"seal", &mut key);
    let cipher = XChaCha20Poly1305::new((&key).into());
    key.zeroize();
    let mut nonce = [0u8; NONCE_LEN];
    crate::random_bytes(&mut nonce)?;
    let aad = lookup_bytes(secret);
    let ct = cipher
        .encrypt(&XNonce::from(nonce), Payload { msg: plaintext, aad: &aad })
        .map_err(|_| Error::Seal)?;
    let mut out = Vec::with_capacity(1 + NONCE_LEN + ct.len());
    out.push(SEAL_VERSION);
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&ct);
    Ok(out)
}

/// Opens a sealed proof with the key derived from the reference secret.
pub fn open(secret: &[u8; SECRET_LEN], sealed: &[u8]) -> Result<Vec<u8>, Error> {
    if sealed.len() < 1 + NONCE_LEN + 16 || sealed.len() > MAX_SEALED_BYTES || sealed[0] != SEAL_VERSION {
        return Err(Error::Seal);
    }
    let mut key = [0u8; 32];
    derive(secret, b"seal", &mut key);
    let cipher = XChaCha20Poly1305::new((&key).into());
    key.zeroize();
    let aad = lookup_bytes(secret);
    let nonce: [u8; NONCE_LEN] = sealed[1..1 + NONCE_LEN].try_into().map_err(|_| Error::Seal)?;
    cipher
        .decrypt(
            &XNonce::from(nonce),
            Payload {
                msg: &sealed[1 + NONCE_LEN..],
                aad: &aad,
            },
        )
        .map_err(|_| Error::Seal)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seal_roundtrip_and_tamper() {
        let secret = [7u8; SECRET_LEN];
        let sealed = seal(&secret, b"proof bytes").unwrap();
        assert_eq!(open(&secret, &sealed).unwrap(), b"proof bytes");
        // Randomized: two seals differ.
        assert_ne!(sealed, seal(&secret, b"proof bytes").unwrap());
        // Wrong secret, flipped bit, truncation and bad version all fail.
        assert!(open(&[8u8; SECRET_LEN], &sealed).is_err());
        let mut bad = sealed.clone();
        *bad.last_mut().unwrap() ^= 1;
        assert!(open(&secret, &bad).is_err());
        assert!(open(&secret, &sealed[..sealed.len() - 1]).is_err());
        let mut bad = sealed.clone();
        bad[0] = 2;
        assert!(open(&secret, &bad).is_err());
        assert!(open(&secret, &[]).is_err());
    }

    #[test]
    fn lookup_id_is_stable_and_one_way_shaped() {
        let id = lookup_id(&[7u8; SECRET_LEN]);
        assert!(is_lookup_id(&id));
        assert_eq!(id, lookup_id(&[7u8; SECRET_LEN]));
        assert_ne!(id, lookup_id(&[8u8; SECRET_LEN]));
        assert_ne!(id, b64::encode([7u8; SECRET_LEN]));
        assert!(!is_lookup_id("short"));
        assert!(!is_lookup_id("../../../../etc/passwd"));
    }
}
