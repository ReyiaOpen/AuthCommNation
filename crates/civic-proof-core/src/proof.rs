//! Message-bound anonymous credential presentations.
//!
//! A proof object carries every public, security-relevant field of an authorization
//! plus a BBS zero-knowledge proof. The BBS *presentation header* is the canonical
//! serialization of all the other fields, so the proof authorizes exactly this message
//! digest under exactly these stated attributes. It is not a credential proof stapled
//! to a separately signed hash: the holder's credential and the message are bound in
//! one proof.
//!
//! Each proof is freshly randomized. Two proofs from the same credential cannot be
//! linked to each other or to the issuance session by the proof values themselves.

use crate::credential::{bbs_header, issuer_messages, Credential, ISSUER_MESSAGES};
use crate::date::Date;
use crate::marker::{find_markers, Marker};
use crate::trust::{KeyStatus, TrustPolicy};
use crate::{b64, canon, claims, seal, Error, PROTOCOL_VERSION};
use serde::{Deserialize, Serialize};
use zkryptium::bbsplus::keys::BBSplusPublicKey;
use zkryptium::bbsplus::proof::{BlindProofGenInput, BlindProofVerifyInput, Disclosure};
use zkryptium::schemes::algorithms::BbsBls12381Sha256;
use zkryptium::schemes::generics::BlindPoKSignature;

/// Domain separation prefix of the presentation header.
const PRESENTATION_DOMAIN: &[u8] = b"civic-proof/v1/presentation\n";

/// Size of the serialized proof: an 8-byte length prefix, then the BBS proof of 3 G1
/// points, 3 fixed scalars, 2 hidden-message scalars (prover blind and holder secret)
/// and the challenge. No committed disclosures are used.
pub const PROOF_BYTES: usize = 8 + 3 * 48 + (3 + 2 + 1) * 32;

/// Maximum length in bytes of the optional `context` field.
pub const MAX_CONTEXT_BYTES: usize = 256;

/// The public proof object stored (sealed) at a resolver or exported for offline use.
///
/// Every field except `proof` is bound into `proof`; unknown fields are rejected so
/// that nothing unauthenticated can ride along.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ProofObject {
    /// Protocol version (1).
    pub v: u32,
    /// Canonicalization of the signed content (`text-v1`).
    pub canon: String,
    /// The claim the issuer attested about the credential holder.
    pub claim: String,
    /// Issuer identifier.
    pub issuer: String,
    /// Issuer key identifier.
    pub kid: String,
    /// First day of the credential's validity (disclosed credential attribute).
    pub valid_from: Date,
    /// Last day of the credential's validity (disclosed credential attribute).
    pub valid_until: Date,
    /// Message digest under `canon`, base64url.
    pub digest: String,
    /// UTC date of signing as asserted by the signer. Not a trusted timestamp.
    pub signed_on: Date,
    /// Optional application context the proof is bound to (for example an incident or
    /// session identifier). Absent for ordinary public messages.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<String>,
    /// The BBS proof, base64url.
    pub proof: String,
}

/// Appends a JSON string literal using the RFC 8785 (JCS) escaping rules.
fn jcs_string(out: &mut Vec<u8>, s: &str) {
    out.push(b'"');
    for c in s.chars() {
        match c {
            '"' => out.extend_from_slice(b"\\\""),
            '\\' => out.extend_from_slice(b"\\\\"),
            '\u{0008}' => out.extend_from_slice(b"\\b"),
            '\u{000C}' => out.extend_from_slice(b"\\f"),
            '\n' => out.extend_from_slice(b"\\n"),
            '\r' => out.extend_from_slice(b"\\r"),
            '\t' => out.extend_from_slice(b"\\t"),
            c if (c as u32) < 0x20 => out.extend_from_slice(format!("\\u{:04x}", c as u32).as_bytes()),
            c => out.extend_from_slice(c.encode_utf8(&mut [0u8; 4]).as_bytes()),
        }
    }
    out.push(b'"');
}

