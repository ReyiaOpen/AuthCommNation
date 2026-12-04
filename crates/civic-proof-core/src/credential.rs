//! Holder credentials and their blind issuance.
//!
//! The credential is a BBS signature (BLS12-381, SHA-256 ciphersuite) over
//!
//! | # | message                         | chosen by | in proofs |
//! |---|---------------------------------|-----------|-----------|
//! | 0 | schema `civic-proof/credential/v1` | issuer | disclosed |
//! | 1 | claim identifier                | issuer    | disclosed |
//! | 2 | `valid_from` (`YYYY-MM-DD`)     | issuer    | disclosed |
//! | 3 | `valid_until` (`YYYY-MM-DD`)    | issuer    | disclosed |
//! | – | holder secret (32 random bytes) | holder, blind | hidden |
//!
//! The issuer identifier and key identifier are bound through the BBS header.
//!
//! The holder secret is committed to with the blind issuance protocol of
//! draft-irtf-cfrg-bbs-blind-signatures, so the issuer never sees it: possession of the
//! issuer's database is not enough to present a holder's credential.
//!
//! The issuer-chosen messages are deliberately identical for everyone enrolled in the
//! same validity period. They are the only credential data a proof discloses, so every
//! holder of that period is in one anonymity set.

use crate::date::Date;
use crate::trust::{TrustPolicy, ALG_BBS_BLS12381_SHA256};
use crate::{b64, claims, Error};
use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, ZeroizeOnDrop};
use zkryptium::bbsplus::commitment::{BlindFactor, Message};
use zkryptium::bbsplus::keys::{BBSplusPublicKey, BBSplusSecretKey};
use zkryptium::keys::pair::KeyPair;
use zkryptium::schemes::algorithms::BbsBls12381Sha256;
use zkryptium::schemes::generics::{BlindSignature, Commitment};

/// Schema identifier signed as the first credential message.
pub const CREDENTIAL_SCHEMA: &str = "civic-proof/credential/v1";

/// Number of issuer-chosen messages in a credential.
pub(crate) const ISSUER_MESSAGES: usize = 4;

/// Size of a blind commitment carrying exactly one committed message.
const COMMITMENT_BYTES: usize = 48 + 32 * 3;
const SIGNATURE_BYTES: usize = 80;
const HOLDER_SECRET_BYTES: usize = 32;

/// The BBS header binding issuer and key identifier into the signature.
pub(crate) fn bbs_header(issuer: &str, kid: &str) -> Vec<u8> {
    // Lengths are prefixed so that distinct (issuer, kid) pairs never collide.
    let mut h = b"civic-proof/v1/credential-header\n".to_vec();
    for part in [issuer, kid] {
        h.extend_from_slice(&(part.len() as u32).to_be_bytes());
        h.extend_from_slice(part.as_bytes());
    }
    h
}

/// The issuer-chosen messages of a credential, in signing order.
pub(crate) fn issuer_messages(claim: &str, valid_from: Date, valid_until: Date) -> Vec<Message> {
    vec![
        Message::hash(CREDENTIAL_SCHEMA.as_bytes()),
        Message::hash(claim.as_bytes()),
        Message::hash(valid_from.to_string().into_bytes()),
        Message::hash(valid_until.to_string().into_bytes()),
    ]
}

/// What the holder sends to the issuer to request a credential.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct IssuanceRequest {
    /// Commitment to the holder secret with its proof of correctness, base64url.
    pub commitment: String,
}

/// Secret state the holder keeps between requesting and receiving a credential.
#[derive(Serialize, Deserialize, Clone, Zeroize, ZeroizeOnDrop)]
#[serde(deny_unknown_fields)]
pub struct IssuanceState {
    holder_secret: String,
    prover_blind: String,
}

impl std::fmt::Debug for IssuanceState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("IssuanceState(<redacted>)")
    }
}

/// The issuer's answer to an [`IssuanceRequest`].
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct IssuanceResponse {
    /// Issuer identifier.
    pub issuer: String,
    /// Identifier of the issuer key that signed.
    pub kid: String,
    /// Attested claim.
    pub claim: String,
    /// First day of validity.
    pub valid_from: Date,
    /// Last day of validity.
    pub valid_until: Date,
    /// Blind BBS signature, base64url.
    pub signature: String,
}

/// A credential held in the user's wallet. Contains secrets: never publish it.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Credential {
    /// Issuer identifier.
    pub issuer: String,
    /// Identifier of the issuer key that signed.
    pub kid: String,
    /// Attested claim.
    pub claim: String,
    /// First day of validity.
    pub valid_from: Date,
    /// Last day of validity.
    pub valid_until: Date,
    pub(crate) signature: String,
    pub(crate) holder_secret: String,
    pub(crate) prover_blind: String,
}

impl std::fmt::Debug for Credential {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Credential")
            .field("issuer", &self.issuer)
            .field("kid", &self.kid)
            .field("claim", &self.claim)
            .field("valid_from", &self.valid_from)
            .field("valid_until", &self.valid_until)
            .finish_non_exhaustive()
    }
}

impl Drop for Credential {
    fn drop(&mut self) {
        self.signature.zeroize();
        self.holder_secret.zeroize();
        self.prover_blind.zeroize();
    }
}

/// Decoded secret parts of a credential, ready for proof generation.
pub(crate) struct CredentialSecrets {
    pub signature: [u8; SIGNATURE_BYTES],
    pub holder_message: Message,
    pub prover_blind: BlindFactor,
}

impl Credential {
    pub(crate) fn secrets(&self) -> Result<CredentialSecrets, Error> {
        Ok(CredentialSecrets {
            signature: b64::decode_array(&self.signature)?,
            holder_message: Message::hash(b64::decode_array::<HOLDER_SECRET_BYTES>(&self.holder_secret)?.to_vec()),
            prover_blind: BlindFactor::from_bytes(&b64::decode_array(&self.prover_blind)?)?,
        })
    }
}

