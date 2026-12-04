//! Verifier-side trust policy.
//!
//! Open-source code does not by itself establish trust in issuer keys. A verifier
//! accepts a proof only if its issuer, key and claim appear in the trust policy the
//! verifier was configured with. In production the policy would be published and
//! governed under a public trust framework; this prototype ships a demo policy.

use crate::{b64, Error};
use serde::{Deserialize, Serialize};
use zkryptium::bbsplus::keys::BBSplusPublicKey;

/// Signature suite identifier of issuer keys.
pub const ALG_BBS_BLS12381_SHA256: &str = "BBS-BLS12-381-SHA-256";

/// Lifecycle state of an issuer key.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum KeyStatus {
    /// The key may issue credentials and its proofs are accepted.
    #[default]
    Active,
    /// The key no longer issues credentials; proofs under it remain acceptable.
    Retired,
    /// The key is compromised or withdrawn; proofs under it are not acceptable.
    Revoked,
}

/// A public key of a trusted issuer.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct IssuerKey {
    /// Key identifier, unique per issuer.
    pub kid: String,
    /// Signature suite, currently always [`ALG_BBS_BLS12381_SHA256`].
    pub alg: String,
    /// Compressed BLS12-381 G2 public key, base64url.
    pub public_key: String,
    /// Lifecycle state.
    #[serde(default)]
    pub status: KeyStatus,
}

impl IssuerKey {
    pub(crate) fn decode(&self) -> Result<BBSplusPublicKey, Error> {
        if self.alg != ALG_BBS_BLS12381_SHA256 {
            return Err(Error::Crypto(format!("unsupported key algorithm {}", self.alg)));
        }
        Ok(BBSplusPublicKey::from_bytes(&b64::decode(&self.public_key)?)?)
    }
}

/// An issuer the verifier accepts, with the claims it is accredited for.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct TrustedIssuer {
    /// Stable issuer identifier (bound into every credential and proof).
    pub id: String,
    /// Human-readable issuer name.
    pub name: String,
    /// ISO 3166-1 alpha-2 jurisdiction of the trust framework accrediting the issuer.
    pub jurisdiction: String,
    /// True for mock/test issuers. Clients must label results from them as demo.
    #[serde(default)]
    pub demo: bool,
    /// Claim identifiers the issuer is accredited to attest.
    pub claims: Vec<String>,
    /// The issuer's keys.
    pub keys: Vec<IssuerKey>,
}

/// The set of issuers, keys and resolvers a client trusts.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct TrustPolicy {
    /// Policy format version.
    pub version: u32,
    /// Accepted issuers.
    pub issuers: Vec<TrustedIssuer>,
    /// Base URLs of resolvers the client queries for sealed proofs.
    #[serde(default)]
    pub resolvers: Vec<String>,
}

impl TrustPolicy {
    /// Parses a policy from JSON.
    pub fn from_json(json: &str) -> Result<Self, Error> {
        Ok(serde_json::from_str(json)?)
    }

    /// Finds an issuer by identifier.
    pub fn issuer(&self, id: &str) -> Option<&TrustedIssuer> {
        self.issuers.iter().find(|i| i.id == id)
    }

    /// Finds an issuer and one of its keys.
    pub fn issuer_key(&self, issuer: &str, kid: &str) -> Option<(&TrustedIssuer, &IssuerKey)> {
        let issuer = self.issuer(issuer)?;
        let key = issuer.keys.iter().find(|k| k.kid == kid)?;
        Some((issuer, key))
    }
}
