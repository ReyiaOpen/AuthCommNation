//! The wallet a phone app drives.
//!
//! Everything the iOS and Android apps do with a credential happens here, once:
//! getting it, renewing it each month, signing a message, storing the sealed proof,
//! checking a message, withdrawing a proof. The apps are screens on top of this.
//!
//! A wallet works in one of two ways.
//!
//! * **The built-in demo** (the default). A stand-in issuer inside the app hands out
//!   demo credentials, and sealed proofs are kept on the phone. There is no proof
//!   store, so a message can be checked elsewhere only if its proof is sent along
//!   with it ([`SignedMessage::text_with_proof`]); another phone in the demo then
//!   checks it. The issuer key is in this file, so anyone can mint its credentials:
//!   every result says "demo".
//! * **Connected** to an issuer and a proof store somewhere. The wallet then talks
//!   to them over HTTP exactly as the browser extension and the command-line client
//!   do, and what it signs can be checked by anyone.
//!
//! The wallet's state, which holds the credential, is handed to the app as one
//! string to keep ([`SecretStore`]): in the Keychain on iOS, and encrypted under a
//! Keystore key on Android.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use civic_proof_core::credential::{begin_issuance, begin_renewal, finish_issuance};
use civic_proof_core::marker::{signed_segments, unsigned_tail};
use civic_proof_core::renewal::create_renewal_proof;
use civic_proof_core::trust::TrustedIssuer;
use civic_proof_core::{
    authorize_lasting, authorize_text, b64, canon, claims, lint, receipt_date, seal, verify_marked, Credential, Date, IssuanceResponse, IssuerSigningKey,
    Marker, ProofSource, Receipt, ReceiptSigningKey, Scope, TrustPolicy, Verification, VerifyContext,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};

use crate::CivicProofError;

/// Where the issuer sends a phone back to after a sign-in. Both apps register this address.
pub const SIGN_IN_RETURN: &str = "civicproof://wallet/enroll";

const DEMO_ISSUER: &str = "app-demo-issuer.civic-proof.example";
const DEMO_KID: &str = "app-demo-1";
const DEMO_STORE_KID: &str = "app-demo-store-1";
/// Public on purpose. Anyone can mint credentials of the demo issuer.
const DEMO_SEED: &[u8] = b"civic-proof PHONE APP DEMO issuer key material - PUBLIC and INSECURE";
const MAX_HISTORY: usize = 200;
/// How a proof begins when it travels as text beside its message.
const CARRIED_OPEN: &str = "[cp1-proof:";
/// The longest such text that is looked at: a sealed proof and a receipt, in base64url.
const MAX_CARRIED_CHARS: usize = 8192;

/// Keeps the wallet for the app. The string holds the credential: store it in the
/// Keychain (iOS) or encrypted under a Keystore key (Android), on this device only.
#[uniffi::export(with_foreign)]
pub trait SecretStore: Send + Sync {
    /// The saved wallet, or nothing if none was saved.
    fn load(&self) -> Option<String>;
    /// Replaces the saved wallet.
    fn save(&self, wallet: String);
}

/// What the app shows about the wallet. Reading it never uses the network.
#[derive(uniffi::Record, Debug, Clone, PartialEq, Eq)]
pub struct WalletStatus {
    /// True while the wallet uses the stand-in issuer inside the app.
    pub demo: bool,
    pub issuer_url: Option<String>,
    pub proof_store_url: Option<String>,
    /// The wallet holds a credential.
    pub enrolled: bool,
    /// A message can be signed today, renewing first if a new month has begun.
    pub can_sign: bool,
    /// The enrollment period is over: only a new sign-in gets a credential.
    pub needs_sign_in: bool,
    pub claim_label: Option<String>,
    pub issuer_name: Option<String>,
    pub valid_from: Option<String>,
    pub valid_until: Option<String>,
    /// Set when a new pseudonym has been issued that starts on a later day.
    pub starts_on: Option<String>,
    /// Last day the wallet renews by itself.
    pub eligible_until: Option<String>,
    pub pseudonyms_used: Option<u32>,
    pub pseudonyms_max: Option<u32>,
    /// A new pseudonym has been asked for and starts with the next credential.
    pub change_requested: bool,
    pub messages_signed: u32,
}

/// What a signature would cover, to show before asking for approval.
#[derive(uniffi::Record, Debug, Clone, PartialEq, Eq)]
pub struct SignPreview {
    /// The exact text that will be signed.
    pub canonical_text: String,
    /// Warnings about characters that could make the text look different from what is signed.
    pub warnings: Vec<String>,
}

/// A message that has been signed and whose proof has been stored.
#[derive(uniffi::Record, Debug, Clone, PartialEq, Eq)]
pub struct SignedMessage {
    /// The message with its code at the end, ready to paste or share.
    pub text: String,
    pub marker: String,
    /// The exact text the signature covers.
    pub canonical_text: String,
    /// False in the built-in demo, which has no proof store: the code alone is then
    /// not enough for anyone else to check the message.
    pub checkable_by_others: bool,
    /// Only in the built-in demo: the same message followed by its proof, as text.
    /// Another phone with this app in the built-in demo can check that.
    pub text_with_proof: Option<String>,
}

