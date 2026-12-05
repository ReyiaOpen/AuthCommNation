//! Storage receipts: a resolver's signed statement of the day it first stored a proof.
//!
//! A credential is valid for a month, so almost every proof anyone looks at was made
//! with a credential that has since expired. Such a proof is still good if it can be
//! shown to have existed while the credential was valid. The signer's own date cannot
//! show that. A receipt can: it binds the stored bytes to a day, under a key the
//! verifier's trust policy lists.
//!
//! A receipt travels well. Kept with the message, its marker and the sealed proof, it
//! lets the message be verified years later without the resolver, for as long as the
//! verifier still accepts the key that signed it (see `spec/protocol.md`, "Verifying
//! years later").
//!
//! A receipt says when a proof was stored, on the resolver's word. It is not an
//! independent timestamp: a resolver that lied about the date, or whose key was
//! stolen, could backdate one.

use crate::date::Date;
use crate::trust::{KeyStatus, ReceiptKey, TrustPolicy, ALG_ED25519};
use crate::{b64, jcs, Error, PROTOCOL_VERSION};
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const RECEIPT_DOMAIN: &[u8] = b"civic-proof/v1/receipt\n";
const KEY_DOMAIN: &[u8] = b"civic-proof/v1/receipt-key\n";

/// A resolver's signed statement that it first stored a sealed proof on `stored_on`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Receipt {
    /// Protocol version (1).
    pub v: u32,
    /// Lookup identifier the proof is stored under.
    pub lookup: String,
    /// SHA-256 of the sealed proof, base64url.
    pub sealed_sha256: String,
    /// UTC day the resolver first stored it.
    pub stored_on: Date,
    /// Identifier of the resolver key that signed.
    pub kid: String,
    /// Ed25519 signature, base64url.
    pub sig: String,
}

impl Receipt {
    /// The bytes that are signed: a domain prefix and the RFC 8785 serialization of
    /// every member except `sig`.
    pub fn signed_bytes(&self) -> Vec<u8> {
        let stored_on = self.stored_on.to_string();
        let mut out = RECEIPT_DOMAIN.to_vec();
        out.push(b'{');
        for (key, value) in [
            ("kid", self.kid.as_str()),
            ("lookup", &self.lookup),
            ("sealed_sha256", &self.sealed_sha256),
            ("stored_on", &stored_on),
        ] {
            jcs::write_string(&mut out, key);
            out.push(b':');
            jcs::write_string(&mut out, value);
            out.push(b',');
        }
        out.extend_from_slice(format!("\"v\":{}}}", self.v).as_bytes());
        out
    }

    /// Serializes the receipt to JSON.
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("receipt serializes")
    }

    /// Parses a receipt from JSON, rejecting unknown fields.
    pub fn from_json(json: &[u8]) -> Result<Self, Error> {
        Ok(serde_json::from_slice(json)?)
    }
}

/// A resolver's receipt signing key.
pub struct ReceiptSigningKey {
    kid: String,
    key: SigningKey,
}

impl std::fmt::Debug for ReceiptSigningKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ReceiptSigningKey").field("kid", &self.kid).finish_non_exhaustive()
    }
}

impl ReceiptSigningKey {
    /// Derives the key deterministically from secret key material (≥ 32 bytes).
    pub fn from_seed(kid: &str, seed: &[u8]) -> Result<Self, Error> {
        if seed.len() < 32 || kid.is_empty() {
            return Err(Error::Crypto("receipt key seed must be at least 32 bytes".into()));
        }
        let secret: [u8; 32] = Sha256::new().chain_update(KEY_DOMAIN).chain_update(seed).finalize().into();
        Ok(Self {
            kid: kid.to_owned(),
            key: SigningKey::from_bytes(&secret),
        })
    }

    /// The public key as a trust-policy entry.
    pub fn public_key_entry(&self) -> ReceiptKey {
        ReceiptKey {
            kid: self.kid.clone(),
            alg: ALG_ED25519.to_owned(),
            public_key: b64::encode(self.key.verifying_key().to_bytes()),
            status: KeyStatus::Active,
        }
    }

    /// Signs a receipt for a sealed proof first stored on `stored_on`.
    pub fn sign(&self, lookup_id: &str, sealed: &[u8], stored_on: Date) -> Receipt {
        let mut receipt = Receipt {
            v: PROTOCOL_VERSION,
            lookup: lookup_id.to_owned(),
            sealed_sha256: b64::encode(Sha256::digest(sealed)),
            stored_on,
            kid: self.kid.clone(),
            sig: String::new(),
        };
        receipt.sig = b64::encode(self.key.sign(&receipt.signed_bytes()).to_bytes());
        receipt
    }
}