impl ProofObject {
    /// The bytes bound into the BBS proof as presentation header: a domain prefix
    /// followed by the RFC 8785 serialization of every field except `proof`.
    pub fn presentation_header(&self) -> Vec<u8> {
        enum Field<'a> {
            Text(&'a str),
            Number(u32),
        }
        let (valid_from, valid_until, signed_on) = (self.valid_from.to_string(), self.valid_until.to_string(), self.signed_on.to_string());
        let mut fields = vec![
            ("canon", Field::Text(&self.canon)),
            ("claim", Field::Text(&self.claim)),
            ("digest", Field::Text(&self.digest)),
            ("issuer", Field::Text(&self.issuer)),
            ("kid", Field::Text(&self.kid)),
            ("signed_on", Field::Text(&signed_on)),
            ("v", Field::Number(self.v)),
            ("valid_from", Field::Text(&valid_from)),
            ("valid_until", Field::Text(&valid_until)),
        ];
        if let Some(context) = &self.context {
            fields.push(("context", Field::Text(context)));
        }
        // RFC 8785 orders members by key. The keys are ASCII, so UTF-16 code unit
        // order is byte order.
        fields.sort_by(|a, b| a.0.cmp(b.0));

        let mut out = PRESENTATION_DOMAIN.to_vec();
        out.push(b'{');
        for (index, (key, value)) in fields.iter().enumerate() {
            if index > 0 {
                out.push(b',');
            }
            jcs_string(&mut out, key);
            out.push(b':');
            match value {
                Field::Text(text) => jcs_string(&mut out, text),
                Field::Number(number) => out.extend_from_slice(number.to_string().as_bytes()),
            }
        }
        out.push(b'}');
        out
    }

    /// Serializes the proof object to JSON.
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("proof object serializes")
    }

    /// Parses a proof object from JSON, rejecting unknown fields.
    pub fn from_json(json: &[u8]) -> Result<Self, Error> {
        Ok(serde_json::from_slice(json)?)
    }

    /// Verifies the BBS proof against `pk`. Checks only the cryptographic binding of
    /// the fields; policy checks live in [`verify`](crate::verify).
    pub(crate) fn verify_bbs(&self, pk: &BBSplusPublicKey) -> bool {
        let Ok(bytes) = b64::decode(&self.proof) else {
            return false;
        };
        if bytes.len() != PROOF_BYTES {
            return false;
        }
        let Ok(proof) = BlindPoKSignature::<BbsBls12381Sha256>::from_bytes(&bytes, 0) else {
            return false;
        };
        let mut disclosures = [Disclosure::Disclose; ISSUER_MESSAGES + 1];
        disclosures[ISSUER_MESSAGES] = Disclosure::Hide;
        proof
            .blind_proof_verify(
                pk,
                BlindProofVerifyInput {
                    header: Some(&bbs_header(&self.issuer, &self.kid)),
                    ph: Some(&self.presentation_header()),
                    issuer_known_messages_no: ISSUER_MESSAGES,
                    disclosed_messages: &issuer_messages(&self.claim, self.valid_from, self.valid_until),
                    message_disclosures: &disclosures,
                },
            )
            .is_ok()
    }
}

fn check_context(context: Option<&str>) -> Result<(), Error> {
    match context {
        Some(c) if c.is_empty() || c.len() > MAX_CONTEXT_BYTES || c.chars().any(char::is_control) => Err(Error::Context),
        _ => Ok(()),
    }
}

/// Creates a proof that the holder of `credential` authorizes `text`.
///
/// `text` is canonicalized with `text-v1`; the caller should have shown the user the
/// exact content being authorized. `signed_on` is the signer's current UTC date.
pub fn create_proof(text: &str, credential: &Credential, policy: &TrustPolicy, signed_on: Date, context: Option<&str>) -> Result<ProofObject, Error> {
    check_context(context)?;
    let (issuer, key) = policy.issuer_key(&credential.issuer, &credential.kid).ok_or(Error::UnknownIssuer)?;
    if !issuer.claims.iter().any(|c| c == &credential.claim) || claims::claim_info(&credential.claim).is_none() {
        return Err(Error::ClaimNotAccredited);
    }
    if key.status == KeyStatus::Revoked {
        return Err(Error::KeyRevoked);
    }
    if signed_on < credential.valid_from || signed_on > credential.valid_until {
        return Err(Error::CredentialNotValid);
    }
    let canonical = canon::canonicalize(text);
    if canonical.is_empty() {
        return Err(Error::EmptyMessage);
    }
    if canonical.len() > canon::MAX_TEXT_BYTES {
        return Err(Error::MessageTooLong);
    }

    let mut object = ProofObject {
        v: PROTOCOL_VERSION,
        canon: canon::TEXT_V1.to_owned(),
        claim: credential.claim.clone(),
        issuer: credential.issuer.clone(),
        kid: credential.kid.clone(),
        valid_from: credential.valid_from,
        valid_until: credential.valid_until,
        digest: b64::encode(canon::digest_canonical(&canonical)),
        signed_on,
        context: context.map(str::to_owned),
        proof: String::new(),
    };

    let pk = key.decode()?;
    let secrets = credential.secrets()?;
    let (proof, _holder_only) = BlindPoKSignature::<BbsBls12381Sha256>::blind_proof_gen(
        &pk,
        &secrets.signature,
        BlindProofGenInput {
            header: Some(&bbs_header(&object.issuer, &object.kid)),
            ph: Some(&object.presentation_header()),
            issuer_messages: &issuer_messages(&object.claim, object.valid_from, object.valid_until),
            blind_messages: std::slice::from_ref(&secrets.holder_message),
            issuer_message_disclosures: &[Disclosure::Disclose; ISSUER_MESSAGES],
            blind_message_disclosures: &[Disclosure::Hide],
            secret_prover_blind: Some(&secrets.prover_blind),
        },
    )?;
    object.proof = b64::encode(proof.to_bytes());

    // Never hand out a proof that does not verify (for example a corrupted wallet).
    if !object.verify_bbs(&pk) {
        return Err(Error::Crypto("generated proof failed self-verification".into()));
    }
    Ok(object)
}