/// The result of checking one signed part of a text.
#[derive(uniffi::Record, Debug, Clone, PartialEq, Eq)]
pub struct Checked {
    pub marker: String,
    /// The text this code covers.
    pub content: String,
    /// `verified`, `invalid`, `expired`, `revoked` or `unavailable`.
    pub status: String,
    /// The finer reason, such as `content_mismatch` or `proof_not_found`.
    pub reason: String,
    /// A few words for the top of a result.
    pub headline: String,
    /// One or two sentences that explain the result.
    pub detail: String,
    pub claim_label: Option<String>,
    pub issuer_name: Option<String>,
    /// True if the proof comes from a stand-in issuer. The app must say so.
    pub demo: bool,
    pub signed_on: Option<String>,
    /// The signer's tag: the same for everything one pseudonym signed that day.
    pub tag: Option<String>,
    /// True if the tag lasts on one platform instead of changing each day.
    pub lasting_tag: bool,
    /// True if the proof came along with the message, not from a proof store or this phone.
    pub proof_came_with_message: bool,
}

/// One message this wallet has signed.
#[derive(uniffi::Record, Debug, Clone, PartialEq, Eq)]
pub struct SignedEntry {
    pub marker: String,
    pub signed_on: String,
    /// The start of the signed text.
    pub preview: String,
}

#[derive(Serialize, Deserialize, Clone)]
struct Servers {
    issuer: String,
    proof_store: String,
    /// The trust policy for these servers, as JSON.
    policy: String,
}

#[derive(Serialize, Deserialize, Clone)]
struct Kept {
    sealed: String,
    receipt: String,
}

#[derive(Serialize, Deserialize, Clone)]
struct Published {
    marker: String,
    /// Lets this wallet withdraw the proof from a proof store. None for proofs kept on the phone.
    delete_token: Option<String>,
    signed_on: Date,
    preview: String,
}

#[derive(Serialize, Deserialize, Clone)]
struct PendingSignIn {
    state: String,
    verifier: String,
}

#[derive(Serialize, Deserialize, Default, Clone)]
struct State {
    /// None means the built-in demo.
    servers: Option<Servers>,
    /// One credential per calendar month, oldest first.
    #[serde(default)]
    credentials: Vec<Credential>,
    renewal_token: Option<String>,
    #[serde(default)]
    change_pseudonym: bool,
    pseudonyms: Option<(u32, u32)>,
    eligible_until: Option<Date>,
    /// The demo issuer's part of the pseudonym, kept so that the demo can renew it.
    demo_nym_entropy: Option<String>,
    #[serde(default)]
    published: Vec<Published>,
    /// Sealed proofs kept on this phone, by lookup identifier. Used by the demo.
    #[serde(default)]
    kept: BTreeMap<String, Kept>,
    sign_in: Option<PendingSignIn>,
}

impl State {
    fn credential_for(&self, day: Date) -> Option<&Credential> {
        self.credentials.iter().find(|c| c.valid_from <= day && day <= c.valid_until)
    }

    fn latest(&self) -> Option<&Credential> {
        self.credentials.iter().max_by_key(|c| c.valid_from)
    }

    fn policy(&self) -> Result<TrustPolicy, CivicProofError> {
        match &self.servers {
            Some(servers) => TrustPolicy::from_json(&servers.policy).map_err(invalid),
            None => demo_policy(),
        }
    }

    fn push_credential(&mut self, credential: Credential) {
        self.credentials.push(credential);
        // A credential signs only inside its month, so older ones are of no further use.
        let keep_from = self.credentials.len().saturating_sub(3);
        self.credentials.drain(..keep_from);
    }
}

fn invalid(e: impl std::fmt::Display) -> CivicProofError {
    CivicProofError::Invalid(e.to_string())
}

fn unreachable(what: &str, e: impl std::fmt::Display) -> CivicProofError {
    CivicProofError::Unreachable(format!("{what} could not be reached: {e}"))
}

fn date(s: &str) -> Result<Date, CivicProofError> {
    Date::parse(s).map_err(invalid)
}

fn demo_key() -> Result<IssuerSigningKey, CivicProofError> {
    IssuerSigningKey::from_seed(DEMO_ISSUER, DEMO_KID, DEMO_SEED).map_err(invalid)
}

fn demo_store_key() -> Result<ReceiptSigningKey, CivicProofError> {
    ReceiptSigningKey::from_seed(DEMO_STORE_KID, DEMO_SEED).map_err(invalid)
}

fn demo_policy() -> Result<TrustPolicy, CivicProofError> {
    Ok(TrustPolicy {
        version: 1,
        issuers: vec![TrustedIssuer {
            id: DEMO_ISSUER.into(),
            name: "Demo issuer inside this app (no real identity)".into(),
            jurisdiction: "DK".into(),
            demo: true,
            claims: vec![claims::DK_CPR_REGISTERED.into()],
            keys: vec![demo_key()?.public_key_entry()],
        }],
        resolvers: vec![],
        receipt_keys: vec![demo_store_key()?.public_key_entry()],
    })
}

fn http() -> ureq::Agent {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(15)))
        .build()
        .into()
}

fn random_token(bytes: usize) -> Result<String, CivicProofError> {
    let mut buf = vec![0u8; bytes];
    getrandom::fill(&mut buf).map_err(|e| invalid(format!("no system randomness: {e}")))?;
    Ok(b64::encode(buf))
}

fn sha256_b64(text: &str) -> String {
    b64::encode(Sha256::digest(text.as_bytes()))
}

/// A proof that came along with a message.
struct Carried {
    sealed: Vec<u8>,
    receipt: Option<Receipt>,
}

/// A proof as text, to send along with its message: the bundle of the protocol's
/// "Keeping a proof", on one line. It holds the sealed proof and the receipt for it,
/// each in base64url. Only someone who also has the message's code can open it.
fn carried_text(sealed: &[u8], receipt: &Receipt) -> String {
    format!("{CARRIED_OPEN}{}.{}]", b64::encode(sealed), b64::encode(receipt.to_json()))
}

