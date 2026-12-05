//! Verification results.
//!
//! Verification is a total function: every input maps to exactly one [`Status`].
//! "Unavailable" and "unverified" are deliberately distinct from "invalid" and must
//! never be presented as fraud. A verified result states that a credential holder
//! authorized this exact content; it says nothing about whether the content is true,
//! who posted or reposted it, or whether a human typed it.

use crate::date::Date;
use crate::marker::Marker;
use crate::proof::{ProofObject, Scope};
use crate::trust::{KeyStatus, TrustPolicy};
use crate::{b64, canon, claims, seal, PROTOCOL_VERSION};
use serde::Serialize;
use subtle::ConstantTimeEq;

/// The outcome classes a client must distinguish.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    /// Integrity and the stated credential claim validate under the trust policy.
    Verified,
    /// The proof or its binding to the content fails.
    Invalid,
    /// The proof validates but the credential's validity period has ended and nothing
    /// trustworthy shows the proof existed before that.
    Expired,
    /// The issuer key behind the proof has been revoked.
    Revoked,
    /// The proof or the trust material needed to check it could not be obtained.
    Unavailable,
    /// No supported proof is attached to the content.
    Unverified,
}

/// Machine-readable reason refining a [`Status`].
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    /// Everything checked out and the credential is currently within its validity.
    Ok,
    /// Everything checked out; the credential has since expired but a trusted resolver
    /// recorded the proof while the credential was valid.
    OkHistorical,
    /// The content does not match the digest the proof authorizes.
    ContentMismatch,
    /// The cryptographic proof does not verify.
    BadProof,
    /// The proof's stated signing date is outside the credential's validity.
    SignedOutsideValidity,
    /// The issuer is not accredited for the stated claim.
    ClaimNotAccredited,
    /// The proof is bound to a different application context than expected.
    ContextMismatch,
    /// The credential's validity has ended.
    CredentialExpired,
    /// The issuer key is revoked.
    KeyRevoked,
    /// No proof is stored for this marker.
    ProofNotFound,
    /// The signer withdrew the proof from the resolver.
    ProofWithdrawn,
    /// The resolver could not be reached.
    ResolverUnreachable,
    /// The stored data could not be opened with this marker.
    ProofUnreadable,
    /// The issuer or key is not in the trust policy.
    UnknownIssuer,
    /// The proof uses a protocol version, canonicalization or claim this client does
    /// not support.
    Unsupported,
    /// The content carries no marker.
    NoMarker,
}

/// The result of verifying one piece of content.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct Verification {
    /// Outcome class.
    pub status: Status,
    /// Refinement of the outcome.
    pub reason: Reason,
    /// True if the content matches the proof's digest and the proof is cryptographically valid.
    pub integrity: bool,
    /// The attested claim. Like every attribute below, present only when `integrity` is true.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub claim: Option<String>,
    /// Badge label of the claim.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub claim_label: Option<String>,
    /// What the claim means.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub claim_meaning: Option<String>,
    /// What the claim does not establish.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub claim_not_implied: Option<String>,
    /// Jurisdiction of the claim, taken from the verified proof and trust policy (never from the marker hint).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub jurisdiction: Option<String>,
    /// Issuer identifier.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub issuer: Option<String>,
    /// Issuer display name from the trust policy.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub issuer_name: Option<String>,
    /// True if the proof covers this content and comes from a mock/test issuer.
    /// Clients must label such results as demo.
    pub demo_issuer: bool,
    /// Signing date asserted by the signer (not a trusted timestamp).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub signed_on: Option<Date>,
    /// Last day of the credential's validity.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub valid_until: Option<Date>,
    /// Day a resolver reports having first stored the proof, if supplied.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stored_on: Option<Date>,
    /// The pseudonym tag for the `signed_on` day: equal for every message the same
    /// credential signed that day, unrelated across days and credentials. A platform
    /// that counts messages per pseudonym must also check that `signed_on` is the day
    /// it received the message.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pseudonym: Option<String>,
    /// What the tag is scoped to: the signing day, or the proof's context alone, in
    /// which case it lasts as long as the pseudonym.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pseudonym_scope: Option<Scope>,
    /// Non-fatal observations, for example a marker hint that disagrees with the proof.
    pub warnings: Vec<String>,
}

impl Verification {
    fn bare(status: Status, reason: Reason) -> Self {
        Self {
            status,
            reason,
            integrity: false,
            claim: None,
            claim_label: None,
            claim_meaning: None,
            claim_not_implied: None,
            jurisdiction: None,
            issuer: None,
            issuer_name: None,
            demo_issuer: false,
            signed_on: None,
            valid_until: None,
            stored_on: None,
            pseudonym: None,
            pseudonym_scope: None,
            warnings: Vec::new(),
        }
    }

    /// The result for content that carries no marker.
    pub fn unverified() -> Self {
        Self::bare(Status::Unverified, Reason::NoMarker)
    }
}

/// Verifier-side inputs that are not part of the proof.
#[derive(Clone, Debug)]
pub struct VerifyContext {
    /// The verifier's current UTC date.
    pub today: Date,
    /// The day a resolver in the trust policy reports having first stored the proof.
    /// Used only to tell "expired since" from "expired": see [`Reason::OkHistorical`].
    pub stored_on: Option<Date>,
    /// The application context the proof must be bound to; `None` for ordinary public
    /// messages, which must carry no context.
    pub expected_context: Option<String>,
}

impl VerifyContext {
    /// A context for verifying ordinary public messages on `today`.
    pub fn public_message(today: Date) -> Self {
        Self {
            today,
            stored_on: None,
            expected_context: None,
        }
    }
}