/// Holder step 1: create a commitment to a fresh holder secret.
pub fn begin_issuance() -> Result<(IssuanceRequest, IssuanceState), Error> {
    let mut holder_secret = [0u8; HOLDER_SECRET_BYTES];
    crate::random_bytes(&mut holder_secret)?;
    let committed = [Message::hash(holder_secret.to_vec())];
    let (commitment, blind) = Commitment::<BbsBls12381Sha256>::commit(Some(&committed))?;
    let state = IssuanceState {
        holder_secret: b64::encode(holder_secret),
        prover_blind: b64::encode(blind.to_bytes()),
    };
    holder_secret.zeroize();
    Ok((
        IssuanceRequest {
            commitment: b64::encode(commitment.to_bytes()),
        },
        state,
    ))
}

/// Holder step 2: verify the issuer's response against the trust policy and assemble
/// the credential.
pub fn finish_issuance(state: &IssuanceState, response: &IssuanceResponse, policy: &TrustPolicy) -> Result<Credential, Error> {
    let (issuer, key) = policy.issuer_key(&response.issuer, &response.kid).ok_or(Error::UnknownIssuer)?;
    if !issuer.claims.iter().any(|c| c == &response.claim) {
        return Err(Error::ClaimNotAccredited);
    }
    if response.valid_from > response.valid_until {
        return Err(Error::IssuanceResponse);
    }
    let pk = key.decode()?;
    let credential = Credential {
        issuer: response.issuer.clone(),
        kid: response.kid.clone(),
        claim: response.claim.clone(),
        valid_from: response.valid_from,
        valid_until: response.valid_until,
        signature: response.signature.clone(),
        holder_secret: state.holder_secret.clone(),
        prover_blind: state.prover_blind.clone(),
    };
    let secrets = credential.secrets().map_err(|_| Error::IssuanceResponse)?;
    let signature = BlindSignature::<BbsBls12381Sha256>::from_bytes(&secrets.signature).map_err(|_| Error::IssuanceResponse)?;
    // A holder MUST verify the signature before using it: proofs generated from an
    // invalid signature are not guaranteed to be unlinkable.
    signature
        .verify_blind_sign(
            &pk,
            Some(&bbs_header(&credential.issuer, &credential.kid)),
            Some(&issuer_messages(&credential.claim, credential.valid_from, credential.valid_until)),
            Some(std::slice::from_ref(&secrets.holder_message)),
            Some(&secrets.prover_blind),
        )
        .map_err(|_| Error::IssuanceResponse)?;
    Ok(credential)
}

/// An issuer's signing key.
pub struct IssuerSigningKey {
    issuer: String,
    kid: String,
    sk: BBSplusSecretKey,
    pk: BBSplusPublicKey,
}

impl std::fmt::Debug for IssuerSigningKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("IssuerSigningKey")
            .field("issuer", &self.issuer)
            .field("kid", &self.kid)
            .finish_non_exhaustive()
    }
}

impl IssuerSigningKey {
    /// Derives the key pair deterministically from secret key material (≥ 32 bytes).
    pub fn from_seed(issuer: &str, kid: &str, seed: &[u8]) -> Result<Self, Error> {
        if seed.len() < 32 || issuer.is_empty() || kid.is_empty() {
            return Err(Error::Crypto("issuer key seed must be at least 32 bytes".into()));
        }
        let pair = KeyPair::<BbsBls12381Sha256>::generate(seed, Some(kid.as_bytes()), None)?;
        let (sk, pk) = pair.into_parts();
        Ok(Self {
            issuer: issuer.to_owned(),
            kid: kid.to_owned(),
            sk,
            pk,
        })
    }

    /// Issuer identifier.
    pub fn issuer(&self) -> &str {
        &self.issuer
    }

    /// Key identifier.
    pub fn kid(&self) -> &str {
        &self.kid
    }

    /// The public key as a trust-policy entry.
    pub fn public_key_entry(&self) -> crate::trust::IssuerKey {
        crate::trust::IssuerKey {
            kid: self.kid.clone(),
            alg: ALG_BBS_BLS12381_SHA256.to_owned(),
            public_key: b64::encode(self.pk.to_bytes()),
            status: crate::trust::KeyStatus::Active,
        }
    }

    /// Issues a credential for `claim` over the holder's commitment.
    ///
    /// The caller is responsible for having established the holder's eligibility
    /// (eID authentication, assurance level, attribute check, issuance limits).
    pub fn issue(&self, request: &IssuanceRequest, claim: &str, valid_from: Date, valid_until: Date) -> Result<IssuanceResponse, Error> {
        if claims::claim_info(claim).is_none() || valid_from > valid_until {
            return Err(Error::IssuanceRequest);
        }
        // Bound the untrusted input before any group operation: exactly one committed
        // message (the holder secret).
        let commitment = b64::decode(&request.commitment).map_err(|_| Error::IssuanceRequest)?;
        if commitment.len() != COMMITMENT_BYTES {
            return Err(Error::IssuanceRequest);
        }
        let signature = BlindSignature::<BbsBls12381Sha256>::blind_sign(
            &self.sk,
            &self.pk,
            Some(&commitment),
            Some(&bbs_header(&self.issuer, &self.kid)),
            Some(&issuer_messages(claim, valid_from, valid_until)),
        )
        .map_err(|_| Error::IssuanceRequest)?;
        Ok(IssuanceResponse {
            issuer: self.issuer.clone(),
            kid: self.kid.clone(),
            claim: claim.to_owned(),
            valid_from,
            valid_until,
            signature: b64::encode(signature.to_bytes()),
        })
    }
}