/// Where proofs that travel with a message are in `text`, as byte ranges that include the brackets.
fn carried_spans(text: &str) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut from = 0;
    while let Some(found) = text[from..].find(CARRIED_OPEN) {
        let start = from + found;
        let inside = start + CARRIED_OPEN.len();
        match text[inside..].find(']') {
            Some(close) if close <= MAX_CARRIED_CHARS => {
                spans.push((start, inside + close + 1));
                from = inside + close + 1;
            }
            _ => from = inside,
        }
    }
    spans
}

/// The proofs that came along in `text`. Anything that does not decode is left out.
fn carried_proofs(text: &str) -> Vec<Carried> {
    carried_spans(text)
        .into_iter()
        .filter_map(|(start, end)| {
            // Mail and chat programs may have broken the long line: spaces and line breaks do not count.
            let inside: String = text[start + CARRIED_OPEN.len()..end - 1].chars().filter(|c| !c.is_whitespace()).collect();
            let (sealed, receipt) = inside.split_once('.').unwrap_or((inside.as_str(), ""));
            let sealed = b64::decode(sealed)
                .ok()
                .filter(|bytes| !bytes.is_empty() && bytes.len() <= seal::MAX_SEALED_BYTES)?;
            let receipt = b64::decode(receipt).ok().and_then(|json| Receipt::from_json(&json).ok());
            Some(Carried { sealed, receipt })
        })
        .collect()
}

/// `text` without the proofs that travel in it.
fn without_carried(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    for (start, end) in carried_spans(text) {
        out.push_str(&text[from..start]);
        from = end;
    }
    out.push_str(&text[from..]);
    out
}

fn preview_of(text: &str) -> String {
    let mut preview: String = text.chars().take(80).collect();
    if text.chars().count() > 80 {
        preview.pop();
        preview.push('…');
    }
    preview
}

fn name_of<T: Serialize>(value: &T) -> String {
    serde_json::to_value(value).ok().and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default()
}

/// What the issuer returns with every credential.
#[derive(Deserialize)]
struct Issued {
    response: IssuanceResponse,
    renewal_token: Option<String>,
    pseudonyms_used: u32,
    pseudonyms_max: u32,
    eligible_until: Date,
}

/// What the issuer returns when a sign-in extended the enrollment of a wallet that kept its pseudonym.
#[derive(Deserialize)]
struct Standing {
    pseudonyms_used: u32,
    pseudonyms_max: u32,
    eligible_until: Date,
}

/// Reads an issuer's JSON answer, turning a refusal into its message.
fn issuer_answer(mut response: ureq::http::Response<ureq::Body>, what: &str) -> Result<serde_json::Value, CivicProofError> {
    let status = response.status().as_u16();
    let body: serde_json::Value = response.body_mut().read_json().unwrap_or_default();
    if status != 200 {
        return Err(CivicProofError::Refused(format!(
            "The issuer refused {what}: {}",
            body["message"].as_str().unwrap_or("no reason was given.")
        )));
    }
    Ok(body)
}

/// What a proof store answered for a marker.
struct Fetched {
    sealed: Option<Vec<u8>>,
    state: &'static str,
    stored_on: Option<Date>,
}

fn fetch_sealed(agent: &ureq::Agent, store: &str, lookup_id: &str, policy: &TrustPolicy) -> Fetched {
    let none = |state| Fetched {
        sealed: None,
        state,
        stored_on: None,
    };
    let Ok(mut response) = agent.get(&format!("{store}/v1/proofs/{lookup_id}")).call() else {
        return none("unreachable");
    };
    match response.status().as_u16() {
        200 => {
            let header = |name: &str| response.headers().get(name).and_then(|v| v.to_str().ok()).map(str::to_owned);
            let plain_date = header("x-stored-on").and_then(|v| Date::parse(&v).ok());
            let receipt = header("x-receipt")
                .and_then(|v| b64::decode(&v).ok())
                .and_then(|json| Receipt::from_json(&json).ok());
            let Ok(sealed) = response.body_mut().with_config().limit(seal::MAX_SEALED_BYTES as u64).read_to_vec() else {
                return none("unreachable");
            };
            // With receipt keys in the policy, only a signed receipt counts as the storage day.
            let stored_on = if policy.receipt_keys.is_empty() {
                plain_date
            } else {
                receipt.as_ref().and_then(|r| receipt_date(r, lookup_id, &sealed, policy))
            };
            Fetched {
                sealed: Some(sealed),
                state: "found",
                stored_on,
            }
        }
        404 => none("not_found"),
        410 => none("withdrawn"),
        _ => none("unreachable"),
    }
}