/// Returns the storage day a receipt vouches for, or `None` unless the receipt is
/// about exactly this sealed proof under this lookup identifier and is signed by a
/// receipt key the policy accepts (active or retired, not revoked).
pub fn receipt_date(receipt: &Receipt, lookup_id: &str, sealed: &[u8], policy: &TrustPolicy) -> Option<Date> {
    if receipt.v != PROTOCOL_VERSION || receipt.lookup != lookup_id || receipt.sealed_sha256 != b64::encode(Sha256::digest(sealed)) {
        return None;
    }
    let key = policy
        .receipt_key(&receipt.kid)
        .filter(|k| k.alg == ALG_ED25519 && k.status != KeyStatus::Revoked)?;
    let public = VerifyingKey::from_bytes(&b64::decode_array::<32>(&key.public_key).ok()?).ok()?;
    let signature = Signature::from_bytes(&b64::decode_array::<64>(&receipt.sig).ok()?);
    public.verify_strict(&receipt.signed_bytes(), &signature).ok()?;
    Some(receipt.stored_on)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> Date {
        Date::parse(s).unwrap()
    }

    fn policy(keys: Vec<ReceiptKey>) -> TrustPolicy {
        TrustPolicy {
            version: 1,
            issuers: vec![],
            resolvers: vec![],
            receipt_keys: keys,
        }
    }

    #[test]
    fn a_receipt_vouches_for_one_proof_one_slot_one_day() {
        let key = ReceiptSigningKey::from_seed("r1", &[7u8; 32]).unwrap();
        let accepted = policy(vec![key.public_key_entry()]);
        let receipt = key.sign("j3EHm65beAVu8jcRViNLjQ", b"sealed bytes", d("2026-12-04"));
        assert_eq!(
            receipt_date(&receipt, "j3EHm65beAVu8jcRViNLjQ", b"sealed bytes", &accepted),
            Some(d("2026-12-04"))
        );
        // It survives a round trip through JSON, which is how it is archived.
        let parsed = Receipt::from_json(receipt.to_json().as_bytes()).unwrap();
        assert_eq!(
            receipt_date(&parsed, "j3EHm65beAVu8jcRViNLjQ", b"sealed bytes", &accepted),
            Some(d("2026-12-04"))
        );

        // Other bytes, another slot, another day, another key: no evidence.
        assert_eq!(receipt_date(&receipt, "j3EHm65beAVu8jcRViNLjQ", b"other bytes", &accepted), None);
        assert_eq!(receipt_date(&receipt, "AAAAAAAAAAAAAAAAAAAAAA", b"sealed bytes", &accepted), None);
        let backdated = Receipt {
            stored_on: d("2026-11-04"),
            ..receipt.clone()
        };
        assert_eq!(receipt_date(&backdated, "j3EHm65beAVu8jcRViNLjQ", b"sealed bytes", &accepted), None);
        let other = ReceiptSigningKey::from_seed("r1", &[8u8; 32]).unwrap();
        assert_eq!(
            receipt_date(&receipt, "j3EHm65beAVu8jcRViNLjQ", b"sealed bytes", &policy(vec![other.public_key_entry()])),
            None
        );
        assert_eq!(receipt_date(&receipt, "j3EHm65beAVu8jcRViNLjQ", b"sealed bytes", &policy(vec![])), None);
        assert!(Receipt::from_json(br#"{"v":1,"lookup":"x","sealed_sha256":"y","stored_on":"2026-12-04","kid":"r1","sig":"z","extra":1}"#).is_err());
    }

    #[test]
    fn a_retired_key_still_vouches_and_a_revoked_one_does_not() {
        let key = ReceiptSigningKey::from_seed("r1", &[7u8; 32]).unwrap();
        let receipt = key.sign("j3EHm65beAVu8jcRViNLjQ", b"sealed", d("2026-12-04"));
        let with_status = |status| {
            policy(vec![ReceiptKey {
                status,
                ..key.public_key_entry()
            }])
        };
        // Years later the resolver has moved to a new key: old receipts keep their value.
        assert_eq!(
            receipt_date(&receipt, "j3EHm65beAVu8jcRViNLjQ", b"sealed", &with_status(KeyStatus::Retired)),
            Some(d("2026-12-04"))
        );
        assert_eq!(
            receipt_date(&receipt, "j3EHm65beAVu8jcRViNLjQ", b"sealed", &with_status(KeyStatus::Revoked)),
            None
        );
        assert!(ReceiptSigningKey::from_seed("r1", &[7u8; 31]).is_err());
    }
}