/// Everything a client needs to publish an authorized message.
#[derive(Clone, Debug)]
pub struct Authorization {
    /// The marker to append to the message.
    pub marker: Marker,
    /// Identifier under which `sealed` must be stored at a resolver.
    pub lookup_id: String,
    /// The sealed proof object.
    pub sealed: Vec<u8>,
    /// The proof object in the clear, for local records or offline export.
    pub proof: ProofObject,
    /// The exact canonical text that was authorized.
    pub canonical_text: String,
}

/// Authorizes `text`: creates the proof, a fresh marker and the sealed proof.
///
/// `text` must not itself contain a marker; to add a statement after an existing
/// signed one, pass only [`unsigned_tail`](crate::marker::unsigned_tail).
pub fn authorize_text(text: &str, credential: &Credential, policy: &TrustPolicy, signed_on: Date, context: Option<&str>) -> Result<Authorization, Error> {
    if !find_markers(text).is_empty() {
        return Err(Error::ContainsMarker);
    }
    let proof = create_proof(text, credential, policy, signed_on, context)?;
    let hint = claims::claim_info(&proof.claim).map(|c| c.jurisdiction);
    let marker = Marker::generate(hint)?;
    let sealed = seal::seal(&marker.secret, proof.to_json().as_bytes())?;
    Ok(Authorization {
        lookup_id: seal::lookup_id(&marker.secret),
        marker,
        sealed,
        proof,
        canonical_text: canon::canonicalize(text),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn object(context: Option<&str>) -> ProofObject {
        ProofObject {
            v: 1,
            canon: "text-v1".into(),
            claim: "DK_CPR_REGISTERED".into(),
            issuer: "issuer.example".into(),
            kid: "k\"1\\".into(),
            valid_from: Date::parse("2026-12-01").unwrap(),
            valid_until: Date::parse("2027-01-31").unwrap(),
            digest: "ZGlnZXN0".into(),
            signed_on: Date::parse("2026-12-04").unwrap(),
            context: context.map(str::to_owned),
            proof: "ignored".into(),
        }
    }

    #[test]
    fn presentation_header_is_rfc8785_of_all_fields_but_proof() {
        // Members in key order: note "v" between "signed_on" and "valid_from".
        let expected = concat!(
            "civic-proof/v1/presentation\n",
            r#"{"canon":"text-v1","claim":"DK_CPR_REGISTERED","digest":"ZGlnZXN0","issuer":"issuer.example","kid":"k\"1\\","#,
            r#""signed_on":"2026-12-04","v":1,"valid_from":"2026-12-01","valid_until":"2027-01-31"}"#
        );
        assert_eq!(String::from_utf8(object(None).presentation_header()).unwrap(), expected);

        let with_context = String::from_utf8(object(Some("incident \u{1}\u{e5}\n")).presentation_header()).unwrap();
        assert!(
            with_context.contains(r#""claim":"DK_CPR_REGISTERED","context":"incident \u0001å\n","digest""#),
            "{with_context}"
        );
        // The proof value itself is not part of what it binds.
        assert!(!with_context.contains("ignored"));
    }

    #[test]
    fn context_is_bounded_and_printable() {
        assert!(check_context(None).is_ok());
        assert!(check_context(Some("reyia:incident:2026-000123")).is_ok());
        assert!(check_context(Some("")).is_err());
        assert!(check_context(Some("line\nbreak")).is_err());
        assert!(check_context(Some(&"x".repeat(MAX_CONTEXT_BYTES + 1))).is_err());
    }
}