/// Plain words for a result. The apps show these as they are.
fn describe(v: &Verification) -> (String, String) {
    use civic_proof_core::verify::Reason;
    use civic_proof_core::Status;
    let label = v.claim_label.as_deref().unwrap_or("A credential claim");
    let demo = if v.demo_issuer {
        " This comes from a demo issuer, not from a real credential."
    } else {
        ""
    };
    let (headline, detail) = match (v.status, v.reason) {
        (Status::Verified, Reason::OkHistorical) => (
            "Verified".to_owned(),
            format!(
                "{label}. The text is unchanged. The proof was stored on {}, while its credential was valid.{demo}",
                v.stored_on.map(|d| d.to_string()).unwrap_or_default()
            ),
        ),
        (Status::Verified, _) => (
            "Verified".to_owned(),
            format!("{label}. The text is unchanged. The proof does not say who the person is.{demo}"),
        ),
        (Status::Invalid, Reason::ContentMismatch) => (
            "Not the signed text".to_owned(),
            "The text does not match what was signed. It was changed, or the code was copied onto other text.".to_owned(),
        ),
        (Status::Invalid, Reason::ContextMismatch) => ("Made for another place".to_owned(), "The proof was made for a different platform.".to_owned()),
        (Status::Invalid, _) => ("Not valid".to_owned(), "The proof behind this code does not hold.".to_owned()),
        (Status::Expired, _) => (
            "Expired".to_owned(),
            format!(
                "The text is unchanged, but the credential ended on {} and nothing shows the proof existed before that.",
                v.valid_until.map(|d| d.to_string()).unwrap_or_default()
            ),
        ),
        (Status::Revoked, _) => ("Revoked".to_owned(), "The issuer's key behind this proof has been revoked.".to_owned()),
        (Status::Unavailable, Reason::ProofNotFound) => (
            "Cannot be checked".to_owned(),
            "No proof is stored for this code. That does not mean the message is fake.".to_owned(),
        ),
        (Status::Unavailable, Reason::ProofWithdrawn) => ("Withdrawn".to_owned(), "The signer withdrew this proof.".to_owned()),
        (Status::Unavailable, Reason::ResolverUnreachable) => ("Cannot be checked now".to_owned(), "The proof store could not be reached.".to_owned()),
        (Status::Unavailable, Reason::UnknownIssuer) => (
            "Unknown issuer".to_owned(),
            "The proof comes from an issuer this app does not know, so it is not shown as verified.".to_owned(),
        ),
        (Status::Unavailable, _) => ("Cannot be checked".to_owned(), "The stored proof could not be read by this app.".to_owned()),
        (Status::Unverified, _) => ("Not signed".to_owned(), "No code was found.".to_owned()),
    };
    (headline, detail)
}

/// The wallet. Calls that reach an issuer or a proof store wait for the answer, so
/// an app makes them off its main thread.
#[derive(uniffi::Object)]
pub struct Wallet {
    store: Arc<dyn SecretStore>,
    state: Mutex<State>,
}

impl Wallet {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn save(&self, state: &State) {
        self.store.save(serde_json::to_string(state).expect("serializable"));
    }

    /// Fetches the next monthly credential: from the stand-in issuer in the demo, from the real one otherwise.
    fn renew(state: &mut State, today: Date) -> Result<(), CivicProofError> {
        let policy = state.policy()?;
        let latest = state.latest().cloned().ok_or_else(|| invalid("This wallet holds no credential."))?;
        let Some(servers) = state.servers.clone() else {
            let entropy = state
                .demo_nym_entropy
                .clone()
                .ok_or_else(|| invalid("The demo credential cannot be renewed. Get a new one."))?;
            let (request, issuance) = begin_renewal(&latest).map_err(invalid)?;
            // Like the real issuer, the stand-in issues for the current month, or for the one after the latest credential.
            let month = if latest.valid_until < today { today } else { latest.valid_until.next_month() };
            let (from, until) = month.month_period();
            let response = demo_key()?
                .reissue(&request, claims::DK_CPR_REGISTERED, from, until, &entropy)
                .map_err(invalid)?;
            state.push_credential(finish_issuance(&issuance, &response, &policy).map_err(invalid)?);
            return Ok(());
        };
        let token = state.renewal_token.clone().ok_or_else(|| invalid("This wallet is not enrolled."))?;
        let agent = http();
        let issuer = &servers.issuer;
        let challenge_answer = agent
            .post(&format!("{issuer}/renewal/challenge"))
            .send_json(json!({ "token": token }))
            .map_err(|e| unreachable("The issuer", e))?;
        let body = issuer_answer(challenge_answer, "the renewal")?;
        let challenge = body["challenge"].as_str().ok_or_else(|| invalid("The issuer answered unexpectedly."))?;

        let proof = create_renewal_proof(challenge, &latest, &policy).map_err(invalid)?;
        let change = state.change_pseudonym;
        // Continuing a pseudonym means committing to the same secret again; changing it, to a new one.
        let (request, issuance) = if change { begin_issuance() } else { begin_renewal(&latest) }.map_err(invalid)?;
        let response = agent
            .post(&format!("{issuer}/renewal"))
            .send_json(json!({ "token": token, "challenge": challenge, "proof": proof, "request": request, "change_pseudonym": change }))
            .map_err(|e| unreachable("The issuer", e))?;
        if change && response.status().as_u16() == 429 {
            // No pseudonym left this year. Drop the request and carry on with the current one.
            state.change_pseudonym = false;
            return Self::renew(state, today);
        }
        let issued: Issued = serde_json::from_value(issuer_answer(response, "the renewal")?).map_err(|_| invalid("The issuer answered unexpectedly."))?;
        let credential = finish_issuance(&issuance, &issued.response, &policy).map_err(|e| invalid(format!("The issuer's answer was not accepted: {e}")))?;
        state.push_credential(credential);
        state.change_pseudonym = false;
        state.pseudonyms = Some((issued.pseudonyms_used, issued.pseudonyms_max));
        state.eligible_until = Some(issued.eligible_until);
        Ok(())
    }

