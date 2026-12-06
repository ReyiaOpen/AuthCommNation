//! The Civic Proof core for phone apps.
//!
//! Everything an iOS or Android app needs in order to sign and check messages, and
//! to turn a comment into a vector, on the device and without a network call. The
//! Swift and Kotlin sources that call this library are generated from it
//! (`scripts/build-mobile-bindings.sh`), so the cryptography is written once, here
//! in the shared core, and not again in each app.
//!
//! There are two layers. The functions in this file mirror the WebAssembly
//! interface: structured values cross the boundary as JSON text, and none of them
//! performs network I/O. On top of them, [`wallet::Wallet`] is the whole wallet an
//! app drives: it keeps the credential, talks to the issuer and the proof store,
//! and has a built-in demo that needs neither.

use civic_proof_core::credential::{begin_issuance, begin_renewal, finish_issuance};
use civic_proof_core::marker::{self, Marker};
use civic_proof_core::renewal::create_renewal_proof;
use civic_proof_core::{
    authorize_lasting, authorize_text, b64, canon, lint, receipt_date, seal, similar, verify_marked, Authorization, Credential, Date, IssuanceResponse,
    IssuanceState, ProofSource, Receipt, TrustPolicy, VerifyContext,
};
use serde_json::json;

uniffi::setup_scaffolding!();

pub mod wallet;

/// Why a call did not do what was asked. The message says what happened, in words
/// an app can show.
#[derive(Debug, thiserror::Error, uniffi::Error)]
#[uniffi(flat_error)]
pub enum CivicProofError {
    /// Something passed in could not be used, or the wallet is not in a state for this.
    #[error("{0}")]
    Invalid(String),
    /// The issuer or the proof store could not be reached. Trying again later may work.
    #[error("{0}")]
    Unreachable(String),
    /// The issuer or the proof store answered no.
    #[error("{0}")]
    Refused(String),
}

fn invalid(e: impl std::fmt::Display) -> CivicProofError {
    CivicProofError::Invalid(e.to_string())
}

fn date(s: &str) -> Result<Date, CivicProofError> {
    Date::parse(s).map_err(invalid)
}

fn authorization_json(auth: Authorization) -> String {
    json!({
        "marker": auth.marker.to_string(),
        "lookup_id": auth.lookup_id,
        "sealed": b64::encode(&auth.sealed),
        "proof": auth.proof,
        "canonical_text": auth.canonical_text,
    })
    .to_string()
}

/// The exact text a signature will cover: what the app must show before asking for approval.
#[uniffi::export]
pub fn canonicalize(text: String) -> String {
    canon::canonicalize(&text)
}

/// Warnings about characters that could make text look different from what is signed, as a JSON array.
#[uniffi::export]
pub fn lint_text(text: String) -> String {
    serde_json::to_string(&lint::lint_text(&text)).expect("serializable")
}

/// The signed parts of a text, as a JSON array of `{ marker, hint, lookup_id, content }`.
#[uniffi::export]
pub fn signed_segments(text: String) -> String {
    let segments: Vec<_> = marker::signed_segments(&text)
        .into_iter()
        .map(|s| json!({ "marker": s.marker.to_string(), "hint": s.marker.hint, "lookup_id": seal::lookup_id(&s.marker.secret), "content": s.content }))
        .collect();
    serde_json::to_string(&segments).expect("serializable")
}

/// First step of getting a credential. Returns JSON `{ request, state }`: send
/// `request` to the issuer and keep `state` in secure storage for [`finish_enrollment`].
#[uniffi::export]
pub fn begin_enrollment() -> Result<String, CivicProofError> {
    let (request, state) = begin_issuance().map_err(invalid)?;
    Ok(json!({ "request": request, "state": state }).to_string())
}

