//! Renewing a credential without signing in again.
//!
//! A credential is valid for one calendar month. Each month the wallet asks the
//! issuer for the next one, identifying itself with a renewal token it received at
//! enrollment and with a *renewal proof*: a proof, over a challenge the issuer just
//! chose, made with the credential being renewed and carrying a lasting pseudonym tag
//! scoped to the issuer.
//!
//! The tag is how the issuer keeps a person to one pseudonym at a time without
//! learning the pseudonym. Issuance is blind, so the issuer cannot see whether a
//! wallet committed to the same pseudonym as before. But the tag a wallet shows at
//! each renewal is the same for as long as the pseudonym is, and different once it
//! changed. The issuer counts the changes. The tag is scoped to the issuer and is
//! unrelated to every tag the pseudonym shows anywhere else.

use crate::credential::{Credential, IssuerSigningKey};
use crate::date::Date;
use crate::proof::{create_scoped_proof, ProofObject, Scope};
use crate::trust::TrustPolicy;
use crate::{b64, canon, Error, PROTOCOL_VERSION};
use subtle::ConstantTimeEq;

/// The context of renewal proofs addressed to `issuer`.
pub fn renewal_context(issuer: &str) -> String {
    format!("civic-proof/v1/renewal:{issuer}")
}

/// What an issuer learns from a valid renewal proof.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RenewalEvidence {
    /// The pseudonym's lasting tag toward this issuer.
    pub tag: String,
    /// First day of validity of the credential the proof was made with.
    pub valid_from: Date,
    /// The claim that credential attests.
    pub claim: String,
}

/// Holder: prove possession of `credential` to its issuer, over the issuer's
/// `challenge`. The credential may already have expired; that is the usual case for
/// a wallet that was not used for a while.
pub fn create_renewal_proof(challenge: &str, credential: &Credential, policy: &TrustPolicy) -> Result<ProofObject, Error> {
    // A lasting tag does not depend on the date, which only has to lie within the
    // credential's validity.
    create_scoped_proof(
        challenge,
        credential,
        policy,
        credential.valid_from,
        Some(&renewal_context(&credential.issuer)),
        Scope::Context,
    )
}

/// Issuer: check a renewal proof against the challenge it issued and its own key.
pub fn verify_renewal_proof(challenge: &str, proof: &ProofObject, key: &IssuerSigningKey) -> Result<RenewalEvidence, Error> {
    let expected_context = renewal_context(key.issuer());
    let digest = b64::encode(canon::digest(challenge));
    let acceptable = proof.v == PROTOCOL_VERSION
        && proof.canon == canon::TEXT_V1
        && proof.issuer == key.issuer()
        && proof.kid == key.kid()
        && proof.scope == Scope::Context
        && proof.context.as_deref() == Some(expected_context.as_str())
        && bool::from(digest.as_bytes().ct_eq(proof.digest.as_bytes()))
        && proof.verify_bbs(key.public());
    if !acceptable {
        return Err(Error::RenewalProof);
    }
    Ok(RenewalEvidence {
        tag: proof.nym.clone(),
        valid_from: proof.valid_from,
        claim: proof.claim.clone(),
    })
}
