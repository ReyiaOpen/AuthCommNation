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
//! | – | pseudonym secret                | holder and issuer together, blind | hidden |
//!
//! The issuer identifier and key identifier are bound through the BBS header.
//!
//! **One credential is one pseudonym.** The pseudonym secret is the sum of a part the
//! holder commits to blindly and a part the issuer adds, following
//! draft-irtf-cfrg-bbs-per-verifier-linkability. The issuer never learns it, so the
//! issuer's database is not enough to present a holder's credential; and the holder
//! cannot choose it, so nobody can aim for a particular pseudonym. Every proof made
//! with the credential shows a tag derived from this secret and the signing day (see
//! [`proof`](crate::proof)). How many pseudonyms a person can hold is the issuer's
//! issuance limit.
//!
//! The issuer-chosen messages are deliberately identical for everyone enrolled in the
//! same validity period. Apart from the day tag they are the only credential data a
//! proof discloses.

use crate::date::Date;
use crate::trust::{TrustPolicy, ALG_BBS_BLS12381_SHA256};
use crate::{b64, claims, Error};
use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, ZeroizeOnDrop};
use zkryptium::bbsplus::commitment::{BlindFactor, Message};
use zkryptium::bbsplus::keys::{BBSplusPublicKey, BBSplusSecretKey};
use zkryptium::bbsplus::pseudonym::{PseudonymSecret, VerifyFinalizeWithNymInput};
use zkryptium::keys::pair::KeyPair;
use zkryptium::schemes::algorithms::BbsBls12381Sha256;
use zkryptium::schemes::generics::{BlindSignature, Commitment};

/// Schema identifier signed as the first credential message.
pub const CREDENTIAL_SCHEMA: &str = "civic-proof/credential/v1";

/// Number of issuer-chosen messages in a credential.
pub(crate) const ISSUER_MESSAGES: usize = 4;

/// A credential carries exactly one pseudonym secret.
pub(crate) const NYM_VECTOR_LEN: usize = 1;

/// Size of a blind commitment to exactly one pseudonym secret and no other message.
const COMMITMENT_BYTES: usize = 48 + 32 * 3;
const SIGNATURE_BYTES: usize = 80;
const SCALAR_BYTES: usize = 32;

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
    /// Commitment to the holder's part of the pseudonym secret, with its proof of
    /// correctness, base64url.
    pub commitment: String,
}

/// Secret state the holder keeps between requesting and receiving a credential.
#[derive(Serialize, Deserialize, Clone, Zeroize, ZeroizeOnDrop)]
#[serde(deny_unknown_fields)]
pub struct IssuanceState {
    prover_nym: String,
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
    /// The issuer's part of the pseudonym secret, base64url. Useless without the
    /// holder's part.
    pub nym_entropy: String,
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
    pub(crate) nym_secret: String,
    /// The holder's part of the pseudonym secret, kept so that the next month's
    /// credential can carry the same pseudonym.
    pub(crate) prover_nym: String,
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
        self.nym_secret.zeroize();
        self.prover_nym.zeroize();
        self.prover_blind.zeroize();
    }
}

/// Decoded secret parts of a credential, ready for proof generation.
pub(crate) struct CredentialSecrets {
    pub signature: [u8; SIGNATURE_BYTES],
    pub nym_secret: PseudonymSecret,
    pub prover_blind: BlindFactor,
}

fn decode_scalar(encoded: &str) -> Result<PseudonymSecret, Error> {
    Ok(PseudonymSecret::from_bytes(&b64::decode_array::<SCALAR_BYTES>(encoded)?)?)
}

impl Credential {
    pub(crate) fn secrets(&self) -> Result<CredentialSecrets, Error> {
        Ok(CredentialSecrets {
            signature: b64::decode_array(&self.signature)?,
            nym_secret: decode_scalar(&self.nym_secret)?,
            prover_blind: BlindFactor::from_bytes(&b64::decode_array(&self.prover_blind)?)?,
        })
    }
}

/// Holder step 1 for a new pseudonym: commit to a fresh, random part of its secret.
pub fn begin_issuance() -> Result<(IssuanceRequest, IssuanceState), Error> {
    commit(PseudonymSecret::random())
}

/// Holder step 1 when renewing: commit again to the holder's part of the current
/// pseudonym, so that next month's credential carries the same pseudonym. The
/// commitment is freshly blinded and cannot be matched to the earlier one.
pub fn begin_renewal(credential: &Credential) -> Result<(IssuanceRequest, IssuanceState), Error> {
    commit(decode_scalar(&credential.prover_nym)?)
}