/// Verifies that `proof` authorizes `content` under `policy`.
pub fn verify_proof(content: &str, proof: &ProofObject, policy: &TrustPolicy, ctx: &VerifyContext) -> Verification {
    let Some(claim) = claims::claim_info(&proof.claim).filter(|_| proof.v == PROTOCOL_VERSION && proof.canon == canon::TEXT_V1) else {
        return Verification::bare(Status::Unavailable, Reason::Unsupported);
    };
    let Some((issuer, key)) = policy.issuer_key(&proof.issuer, &proof.kid) else {
        return Verification::bare(Status::Unavailable, Reason::UnknownIssuer);
    };

    let mut v = Verification::bare(Status::Invalid, Reason::BadProof);
    if !issuer.claims.iter().any(|c| c == &proof.claim) || issuer.jurisdiction != claim.jurisdiction {
        v.reason = Reason::ClaimNotAccredited;
        return v;
    }
    let Ok(pk) = key.decode() else {
        return Verification::bare(Status::Unavailable, Reason::UnknownIssuer);
    };
    if !proof.verify_bbs(&pk) {
        return v;
    }
    // The proof is genuine, but it only says something about the content it covers.
    let digest = b64::encode(canon::digest(content));
    if !bool::from(digest.as_bytes().ct_eq(proof.digest.as_bytes())) {
        v.reason = Reason::ContentMismatch;
        return v;
    }
    if proof.context != ctx.expected_context {
        v.reason = Reason::ContextMismatch;
        return v;
    }
    if proof.signed_on < proof.valid_from || proof.signed_on > proof.valid_until {
        v.reason = Reason::SignedOutsideValidity;
        return v;
    }

    // Attributes are reported only now: for a genuine proof that covers this exact
    // content. A failed check must not lend an issuer's name or a date to text that
    // nobody signed.
    v.issuer = Some(issuer.id.clone());
    v.issuer_name = Some(issuer.name.clone());
    v.demo_issuer = issuer.demo;
    v.claim = Some(claim.id.to_owned());
    v.claim_label = Some(claim.label.to_owned());
    v.claim_meaning = Some(claim.meaning.to_owned());
    v.claim_not_implied = Some(claim.not_implied.to_owned());
    v.jurisdiction = Some(claim.jurisdiction.to_owned());
    v.signed_on = Some(proof.signed_on);
    v.valid_until = Some(proof.valid_until);
    v.stored_on = ctx.stored_on;
    v.pseudonym = Some(proof.nym.clone());
    v.pseudonym_scope = Some(proof.scope);
    v.integrity = true;

    // A revoked key voids its proofs, except those shown to have existed before the
    // revocation: what was sound when it was made stays verifiable.
    let predates_revocation = matches!((key.revoked_on, ctx.stored_on), (Some(revoked), Some(stored)) if stored < revoked);
    if key.status == KeyStatus::Revoked && !predates_revocation {
        v.status = Status::Revoked;
        v.reason = Reason::KeyRevoked;
        return v;
    }
    if ctx.today > proof.valid_until || key.status == KeyStatus::Revoked {
        // The credential is no longer current. The signer-asserted date is not proof
        // of time; only a resolver's record that the proof already existed while the
        // credential was valid makes this a historically valid authorization.
        match ctx.stored_on {
            Some(stored) if stored <= proof.valid_until => {
                v.status = Status::Verified;
                v.reason = Reason::OkHistorical;
            }
            _ => {
                v.status = Status::Expired;
                v.reason = Reason::CredentialExpired;
            }
        }
        return v;
    }
    if ctx.today < proof.signed_on {
        v.warnings
            .push("The stated signing date is in the future relative to this device's clock.".to_owned());
    }
    v.status = Status::Verified;
    v.reason = Reason::Ok;
    v
}

/// What a client obtained when it asked a resolver for a marker's proof.
#[derive(Clone, Copy, Debug)]
pub enum ProofSource<'a> {
    /// The resolver returned this sealed proof.
    Sealed(&'a [u8]),
    /// The resolver has no proof for the marker.
    NotFound,
    /// The resolver reports that the proof was deleted by its signer.
    Withdrawn,
    /// No resolver could be reached.
    Unreachable,
}

/// Verifies `content` against the proof referenced by `marker`.
///
/// `content` is the text the marker authenticates (see
/// [`signed_segments`](crate::marker::signed_segments)), not including the marker.
pub fn verify_marked(content: &str, marker: &Marker, source: ProofSource<'_>, policy: &TrustPolicy, ctx: &VerifyContext) -> Verification {
    let sealed = match source {
        ProofSource::Sealed(sealed) => sealed,
        ProofSource::NotFound => return Verification::bare(Status::Unavailable, Reason::ProofNotFound),
        ProofSource::Withdrawn => return Verification::bare(Status::Unavailable, Reason::ProofWithdrawn),
        ProofSource::Unreachable => return Verification::bare(Status::Unavailable, Reason::ResolverUnreachable),
    };
    // Data that does not open under the marker is treated as indeterminate rather than
    // invalid: a faulty or malicious resolver must not be able to make an honest
    // message look forged.
    let Ok(plain) = seal::open(&marker.secret, sealed) else {
        return Verification::bare(Status::Unavailable, Reason::ProofUnreadable);
    };
    let Ok(proof) = ProofObject::from_json(&plain) else {
        return Verification::bare(Status::Unavailable, Reason::ProofUnreadable);
    };
    let mut v = verify_proof(content, &proof, policy, ctx);
    if let (Some(hint), Some(jurisdiction)) = (&marker.hint, &v.jurisdiction) {
        if hint != jurisdiction {
            v.warnings.push(format!(
                "The marker's country hint ({hint}) does not match the verified claim ({jurisdiction}). The hint is not trusted."
            ));
        }
    }
    v
}
