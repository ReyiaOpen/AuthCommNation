//! WebAssembly bindings of `civic-proof-core`.
//!
//! The interface is deliberately small and string based: structured values cross the
//! boundary as JSON so that the same calls work from a browser extension service
//! worker, a web page and Node.js without generated glue types.
//!
//! No function performs network I/O. Verification functions always return a result
//! object; they throw only when the caller passes malformed configuration.

use civic_proof_core::credential::{begin_issuance as core_begin, finish_issuance as core_finish};
use civic_proof_core::marker::{self, Marker};
use civic_proof_core::{
    authorize_text, b64, canon, claims, lint, seal, verify_marked, verify_proof, Credential, Date, IssuanceResponse, IssuanceState, ProofObject, ProofSource,
    TrustPolicy, VerifyContext,
};
use serde_json::json;
use wasm_bindgen::prelude::*;

fn err(e: impl std::fmt::Display) -> JsError {
    JsError::new(&e.to_string())
}

fn parse_date(s: &str) -> Result<Date, JsError> {
    Date::parse(s).map_err(err)
}

fn context(today: &str, stored_on: Option<String>, expected_context: Option<String>) -> Result<VerifyContext, JsError> {
    Ok(VerifyContext {
        today: parse_date(today)?,
        stored_on: stored_on.as_deref().map(parse_date).transpose()?,
        expected_context,
    })
}

/// Version of the protocol implemented by this module.
#[wasm_bindgen]
pub fn protocol_version() -> u32 {
    civic_proof_core::PROTOCOL_VERSION
}

/// Returns the `text-v1` canonical form of `text`.
#[wasm_bindgen]
pub fn canonicalize(text: &str) -> String {
    canon::canonicalize(text)
}

/// Returns the base64url `text-v1` digest of `text`.
#[wasm_bindgen]
pub fn digest(text: &str) -> String {
    b64::encode(canon::digest(text))
}

/// Returns a JSON array of warnings about suspicious characters in `text`.
#[wasm_bindgen]
pub fn lint_text(text: &str) -> String {
    serde_json::to_string(&lint::lint_text(text)).expect("serializable")
}

/// Returns the claim registry as JSON.
#[wasm_bindgen]
pub fn claim_registry() -> String {
    serde_json::to_string(claims::all_claims()).expect("serializable")
}

/// Splits `text` into signed segments. Returns a JSON array of
/// `{ marker, hint, lookup_id, content }`.
#[wasm_bindgen]
pub fn signed_segments(text: &str) -> String {
    let segments: Vec<_> = marker::signed_segments(text)
        .into_iter()
        .map(|s| {
            json!({
                "marker": s.marker.to_string(),
                "hint": s.marker.hint,
                "lookup_id": seal::lookup_id(&s.marker.secret),
                "content": s.content,
            })
        })
        .collect();
    serde_json::to_string(&segments).expect("serializable")
}

/// Returns the text after the last marker: the part a new signature would cover.
#[wasm_bindgen]
pub fn unsigned_tail(text: &str) -> String {
    marker::unsigned_tail(text).to_owned()
}

/// Returns the resolver lookup identifier of a marker.
#[wasm_bindgen]
pub fn lookup_id(marker: &str) -> Result<String, JsError> {
    Ok(seal::lookup_id(&Marker::parse(marker).map_err(err)?.secret))
}

/// Holder step 1 of enrollment. Returns JSON `{ request, state }`: send `request` to
/// the issuer and keep `state` (secret) for [`finish_issuance`].
#[wasm_bindgen]
pub fn begin_issuance() -> Result<String, JsError> {
    let (request, state) = core_begin().map_err(err)?;
    Ok(json!({ "request": request, "state": state }).to_string())
}

/// Holder step 2 of enrollment. Verifies the issuer's response against the trust
/// policy and returns the credential as JSON (secret: store it in the wallet only).
#[wasm_bindgen]
pub fn finish_issuance(state_json: &str, response_json: &str, policy_json: &str) -> Result<String, JsError> {
    let state: IssuanceState = serde_json::from_str(state_json).map_err(err)?;
    let response: IssuanceResponse = serde_json::from_str(response_json).map_err(err)?;
    let policy = TrustPolicy::from_json(policy_json).map_err(err)?;
    let credential = core_finish(&state, &response, &policy).map_err(err)?;
    serde_json::to_string(&credential).map_err(err)
}

/// Authorizes `text` with the wallet credential. Returns JSON
/// `{ marker, lookup_id, sealed, proof, canonical_text }` where `sealed` is the
/// base64url sealed proof to store at a resolver under `lookup_id`.
#[wasm_bindgen]
pub fn authorize(text: &str, credential_json: &str, policy_json: &str, today: &str, context: Option<String>) -> Result<String, JsError> {
    let credential: Credential = serde_json::from_str(credential_json).map_err(err)?;
    let policy = TrustPolicy::from_json(policy_json).map_err(err)?;
    let auth = authorize_text(text, &credential, &policy, parse_date(today)?, context.as_deref()).map_err(err)?;
    Ok(json!({
        "marker": auth.marker.to_string(),
        "lookup_id": auth.lookup_id,
        "sealed": b64::encode(&auth.sealed),
        "proof": auth.proof,
        "canonical_text": auth.canonical_text,
    })
    .to_string())
}