    /// Makes sure the wallet holds a credential for `today`, renewing if a new month has begun.
    fn keep_current(state: &mut State, today: Date) -> Result<(), CivicProofError> {
        if state.credentials.is_empty() {
            return Err(invalid("This wallet holds no credential yet."));
        }
        if state.credential_for(today).is_none() {
            if let Some(starts) = state.latest().map(|c| c.valid_from).filter(|from| *from > today) {
                return Err(invalid(format!("This wallet's pseudonym starts on {starts}. Until then it cannot sign.")));
            }
            Self::renew(state, today)?;
        }
        // In the last week of a month, fetch next month's credential ahead of time. Failing here is harmless.
        let month_end = today.month_period().1;
        if state.servers.is_some() && month_end.day() - today.day() < 7 && state.credential_for(today.next_month()).is_none() {
            let mut ahead = state.clone();
            if Self::renew(&mut ahead, today).is_ok() {
                *state = ahead;
            }
        }
        Ok(())
    }

    fn status_of(state: &State, today: Date) -> WalletStatus {
        let policy = state.policy().ok();
        let current = state.credential_for(today).or_else(|| state.latest());
        let issuer = current.and_then(|c| policy.as_ref().and_then(|p| p.issuer(&c.issuer)));
        let renewable = match &state.servers {
            None => state.demo_nym_entropy.is_some(),
            Some(_) => state.renewal_token.is_some() && state.eligible_until.is_some_and(|until| today <= until),
        };
        let starts_on = state
            .latest()
            .map(|c| c.valid_from)
            .filter(|from| *from > today && state.credential_for(today).is_none());
        let has_current = state.credential_for(today).is_some();
        let enrolled = !state.credentials.is_empty();
        WalletStatus {
            demo: state.servers.is_none(),
            issuer_url: state.servers.as_ref().map(|s| s.issuer.clone()),
            proof_store_url: state.servers.as_ref().map(|s| s.proof_store.clone()),
            enrolled,
            can_sign: has_current || (enrolled && starts_on.is_none() && renewable),
            needs_sign_in: enrolled && !has_current && starts_on.is_none() && !renewable,
            claim_label: current.map(|c| {
                claims::claim_info(&c.claim)
                    .map(|info| info.label.to_owned())
                    .unwrap_or_else(|| c.claim.clone())
            }),
            issuer_name: current.map(|c| issuer.map(|i| i.name.clone()).unwrap_or_else(|| c.issuer.clone())),
            valid_from: current.map(|c| c.valid_from.to_string()),
            valid_until: current.map(|c| c.valid_until.to_string()),
            starts_on: starts_on.map(|d| d.to_string()),
            eligible_until: state.eligible_until.map(|d| d.to_string()),
            pseudonyms_used: state.pseudonyms.map(|p| p.0),
            pseudonyms_max: state.pseudonyms.map(|p| p.1),
            change_requested: state.change_pseudonym,
            messages_signed: state.published.len() as u32,
        }
    }

    /// Exchanges a one-time code from a sign-in for a credential, or for a longer enrollment.
    fn exchange(state: &mut State, code: &str, verifier: &str, today: Date) -> Result<(), CivicProofError> {
        let servers = state.servers.clone().ok_or_else(|| invalid("The built-in demo has no sign-in."))?;
        let policy = state.policy()?;
        let (request, issuance) = begin_issuance().map_err(invalid)?;
        let mut body = json!({ "code": code, "code_verifier": verifier, "request": request });
        // A wallet that already holds a pseudonym shows its token, so that the sign-in
        // extends the enrollment and the pseudonym carries on.
        if let Some(token) = state.renewal_token.clone().filter(|_| !state.credentials.is_empty()) {
            body["renewal_token"] = token.into();
        }
        let response = http()
            .post(&format!("{}/credential", servers.issuer))
            .send_json(body)
            .map_err(|e| unreachable("The issuer", e))?;
        let answer = issuer_answer(response, "to issue a credential")?;
        if answer["extended"] == true {
            let standing: Standing = serde_json::from_value(answer).map_err(|_| invalid("The issuer answered unexpectedly."))?;
            state.pseudonyms = Some((standing.pseudonyms_used, standing.pseudonyms_max));
            state.eligible_until = Some(standing.eligible_until);
            // Fetch this month's credential now if the old enrollment had run out.
            return Self::keep_current(state, today);
        }
        let issued: Issued = serde_json::from_value(answer).map_err(|_| invalid("The issuer answered unexpectedly."))?;
        let credential = finish_issuance(&issuance, &issued.response, &policy).map_err(|e| invalid(format!("The issuer's answer was not accepted: {e}")))?;
        // This sign-in started a new pseudonym. Credentials of the previous one are dropped.
        state.credentials = vec![credential];
        state.renewal_token = issued.renewal_token;
        state.change_pseudonym = false;
        state.pseudonyms = Some((issued.pseudonyms_used, issued.pseudonyms_max));
        state.eligible_until = Some(issued.eligible_until);
        Ok(())
    }

    /// Runs a change on a copy of the state and keeps it, saved, only if the change succeeded.
    fn change<T>(&self, change: impl FnOnce(&mut State) -> Result<T, CivicProofError>) -> Result<T, CivicProofError> {
        let mut guard = self.lock();
        let mut next = guard.clone();
        let result = change(&mut next)?;
        self.save(&next);
        *guard = next;
        Ok(result)
    }
}

#[uniffi::export]
impl Wallet {
    /// Opens the wallet saved in `store`, or a new one in the built-in demo if nothing is saved.
    #[uniffi::constructor]
    pub fn open(store: Arc<dyn SecretStore>) -> Result<Arc<Self>, CivicProofError> {
        let state = match store.load().filter(|saved| !saved.trim().is_empty()) {
            Some(saved) => serde_json::from_str(&saved).map_err(|e| invalid(format!("The saved wallet cannot be read: {e}")))?,
            None => State::default(),
        };
        Ok(Arc::new(Self {
            store,
            state: Mutex::new(state),
        }))
    }