/// First step of the monthly renewal: like [`begin_enrollment`], but keeping the current pseudonym.
#[uniffi::export]
pub fn begin_monthly_renewal(credential_json: String) -> Result<String, CivicProofError> {
    let credential: Credential = serde_json::from_str(&credential_json).map_err(invalid)?;
    let (request, state) = begin_renewal(&credential).map_err(invalid)?;
    Ok(json!({ "request": request, "state": state }).to_string())
}

/// The proof a wallet shows its issuer to renew, over the issuer's challenge. Returns the proof as JSON.
#[uniffi::export]
pub fn renewal_proof(challenge: String, credential_json: String, policy_json: String) -> Result<String, CivicProofError> {
    let credential: Credential = serde_json::from_str(&credential_json).map_err(invalid)?;
    let policy = TrustPolicy::from_json(&policy_json).map_err(invalid)?;
    Ok(create_renewal_proof(&challenge, &credential, &policy).map_err(invalid)?.to_json())
}

/// Last step of enrollment or renewal. Checks the issuer's answer against the trust
/// policy and returns the credential as JSON. It is a secret: keep it in the
/// Keychain or the Android Keystore, and nowhere else.
#[uniffi::export]
pub fn finish_enrollment(state_json: String, response_json: String, policy_json: String) -> Result<String, CivicProofError> {
    let state: IssuanceState = serde_json::from_str(&state_json).map_err(invalid)?;
    let response: IssuanceResponse = serde_json::from_str(&response_json).map_err(invalid)?;
    let policy = TrustPolicy::from_json(&policy_json).map_err(invalid)?;
    serde_json::to_string(&finish_issuance(&state, &response, &policy).map_err(invalid)?).map_err(invalid)
}

/// Signs `text` on the device. Returns JSON `{ marker, lookup_id, sealed, proof, canonical_text }`:
/// the app stores `sealed` at a proof store under `lookup_id` and appends `marker` to the text.
///
/// With `context`, the message is bound to that platform. With `lasting` as well, its
/// tag stays the same there for as long as the pseudonym does.
#[uniffi::export]
pub fn sign(
    text: String,
    credential_json: String,
    policy_json: String,
    today: String,
    context: Option<String>,
    lasting: bool,
) -> Result<String, CivicProofError> {
    let credential: Credential = serde_json::from_str(&credential_json).map_err(invalid)?;
    let policy = TrustPolicy::from_json(&policy_json).map_err(invalid)?;
    let today = date(&today)?;
    let auth = match (lasting, context.as_deref()) {
        (true, Some(context)) => authorize_lasting(&text, &credential, &policy, today, context),
        (true, None) => return Err(invalid("a lasting tag needs a context to last in")),
        (false, context) => authorize_text(&text, &credential, &policy, today, context),
    };
    Ok(authorization_json(auth.map_err(invalid)?))
}

/// Checks `content` against the proof behind `marker`. `source` is `"found"` (with
/// `sealed`, the base64url data a proof store returned), `"not_found"`, `"withdrawn"`
/// or `"unreachable"`. Always returns a result as JSON; it fails only on malformed input.
// The arguments are the ones the WebAssembly interface takes, kept flat so that Swift and Kotlin get plain values.
#[allow(clippy::too_many_arguments)]
#[uniffi::export]
pub fn verify(
    content: String,
    marker: String,
    source: String,
    sealed: Option<String>,
    policy_json: String,
    today: String,
    stored_on: Option<String>,
    expected_context: Option<String>,
) -> Result<String, CivicProofError> {
    let marker = Marker::parse(&marker).map_err(invalid)?;
    let policy = TrustPolicy::from_json(&policy_json).map_err(invalid)?;
    let ctx = VerifyContext {
        today: date(&today)?,
        stored_on: stored_on.as_deref().map(date).transpose()?,
        expected_context,
    };
    // Undecodable data from a proof store is passed on as unreadable bytes, not as an error.
    let bytes = sealed.as_deref().map(|s| b64::decode(s).unwrap_or_default());
    let source = match (source.as_str(), &bytes) {
        ("found", Some(bytes)) => ProofSource::Sealed(bytes),
        ("not_found", _) => ProofSource::NotFound,
        ("withdrawn", _) => ProofSource::Withdrawn,
        ("unreachable", _) => ProofSource::Unreachable,
        _ => {
            return Err(invalid(
                "source must be \"found\" (with sealed data), \"not_found\", \"withdrawn\" or \"unreachable\"",
            ))
        }
    };
    serde_json::to_string(&verify_marked(&content, &marker, source, &policy, &ctx)).map_err(invalid)
}