/// Verifies `content` against the proof referenced by `marker`.
///
/// `source` is `"found"` (with `sealed` set to the base64url data a resolver
/// returned), `"not_found"`, `"withdrawn"` or `"unreachable"`. Returns the verification result as JSON.
#[wasm_bindgen]
#[allow(clippy::too_many_arguments)]
pub fn verify(
    content: &str,
    marker: &str,
    source: &str,
    sealed: Option<String>,
    policy_json: &str,
    today: &str,
    stored_on: Option<String>,
    expected_context: Option<String>,
) -> Result<String, JsError> {
    let marker = Marker::parse(marker).map_err(err)?;
    let policy = TrustPolicy::from_json(policy_json).map_err(err)?;
    let ctx = context(today, stored_on, expected_context)?;
    // Undecodable resolver data is passed on as unreadable bytes, not as an exception.
    let bytes = sealed.as_deref().map(|s| b64::decode(s).unwrap_or_default());
    let source = match (source, &bytes) {
        ("found", Some(bytes)) => ProofSource::Sealed(bytes),
        ("not_found", _) => ProofSource::NotFound,
        ("withdrawn", _) => ProofSource::Withdrawn,
        ("unreachable", _) => ProofSource::Unreachable,
        _ => {
            return Err(JsError::new(
                "source must be \"found\" (with sealed data), \"not_found\", \"withdrawn\" or \"unreachable\"",
            ))
        }
    };
    serde_json::to_string(&verify_marked(content, &marker, source, &policy, &ctx)).map_err(err)
}

/// Verifies `content` against an exported (unsealed) proof object, for offline use.
#[wasm_bindgen]
pub fn verify_exported(
    content: &str,
    proof_json: &str,
    policy_json: &str,
    today: &str,
    stored_on: Option<String>,
    expected_context: Option<String>,
) -> Result<String, JsError> {
    let proof = ProofObject::from_json(proof_json.as_bytes()).map_err(err)?;
    let policy = TrustPolicy::from_json(policy_json).map_err(err)?;
    let ctx = context(today, stored_on, expected_context)?;
    serde_json::to_string(&verify_proof(content, &proof, &policy, &ctx)).map_err(err)
}

/// An issuer that lives inside the page, for the self-contained playground.
///
/// Its key is derived from a constant in this file, so anyone can mint credentials
/// under it. The policy it publishes is flagged `demo`, and this module is compiled
/// only with the `playground` feature, which the browser extension never enables.
#[cfg(feature = "playground")]
mod playground {
    use super::{err, parse_date};
    use civic_proof_core::trust::{TrustPolicy, TrustedIssuer};
    use civic_proof_core::{claims, IssuanceRequest, IssuerSigningKey};
    use wasm_bindgen::prelude::*;

    const ISSUER: &str = "playground-issuer.civic-proof.example";
    const KID: &str = "playground-1";
    const INSECURE_SEED: &[u8] = b"civic-proof PLAYGROUND issuer key material - PUBLIC and INSECURE";

    fn key() -> Result<IssuerSigningKey, JsError> {
        IssuerSigningKey::from_seed(ISSUER, KID, INSECURE_SEED).map_err(err)
    }

    /// The trust policy that accepts the playground issuer, as JSON.
    #[wasm_bindgen]
    pub fn playground_policy() -> Result<String, JsError> {
        let policy = TrustPolicy {
            version: 1,
            issuers: vec![TrustedIssuer {
                id: ISSUER.into(),
                name: "Playground issuer (mock identities, in this page)".into(),
                jurisdiction: "DK".into(),
                demo: true,
                claims: vec![claims::DK_CPR_REGISTERED.into()],
                keys: vec![key()?.public_key_entry()],
            }],
            resolvers: vec![],
        };
        serde_json::to_string(&policy).map_err(err)
    }

    /// Issues a demo credential over the holder's blind commitment, valid for the
    /// period that contains `today`. Eligibility is the caller's business, as it is
    /// the identity broker's in the real flow.
    #[wasm_bindgen]
    pub fn playground_issue(request_json: &str, today: &str) -> Result<String, JsError> {
        let request: IssuanceRequest = serde_json::from_str(request_json).map_err(err)?;
        let today = parse_date(today)?;
        let response = key()?
            .issue(&request, claims::DK_CPR_REGISTERED, today.first_of_month(), today.end_of_next_month())
            .map_err(err)?;
        serde_json::to_string(&response).map_err(err)
    }
}