    /// What to show about the wallet on `today`. Never uses the network.
    pub fn status(&self, today: String) -> Result<WalletStatus, CivicProofError> {
        Ok(Self::status_of(&self.lock(), date(&today)?))
    }

    /// Gets a demo credential from the stand-in issuer inside the app. It starts a new pseudonym.
    pub fn enroll_demo(&self, today: String) -> Result<WalletStatus, CivicProofError> {
        let today = date(&today)?;
        self.change(|state| {
            if state.servers.is_some() {
                return Err(invalid("This wallet is connected to an issuer. Sign in there instead."));
            }
            let (request, issuance) = begin_issuance().map_err(invalid)?;
            let (from, until) = today.month_period();
            let response = demo_key()?.issue(&request, claims::DK_CPR_REGISTERED, from, until).map_err(invalid)?;
            let credential = finish_issuance(&issuance, &response, &demo_policy()?).map_err(invalid)?;
            state.credentials = vec![credential];
            state.demo_nym_entropy = Some(response.nym_entropy);
            Ok(Self::status_of(state, today))
        })
    }

    /// Connects the wallet to an issuer and a proof store, with the trust policy that
    /// names their keys. Whatever the wallet held before is dropped.
    pub fn connect(&self, issuer_url: String, proof_store_url: String, policy_json: String) -> Result<(), CivicProofError> {
        TrustPolicy::from_json(&policy_json).map_err(|e| invalid(format!("The trust policy cannot be used: {e}")))?;
        let clean = |url: String, what: &str| {
            let url = url.trim().trim_end_matches('/').to_owned();
            if url.starts_with("https://") || url.starts_with("http://") {
                Ok(url)
            } else {
                Err(invalid(format!("The address of the {what} must begin with https://")))
            }
        };
        let servers = Servers {
            issuer: clean(issuer_url, "issuer")?,
            proof_store: clean(proof_store_url, "proof store")?,
            policy: policy_json,
        };
        self.change(|state| {
            *state = State {
                servers: Some(servers),
                ..State::default()
            };
            Ok(())
        })
    }

    /// Goes back to the built-in demo. Whatever the wallet held before is dropped.
    pub fn use_demo(&self) -> Result<(), CivicProofError> {
        self.change(|state| {
            *state = State::default();
            Ok(())
        })
    }

    /// Starts a sign-in at the issuer. Returns the address to open in the system's
    /// sign-in sheet. The issuer sends the person back to an address that begins with
    /// `civicproof://wallet/enroll`, which the app passes to [`Wallet::finish_sign_in`].
    pub fn begin_sign_in(&self) -> Result<String, CivicProofError> {
        self.change(|state| {
            let servers = state.servers.clone().ok_or_else(|| invalid("The built-in demo has no sign-in."))?;
            let pending = PendingSignIn {
                state: random_token(24)?,
                verifier: random_token(32)?,
            };
            let url = format!(
                "{}/authorize?redirect_uri={}&state={}&code_challenge={}",
                servers.issuer,
                SIGN_IN_RETURN.replace(':', "%3A").replace('/', "%2F"),
                pending.state,
                sha256_b64(&pending.verifier)
            );
            state.sign_in = Some(pending);
            Ok(url)
        })
    }

    /// Finishes a sign-in with the address the issuer sent the person back to.
    pub fn finish_sign_in(&self, return_url: String, today: String) -> Result<WalletStatus, CivicProofError> {
        let today = date(&today)?;
        let query = return_url
            .strip_prefix(SIGN_IN_RETURN)
            .and_then(|rest| rest.strip_prefix('?'))
            .ok_or_else(|| invalid("This is not an answer to a sign-in."))?;
        let param = |name: &str| {
            query
                .split('&')
                .find_map(|pair| pair.strip_prefix(name).and_then(|value| value.strip_prefix('=')))
        };
        let (code, returned_state) = (param("code"), param("state"));
        // A sign-in is answered once: it is forgotten before anything is checked, whatever happens next.
        let pending = self.change(|state| Ok(state.sign_in.take()))?;
        let pending = pending.ok_or_else(|| invalid("No sign-in was started from this wallet."))?;
        let code = code
            .filter(|_| returned_state == Some(pending.state.as_str()))
            .ok_or_else(|| invalid("This answer does not belong to the sign-in started from this wallet. Nothing was issued."))?;
        self.change(|state| {
            Self::exchange(state, code, &pending.verifier, today)?;
            Ok(Self::status_of(state, today))
        })
    }

    /// Signs in as one of the demo issuer's fictional people, without a browser. Only
    /// an issuer with the mock sign-in answers this. A real one has no such door.
    pub fn sign_in_as_test_identity(&self, identity: String, today: String) -> Result<WalletStatus, CivicProofError> {
        let today = date(&today)?;
        self.change(|state| {
            let servers = state.servers.clone().ok_or_else(|| invalid("The built-in demo has no sign-in."))?;
            let verifier = random_token(32)?;
            let login = http()
                .post(&format!("{}/mock-broker/login", servers.issuer))
                .send_json(json!({ "identity": identity, "code_challenge": sha256_b64(&verifier) }))
                .map_err(|e| unreachable("The issuer", e))?;
            let body = issuer_answer(login, "the test sign-in")?;
            let code = body["code"].as_str().ok_or_else(|| invalid("The issuer answered unexpectedly."))?;
            Self::exchange(state, code, &verifier, today)?;
            Ok(Self::status_of(state, today))
        })
    }