/// The day a proof store's receipt shows a sealed proof to have been stored, or
/// nothing unless the receipt is genuine, about exactly this proof, and signed by a
/// key the policy accepts. Pass the result to [`verify`] as `stored_on`.
#[uniffi::export]
pub fn receipt_day(receipt_json: String, lookup_id: String, sealed: String, policy_json: String) -> Option<String> {
    let receipt = Receipt::from_json(receipt_json.as_bytes()).ok()?;
    let policy = TrustPolicy::from_json(&policy_json).ok()?;
    receipt_date(&receipt, &lookup_id, &b64::decode(&sealed).ok()?, &policy).map(|day| day.to_string())
}

/// The name of the vector method, to store beside a vector.
#[uniffi::export]
pub fn vector_method() -> String {
    similar::METHOD.to_owned()
}

/// The vector of a comment, computed on the device: 256 signed bytes. The text does
/// not leave the phone for this. Two comments with similar wording have vectors that
/// point the same way.
#[uniffi::export]
pub fn comment_vector(text: String) -> Vec<i8> {
    similar::pack(&similar::vector(&text)).to_vec()
}

/// A 64-bit fingerprint of a comment as 16 hex digits, for spotting nearly identical texts.
#[uniffi::export]
pub fn comment_fingerprint(text: String) -> String {
    similar::fingerprint(&text)
}

/// How alike two vectors from [`comment_vector`] are: 1 for the same wording, 0 for nothing in common.
#[uniffi::export]
pub fn vector_similarity(a: Vec<i8>, b: Vec<i8>) -> f64 {
    similar::cosine(&similar::unpack(&a), &similar::unpack(&b))
}

#[cfg(test)]
mod tests {
    use super::*;
    use civic_proof_core::trust::TrustedIssuer;
    use civic_proof_core::{claims, IssuanceRequest, IssuerSigningKey};

    const TEXT: &str = "I think Denmark needs a broader discussion about digital sovereignty.";

    /// An issuer for the test, standing in for the service a phone would call.
    fn issuer() -> (IssuerSigningKey, String) {
        let key = IssuerSigningKey::from_seed("issuer.example", "k1", &[7u8; 32]).unwrap();
        let policy = TrustPolicy {
            version: 1,
            issuers: vec![TrustedIssuer {
                id: "issuer.example".into(),
                name: "Test issuer".into(),
                jurisdiction: "DK".into(),
                demo: true,
                claims: vec![claims::DK_CPR_REGISTERED.into()],
                keys: vec![key.public_key_entry()],
            }],
            resolvers: vec![],
            receipt_keys: vec![],
        };
        (key, serde_json::to_string(&policy).unwrap())
    }

    fn field(json: &str, name: &str) -> serde_json::Value {
        serde_json::from_str::<serde_json::Value>(json).unwrap()[name].clone()
    }