fn commit(prover_nym: PseudonymSecret) -> Result<(IssuanceRequest, IssuanceState), Error> {
    let (commitment, blind) = Commitment::<BbsBls12381Sha256>::commit_with_nym(None, vec![prover_nym.clone()])?;
    let state = IssuanceState {
        prover_nym: b64::encode(prover_nym.to_bytes()),
        prover_blind: b64::encode(blind.to_bytes()),
    };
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
    let malformed = |_| Error::IssuanceResponse;
    let signature_bytes: [u8; SIGNATURE_BYTES] = b64::decode_array(&response.signature).map_err(malformed)?;
    let signature = BlindSignature::<BbsBls12381Sha256>::from_bytes(&signature_bytes).map_err(|_| Error::IssuanceResponse)?;
    let prover_nym = decode_scalar(&state.prover_nym).map_err(malformed)?;
    let entropy = decode_scalar(&response.nym_entropy).map_err(malformed)?;
    let prover_blind = BlindFactor::from_bytes(&b64::decode_array(&state.prover_blind).map_err(malformed)?).map_err(|_| Error::IssuanceResponse)?;
    // A holder MUST verify the signature before using it: proofs generated from an
    // invalid signature are not guaranteed to be unlinkable. The same step combines
    // the holder's and the issuer's parts into the pseudonym secret.
    let nym_secrets = signature
        .verify_finalize_with_nym(
            &pk,
            vec![prover_nym],
            VerifyFinalizeWithNymInput {
                header: Some(&bbs_header(&response.issuer, &response.kid)),
                messages: &issuer_messages(&response.claim, response.valid_from, response.valid_until),
                blind_messages: &[],
                signer_nym_entropy: Some(&entropy),
                secret_prover_blind: Some(&prover_blind),
            },
        )
        .map_err(|_| Error::IssuanceResponse)?;
    let [nym_secret] = nym_secrets.as_slice() else {
        return Err(Error::IssuanceResponse);
    };
    Ok(Credential {
        issuer: response.issuer.clone(),
        kid: response.kid.clone(),
        claim: response.claim.clone(),
        valid_from: response.valid_from,
        valid_until: response.valid_until,
        signature: response.signature.clone(),
        nym_secret: b64::encode(nym_secret.to_bytes()),
        prover_nym: state.prover_nym.clone(),
        prover_blind: state.prover_blind.clone(),
    })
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

    pub(crate) fn public(&self) -> &BBSplusPublicKey {
        &self.pk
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
            revoked_on: None,
        }
    }

    /// Issues a credential for a **new pseudonym** over the holder's commitment.
    ///
    /// The caller is responsible for having established the holder's eligibility
    /// (eID authentication, assurance level, attribute check, pseudonym limits).
    pub fn issue(&self, request: &IssuanceRequest, claim: &str, valid_from: Date, valid_until: Date) -> Result<IssuanceResponse, Error> {
        // The issuer's own random part. A fresh one makes this a new pseudonym.
        self.sign(request, claim, valid_from, valid_until, PseudonymSecret::random())
    }

    /// Issues the next credential of an **existing pseudonym**: `nym_entropy` is the
    /// issuer's part from that pseudonym's earlier [`IssuanceResponse`]. The result
    /// carries the same pseudonym only if the holder also committed to the same part
    /// as before; the issuer cannot see whether it did, and finds out from the tag
    /// shown at the following renewal (see [`renewal`](crate::renewal)).
    pub fn reissue(&self, request: &IssuanceRequest, claim: &str, valid_from: Date, valid_until: Date, nym_entropy: &str) -> Result<IssuanceResponse, Error> {
        self.sign(
            request,
            claim,
            valid_from,
            valid_until,
            decode_scalar(nym_entropy).map_err(|_| Error::IssuanceRequest)?,
        )
    }

    fn sign(
        &self,
        request: &IssuanceRequest,
        claim: &str,
        valid_from: Date,
        valid_until: Date,
        nym_entropy: PseudonymSecret,
    ) -> Result<IssuanceResponse, Error> {
        if claims::claim_info(claim).is_none() || valid_from > valid_until {
            return Err(Error::IssuanceRequest);
        }
        // Bound the untrusted input before any group operation: a commitment to exactly
        // one pseudonym secret and nothing else.
        let commitment = b64::decode(&request.commitment).map_err(|_| Error::IssuanceRequest)?;
        if commitment.len() != COMMITMENT_BYTES {
            return Err(Error::IssuanceRequest);
        }
        let signature = BlindSignature::<BbsBls12381Sha256>::blind_sign_with_nym(
            &self.sk,
            &self.pk,
            Some(&commitment),
            NYM_VECTOR_LEN,
            Some(&bbs_header(&self.issuer, &self.kid)),
            &nym_entropy,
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
            nym_entropy: b64::encode(nym_entropy.to_bytes()),
        })
    }
}