    /// Fetches this month's credential if a new month has begun, and next month's in
    /// the last week of a month. An app calls this when it opens and from a background task.
    pub fn renew_if_due(&self, today: String) -> Result<WalletStatus, CivicProofError> {
        let today = date(&today)?;
        self.change(|state| {
            if !state.credentials.is_empty() {
                Self::keep_current(state, today)?;
            }
            Ok(Self::status_of(state, today))
        })
    }

    /// Asks for a new pseudonym. It starts with next month's credential, and the
    /// issuer allows a limited number a year.
    pub fn request_new_pseudonym(&self, today: String) -> Result<WalletStatus, CivicProofError> {
        let today = date(&today)?;
        self.change(|state| {
            if state.servers.is_none() {
                return Err(invalid("In the built-in demo, get a new demo credential instead."));
            }
            state.change_pseudonym = true;
            // If next month's credential was already fetched, the change applies a month later.
            let mut ahead = state.clone();
            if Self::renew(&mut ahead, today).is_ok() {
                *state = ahead;
            }
            Ok(Self::status_of(state, today))
        })
    }

    /// The exact text a signature would cover, and warnings about it. The app shows
    /// this and asks for approval before it calls [`Wallet::sign`].
    pub fn preview(&self, text: String) -> SignPreview {
        let to_sign = unsigned_tail(&text);
        SignPreview {
            canonical_text: canon::canonicalize(to_sign),
            warnings: lint::lint_text(to_sign)
                .into_iter()
                .map(|w| format!("{} ({} found)", w.message, w.count))
                .collect(),
        }
    }

    /// Signs `text` on the device and stores the sealed proof, so that the code never
    /// exists without its proof. With `context` the message is bound to that
    /// platform; with `lasting` as well, its tag stays the same there.
    pub fn sign(&self, text: String, today: String, context: Option<String>, lasting: bool) -> Result<SignedMessage, CivicProofError> {
        let today = date(&today)?;
        let to_sign = unsigned_tail(&text);
        if canon::canonicalize(to_sign).is_empty() {
            return Err(invalid("There is no text to sign."));
        }
        self.change(|state| {
            Self::keep_current(state, today)?;
            let policy = state.policy()?;
            let credential = state
                .credential_for(today)
                .ok_or_else(|| invalid("This wallet holds no credential for today."))?;
            let auth = match (lasting, context.as_deref()) {
                (true, Some(context)) => authorize_lasting(to_sign, credential, &policy, today, context),
                (true, None) => return Err(invalid("A lasting tag needs a platform to last on.")),
                (false, context) => authorize_text(to_sign, credential, &policy, today, context),
            }
            .map_err(invalid)?;

            let mut carried = None;
            let delete_token = match &state.servers {
                Some(servers) => {
                    let token = random_token(24)?;
                    let response = http()
                        .put(&format!("{}/v1/proofs/{}", servers.proof_store, auth.lookup_id))
                        .header("content-type", "application/octet-stream")
                        .header("x-delete-token-hash", &sha256_b64(&token))
                        .send(&auth.sealed[..])
                        .map_err(|e| unreachable("The proof store", e))?;
                    if response.status().as_u16() != 201 {
                        return Err(CivicProofError::Refused(format!(
                            "The proof store did not accept the proof (answer {}), so nothing was signed.",
                            response.status().as_u16()
                        )));
                    }
                    Some(token)
                }
                None => {
                    let receipt = demo_store_key()?.sign(&auth.lookup_id, &auth.sealed, today);
                    carried = Some(carried_text(&auth.sealed, &receipt));
                    state.kept.insert(
                        auth.lookup_id.clone(),
                        Kept {
                            sealed: b64::encode(&auth.sealed),
                            receipt: receipt.to_json(),
                        },
                    );
                    None
                }
            };
            let marker = auth.marker.to_string();
            state.published.insert(
                0,
                Published {
                    marker: marker.clone(),
                    delete_token,
                    signed_on: today,
                    preview: preview_of(&auth.canonical_text),
                },
            );
            state.published.truncate(MAX_HISTORY);
            let signed_text = format!("{} {marker}", text.trim_end());
            Ok(SignedMessage {
                text_with_proof: carried.map(|proof| format!("{signed_text}\n{proof}")),
                text: signed_text,
                marker,
                canonical_text: auth.canonical_text,
                checkable_by_others: state.servers.is_some(),
            })
        })
    }