    #[test]
    fn a_phone_can_enroll_sign_and_check_through_this_interface_alone() {
        let (key, policy) = issuer();
        // Enrollment: the app sends `request` to the issuer and keeps `state`.
        let begun = begin_enrollment().unwrap();
        let request: IssuanceRequest = serde_json::from_value(field(&begun, "request")).unwrap();
        let from = Date::parse("2026-12-01").unwrap();
        let until = Date::parse("2026-12-31").unwrap();
        let response = key.issue(&request, claims::DK_CPR_REGISTERED, from, until).unwrap();
        let credential = finish_enrollment(field(&begun, "state").to_string(), serde_json::to_string(&response).unwrap(), policy.clone()).unwrap();

        // Signing, on the device.
        let signed = sign(TEXT.into(), credential.clone(), policy.clone(), "2026-12-05".into(), None, false).unwrap();
        let marker = field(&signed, "marker").as_str().unwrap().to_owned();
        let sealed = field(&signed, "sealed").as_str().unwrap().to_owned();
        assert!(marker.starts_with("[cp1:DK:"));
        assert_eq!(field(&signed, "canonical_text"), TEXT);

        // Checking, as any reader's phone would.
        let check = |content: &str| {
            verify(
                content.into(),
                marker.clone(),
                "found".into(),
                Some(sealed.clone()),
                policy.clone(),
                "2026-12-05".into(),
                None,
                None,
            )
            .unwrap()
        };
        assert_eq!(field(&check(TEXT), "status"), "verified");
        assert_eq!(field(&check(&TEXT.replace("broader", "narrower")), "reason"), "content_mismatch");
        let gone = verify(
            TEXT.into(),
            marker.clone(),
            "unreachable".into(),
            None,
            policy.clone(),
            "2026-12-05".into(),
            None,
            None,
        )
        .unwrap();
        assert_eq!(field(&gone, "status"), "unavailable");

        // A message bound to one platform, and the renewal steps.
        let bound = sign(
            TEXT.into(),
            credential.clone(),
            policy.clone(),
            "2026-12-05".into(),
            Some("meet.example".into()),
            true,
        )
        .unwrap();
        assert_eq!(field(&bound, "proof")["scope"], "context");
        assert!(sign(TEXT.into(), credential.clone(), policy.clone(), "2026-12-05".into(), None, true).is_err());
        assert!(
            sign(TEXT.into(), credential.clone(), policy.clone(), "2027-01-05".into(), None, false).is_err(),
            "a credential signs only in its month"
        );
        let renewal = begin_monthly_renewal(credential.clone()).unwrap();
        assert!(field(&renewal, "request")["commitment"].is_string());
        assert!(renewal_proof("challenge-from-the-issuer".into(), credential, policy)
            .unwrap()
            .contains("\"scope\":\"context\""));
    }

    #[test]
    fn the_vector_is_made_on_the_device_and_matches_every_other_implementation() {
        assert_eq!(vector_method(), "civic-proof/lexical-256/v1");
        assert_eq!(
            comment_fingerprint("I strongly oppose the plan to close the local library.".into()),
            "84ef29158501c0f0"
        );
        let a = comment_vector("I strongly oppose the plan to close the local library. It serves our children and our elderly.".into());
        let b = comment_vector("I firmly oppose the proposal to close the local library. It serves our kids and our elderly.".into());
        let c = comment_vector("The new bicycle lanes on Havnegade are a great improvement for commuters.".into());
        assert_eq!(a.len(), 256);
        assert!(vector_similarity(a.clone(), b) > 0.65);
        assert!(vector_similarity(a, c) < 0.25);
    }

    #[test]
    fn malformed_input_is_an_error_with_a_reason_and_never_a_crash() {
        let (_, policy) = issuer();
        for result in [
            finish_enrollment("not json".into(), "{}".into(), policy.clone()),
            sign(TEXT.into(), "{}".into(), policy.clone(), "2026-12-05".into(), None, false),
            verify(
                TEXT.into(),
                "not a marker".into(),
                "found".into(),
                None,
                policy.clone(),
                "2026-12-05".into(),
                None,
                None,
            ),
            verify(
                TEXT.into(),
                "[cp1:DK:7kF9mX2pQ8vL4sT6zR2AQA]".into(),
                "elsewhere".into(),
                None,
                policy.clone(),
                "2026-12-05".into(),
                None,
                None,
            ),
        ] {
            let reason = result.unwrap_err().to_string();
            assert!(!reason.is_empty());
        }
        assert_eq!(receipt_day("{}".into(), "x".into(), "x".into(), policy), None);
    }
}
