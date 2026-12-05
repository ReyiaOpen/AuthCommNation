//! WebAssembly bindings of `civic-proof-core`.
//!
//! The interface is deliberately small and string based: structured values cross the
//! boundary as JSON so that the same calls work from a browser extension service
//! worker, a web page and Node.js without generated glue types.
//!
//! No function performs network I/O. Verification functions always return a result
//! object; they throw only when the caller passes malformed configuration.

use civic_proof_core::credential::{begin_issuance as core_begin, begin_renewal as core_begin_renewal, finish_issuance as core_finish};
use civic_proof_core::marker::{self, Marker};
use civic_proof_core::renewal::create_renewal_proof;
use civic_proof_core::{
    authorize_lasting as core_authorize_lasting, authorize_text, b64, canon, claims, lint, receipt_date as core_receipt_date, seal, verify_marked,
    verify_proof, Authorization, Credential, Date, IssuanceResponse, IssuanceState, ProofObject, ProofSource, Receipt, TrustPolicy, VerifyContext,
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

/// Holder step 1 of a monthly renewal: like [`begin_issuance`], but committing again
/// to the current pseudonym, so that next month's credential carries it on. To start
/// a new pseudonym instead, use [`begin_issuance`].
#[wasm_bindgen]
pub fn begin_renewal(credential_json: &str) -> Result<String, JsError> {
    let credential: Credential = serde_json::from_str(credential_json).map_err(err)?;
    let (request, state) = core_begin_renewal(&credential).map_err(err)?;
    Ok(json!({ "request": request, "state": state }).to_string())
}

/// The proof a wallet shows its issuer to renew: made with the credential being
/// renewed, over the issuer's `challenge`. Returns the proof object as JSON.
#[wasm_bindgen]
pub fn renewal_proof(challenge: &str, credential_json: &str, policy_json: &str) -> Result<String, JsError> {
    let credential: Credential = serde_json::from_str(credential_json).map_err(err)?;
    let policy = TrustPolicy::from_json(policy_json).map_err(err)?;
    Ok(create_renewal_proof(challenge, &credential, &policy).map_err(err)?.to_json())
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
    Ok(authorization_json(
        authorize_text(text, &credential, &policy, parse_date(today)?, context.as_deref()).map_err(err)?,
    ))
}

/// Like [`authorize`], with a pseudonym tag that lasts within `context` instead of
/// one for the day: one identity per platform, or per thing reviewed.
#[wasm_bindgen]
pub fn authorize_lasting(text: &str, credential_json: &str, policy_json: &str, today: &str, context: &str) -> Result<String, JsError> {
    let credential: Credential = serde_json::from_str(credential_json).map_err(err)?;
    let policy = TrustPolicy::from_json(policy_json).map_err(err)?;
    Ok(authorization_json(
        core_authorize_lasting(text, &credential, &policy, parse_date(today)?, context).map_err(err)?,
    ))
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

/// Returns the day a resolver's receipt shows a sealed proof to have been stored, or
/// nothing unless the receipt is genuine, about exactly this proof, and signed by a
/// receipt key the policy accepts. Pass the result to [`verify`] as `stored_on`: it
/// is what lets a proof verify after its credential expired.
#[wasm_bindgen]
pub fn receipt_date(receipt_json: &str, lookup_id: &str, sealed: &str, policy_json: &str) -> Option<String> {
    let receipt = Receipt::from_json(receipt_json.as_bytes()).ok()?;
    let policy = TrustPolicy::from_json(policy_json).ok()?;
    core_receipt_date(&receipt, lookup_id, &b64::decode(sealed).ok()?, &policy).map(|day| day.to_string())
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
    use civic_proof_core::renewal::verify_renewal_proof;
    use civic_proof_core::trust::{TrustPolicy, TrustedIssuer};
    use civic_proof_core::{b64, claims, IssuanceRequest, IssuerSigningKey, ProofObject, ReceiptSigningKey};
    use wasm_bindgen::prelude::*;

    const ISSUER: &str = "playground-issuer.civic-proof.example";
    const KID: &str = "playground-1";
    const INSECURE_SEED: &[u8] = b"civic-proof PLAYGROUND issuer key material - PUBLIC and INSECURE";

    fn key() -> Result<IssuerSigningKey, JsError> {
        IssuerSigningKey::from_seed(ISSUER, KID, INSECURE_SEED).map_err(err)
    }

    /// The key the in-page proof store signs its receipts with. As public as the issuer's.
    fn receipt_key() -> Result<ReceiptSigningKey, JsError> {
        ReceiptSigningKey::from_seed("playground-store-1", INSECURE_SEED).map_err(err)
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
            receipt_keys: vec![receipt_key()?.public_key_entry()],
        };
        serde_json::to_string(&policy).map_err(err)
    }

    /// Issues the credential of a **new pseudonym** for the calendar month that
    /// contains `day`. Eligibility and the rules on pseudonyms are the caller's
    /// business, as they are the issuer's ledger's in the real flow.
    #[wasm_bindgen]
    pub fn playground_issue(request_json: &str, day: &str) -> Result<String, JsError> {
        let request: IssuanceRequest = serde_json::from_str(request_json).map_err(err)?;
        let (from, until) = parse_date(day)?.month_period();
        serde_json::to_string(&key()?.issue(&request, claims::DK_CPR_REGISTERED, from, until).map_err(err)?).map_err(err)
    }

    /// Issues the next month's credential of an **existing pseudonym**: `nym_entropy`
    /// is the issuer's part from that pseudonym's earlier response.
    #[wasm_bindgen]
    pub fn playground_reissue(request_json: &str, day: &str, nym_entropy: &str) -> Result<String, JsError> {
        let request: IssuanceRequest = serde_json::from_str(request_json).map_err(err)?;
        let (from, until) = parse_date(day)?.month_period();
        serde_json::to_string(&key()?.reissue(&request, claims::DK_CPR_REGISTERED, from, until, nym_entropy).map_err(err)?).map_err(err)
    }

    /// The in-page proof store's signed receipt for having stored `sealed` (base64url)
    /// under `lookup_id` on `day`, as JSON.
    #[wasm_bindgen]
    pub fn playground_receipt(lookup_id: &str, sealed: &str, day: &str) -> Result<String, JsError> {
        let sealed = b64::decode(sealed).map_err(err)?;
        Ok(receipt_key()?.sign(lookup_id, &sealed, parse_date(day)?).to_json())
    }

    /// Checks a renewal proof against `challenge` and returns the pseudonym's tag
    /// toward the playground issuer.
    #[wasm_bindgen]
    pub fn playground_renewal_tag(challenge: &str, proof_json: &str) -> Result<String, JsError> {
        let proof = ProofObject::from_json(proof_json.as_bytes()).map_err(err)?;
        Ok(verify_renewal_proof(challenge, &proof, &key()?).map_err(err)?.tag)
    }
}