    /// Checks every signed part of `text`. An empty answer means the text carries no
    /// code. A message that was bound to one platform verifies only when
    /// `expected_context` names that platform; for ordinary public posts it is nothing.
    ///
    /// In the built-in demo there is no proof store to ask. A proof that came along
    /// in the text ([`SignedMessage::text_with_proof`]) is used instead. It is checked
    /// like any other: against the text, and against the demo issuer's key.
    pub fn check(&self, text: String, today: String, expected_context: Option<String>) -> Result<Vec<Checked>, CivicProofError> {
        let today = date(&today)?;
        let state = self.lock().clone();
        let policy = state.policy()?;
        let agent = http();
        // A connected wallet asks its proof store, and nothing else.
        let came_along = if state.servers.is_none() { carried_proofs(&text) } else { Vec::new() };
        let mut results = Vec::new();
        for segment in signed_segments(&text) {
            let lookup_id = seal::lookup_id(&segment.marker.secret);
            let mut proof_came_with_message = false;
            let fetched = match (state.kept.get(&lookup_id), &state.servers) {
                (Some(kept), _) => {
                    let sealed = b64::decode(&kept.sealed).unwrap_or_default();
                    let stored_on = Receipt::from_json(kept.receipt.as_bytes())
                        .ok()
                        .and_then(|receipt| receipt_date(&receipt, &lookup_id, &sealed, &policy));
                    Fetched {
                        sealed: Some(sealed),
                        state: "found",
                        stored_on,
                    }
                }
                (None, Some(servers)) => fetch_sealed(&agent, &servers.proof_store, &lookup_id, &policy),
                // A proof belongs to this code if the code opens it.
                (None, None) => match came_along.iter().find(|c| seal::open(&segment.marker.secret, &c.sealed).is_ok()) {
                    Some(carried) => {
                        proof_came_with_message = true;
                        Fetched {
                            sealed: Some(carried.sealed.clone()),
                            state: "found",
                            stored_on: carried
                                .receipt
                                .as_ref()
                                .and_then(|receipt| receipt_date(receipt, &lookup_id, &carried.sealed, &policy)),
                        }
                    }
                    None => Fetched {
                        sealed: None,
                        state: "not_found",
                        stored_on: None,
                    },
                },
            };
            let source = match (fetched.state, &fetched.sealed) {
                ("found", Some(bytes)) => ProofSource::Sealed(bytes),
                ("not_found", _) => ProofSource::NotFound,
                ("withdrawn", _) => ProofSource::Withdrawn,
                _ => ProofSource::Unreachable,
            };
            let ctx = VerifyContext {
                today,
                stored_on: fetched.stored_on,
                expected_context: expected_context.clone(),
            };
            let mut v = verify_marked(segment.content, &segment.marker, source, &policy, &ctx);
            let mut content = segment.content.to_owned();
            // A proof that travelled with an earlier message is no part of this one. If the
            // text only matches without it, it was sitting in between.
            if !v.integrity && segment.content.contains(CARRIED_OPEN) {
                let stripped = without_carried(segment.content);
                let again = verify_marked(&stripped, &segment.marker, source, &policy, &ctx);
                if again.integrity {
                    v = again;
                    content = stripped;
                }
            }
            let (headline, mut detail) = describe(&v);
            if proof_came_with_message {
                detail.push_str(" The proof came with the message.");
            } else if state.servers.is_none() && fetched.state == "not_found" {
                // The built-in demo has no proof store, so say what would help.
                detail = "No proof came with this message, and the built-in demo has no proof store to ask. Ask the sender to send the message together with its proof. This does not mean the message is fake.".to_owned();
            }
            results.push(Checked {
                marker: segment.marker.to_string(),
                content: content.trim().to_owned(),
                status: name_of(&v.status),
                reason: name_of(&v.reason),
                headline,
                detail,
                claim_label: v.claim_label.clone(),
                issuer_name: v.issuer_name.clone(),
                demo: v.demo_issuer,
                signed_on: v.signed_on.map(|d| d.to_string()),
                tag: v.pseudonym.clone(),
                lasting_tag: v.pseudonym_scope == Some(Scope::Context),
                proof_came_with_message,
            });
        }
        Ok(results)
    }

    /// The proof behind one of this wallet's demo messages, as text to send along with
    /// it. Nothing for a message whose proof is at a proof store, or that was withdrawn.
    pub fn proof_to_send(&self, marker: String) -> Option<String> {
        let parsed = Marker::parse(&marker).ok()?;
        let state = self.lock();
        let kept = state.kept.get(&seal::lookup_id(&parsed.secret))?;
        let receipt = Receipt::from_json(kept.receipt.as_bytes()).ok()?;
        Some(carried_text(&b64::decode(&kept.sealed).ok()?, &receipt))
    }

    /// The messages this wallet has signed, newest first.
    pub fn history(&self) -> Vec<SignedEntry> {
        self.lock()
            .published
            .iter()
            .map(|p| SignedEntry {
                marker: p.marker.clone(),
                signed_on: p.signed_on.to_string(),
                preview: p.preview.clone(),
            })
            .collect()
    }

    /// Withdraws the proof behind one of this wallet's messages. The message then
    /// shows as withdrawn to anyone who checks it.
    pub fn withdraw(&self, marker: String) -> Result<(), CivicProofError> {
        let parsed = Marker::parse(&marker).map_err(invalid)?;
        let lookup_id = seal::lookup_id(&parsed.secret);
        self.change(|state| {
            let entry = state
                .published
                .iter()
                .find(|p| p.marker == marker)
                .cloned()
                .ok_or_else(|| invalid("This wallet did not sign that message."))?;
            match (&state.servers, &entry.delete_token) {
                (Some(servers), Some(token)) => {
                    let response = http()
                        .delete(&format!("{}/v1/proofs/{lookup_id}", servers.proof_store))
                        .header("x-delete-token", token)
                        .call()
                        .map_err(|e| unreachable("The proof store", e))?;
                    if !matches!(response.status().as_u16(), 204 | 404) {
                        return Err(CivicProofError::Refused("The proof store did not withdraw the proof.".into()));
                    }
                }
                _ => {
                    state.kept.remove(&lookup_id);
                }
            }
            state.published.retain(|p| p.marker != marker);
            Ok(())
        })
    }
}

/// Today's date as the protocol counts it (UTC), for the calls that take `today`.
#[uniffi::export]
pub fn today_utc() -> String {
    Date::today_utc().to_string()
}

/// The address the issuer sends a phone back to after a sign-in. The app registers its scheme.
#[uniffi::export]
pub fn sign_in_return_address() -> String {
    SIGN_IN_RETURN.to_owned()
}
