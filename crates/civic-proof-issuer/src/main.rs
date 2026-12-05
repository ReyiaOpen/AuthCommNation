//! Reference credential issuer for the Civic Proof protocol.
//!
//! **Prototype with a MOCK identity broker.** It issues real cryptographic credentials
//! for fictional test identities so the rest of the system can be demonstrated. Every
//! credential it issues is a demo credential and the trust policy marks this issuer
//! as `demo`, which verifiers must surface.
//!
//! Flow (mirrors an OpenID Connect authorization-code flow with PKCE, as would be used
//! with an authorized MitID broker):
//!
//! 1. The wallet opens `GET /authorize?redirect_uri&state&code_challenge`.
//! 2. The person authenticates with the (mock) broker.
//! 3. The issuer redirects back to the wallet with a one-time `code`.
//! 4. The wallet posts `{ code, code_verifier, request }` to `POST /credential`, where
//!    `request` is a blind commitment to its holder secret, and receives the credential.
//!
//! A credential is valid for one calendar month. Each month the wallet renews it
//! without another sign-in:
//!
//! 5. `POST /renewal/challenge` with its renewal token returns a fresh challenge.
//! 6. `POST /renewal` with a renewal proof over that challenge and a new blind
//!    commitment returns next month's credential.
//!
//! What the issuer keeps is described in [`ledger`]: per person, a count of this
//! year's pseudonyms and what it needs to continue the current one. It keeps no
//! commitments, no signatures and nothing derived from later proofs, and it is never
//! contacted when a message is signed or verified.

mod ledger;
mod mock_broker;

use axum::extract::{Form, Query, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use civic_proof_core::trust::{TrustPolicy, TrustedIssuer};
use civic_proof_core::{b64, claims, Date, IssuanceRequest, IssuerSigningKey, ProofObject};
use clap::{Parser, Subcommand};
use ledger::{Issued, Ledger, Refusal, Renewal};
use mock_broker::{Assurance, BrokerAssertion, TEST_IDENTITIES};
use serde::Deserialize;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tower_http::cors::{Any, CorsLayer};

/// Key material of the demo issuer. Public on purpose: anyone can mint "credentials"
/// under this key, which is why the trust policy flags the issuer as demo.
const INSECURE_DEMO_SEED: &[u8] = b"civic-proof DEMO issuer key material - INSECURE - never use outside demos";

const CODE_TTL: Duration = Duration::from_secs(300);
const MINIMUM_ASSURANCE: Assurance = Assurance::Substantial;

#[derive(Parser)]
#[command(version, about = "Civic Proof reference issuer with a MOCK identity broker (prototype)")]
struct Cli {
    /// Address to listen on.
    #[arg(long, env = "CIVIC_PROOF_ISSUER_LISTEN", default_value = "127.0.0.1:8787")]
    listen: SocketAddr,
    /// Issuer identifier bound into every credential.
    #[arg(long, env = "CIVIC_PROOF_ISSUER_ID", default_value = "demo-issuer.civic-proof.example")]
    issuer_id: String,
    /// Identifier of the signing key.
    #[arg(long, env = "CIVIC_PROOF_ISSUER_KID", default_value = "demo-2026")]
    kid: String,
    /// File with secret key material (at least 32 bytes). Defaults to the public,
    /// insecure demo seed.
    #[arg(long, env = "CIVIC_PROOF_ISSUER_SEED_FILE")]
    seed_file: Option<PathBuf>,
    /// How many pseudonyms a person may start per calendar year. A person holds one
    /// at a time and can change it from one month to the next.
    #[arg(long, default_value_t = ledger::DEFAULT_PSEUDONYMS_PER_YEAR)]
    max_pseudonyms: u32,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Print a trust policy containing this issuer, then exit.
    TrustPolicy {
        /// Resolver base URL to include in the policy.
        #[arg(long, default_value = "http://localhost:8788")]
        resolver: Vec<String>,
    },
}

struct PendingCode {
    assertion: BrokerAssertion,
    code_challenge: String,
    created: Instant,
}

struct AppState {
    key: IssuerSigningKey,
    codes: Mutex<HashMap<String, PendingCode>>,
    /// Who holds a pseudonym, keyed by a salted hash of the broker's subject identifier.
    ledger: Mutex<Ledger>,
    subject_salt: [u8; 32],
}

fn issuer_entry(key: &IssuerSigningKey) -> TrustedIssuer {
    TrustedIssuer {
        id: key.issuer().to_owned(),
        name: "Civic Proof demo issuer (mock identities)".to_owned(),
        jurisdiction: "DK".to_owned(),
        demo: true,
        claims: vec![claims::DK_CPR_REGISTERED.to_owned()],
        keys: vec![key.public_key_entry()],
    }
}

fn random_token() -> String {
    let mut bytes = [0u8; 24];
    getrandom::fill(&mut bytes).expect("system randomness");
    b64::encode(bytes)
}

#[tokio::main]
async fn main() {
    let cli = Cli::parse();
    let seed = match &cli.seed_file {
        Some(path) => std::fs::read(path).unwrap_or_else(|e| {
            eprintln!("cannot read seed file {}: {e}", path.display());
            std::process::exit(2);
        }),
        None => INSECURE_DEMO_SEED.to_vec(),
    };
    let key = IssuerSigningKey::from_seed(&cli.issuer_id, &cli.kid, &seed).unwrap_or_else(|e| {
        eprintln!("cannot derive issuer key: {e}");
        std::process::exit(2);
    });

    if let Some(Command::TrustPolicy { resolver }) = cli.command {
        let policy = TrustPolicy {
            version: 1,
            issuers: vec![issuer_entry(&key)],
            resolvers: resolver,
            receipt_keys: vec![],
        };
        println!("{}", serde_json::to_string_pretty(&policy).expect("serializable"));
        return;
    }

    let mut subject_salt = [0u8; 32];
    getrandom::fill(&mut subject_salt).expect("system randomness");
    let state = Arc::new(AppState {
        key,
        codes: Mutex::new(HashMap::new()),
        ledger: Mutex::new(Ledger::new(cli.max_pseudonyms)),
        subject_salt,
    });

    let api = Router::new()
        .route("/.well-known/civic-proof-issuer", get(metadata))
        .route("/mock-broker/login", post(mock_login_api))
        .route("/credential", post(credential))
        .route("/renewal/challenge", post(renewal_challenge))
        .route("/renewal", post(renewal))
        .layer(CorsLayer::new().allow_origin(Any).allow_methods(Any).allow_headers([header::CONTENT_TYPE]));
    let app = Router::new()
        .route("/", get(index))
        .route("/authorize", get(authorize_page).post(authorize_submit))
        .merge(api)
        .with_state(state);

    let listener = tokio::net::TcpListener::bind(cli.listen).await.unwrap_or_else(|e| {
        eprintln!("cannot listen on {}: {e}", cli.listen);
        std::process::exit(2);
    });
    eprintln!("civic-proof-issuer (DEMO, mock identity broker) listening on http://{}", cli.listen);
    if cli.seed_file.is_none() {
        eprintln!("warning: using the public INSECURE demo key; credentials from this issuer prove nothing");
    }
    axum::serve(listener, app).with_graceful_shutdown(shutdown()).await.expect("server");
}

async fn shutdown() {
    let _ = tokio::signal::ctrl_c().await;
}

// ---------------------------------------------------------------- HTML pages

const PAGE_CSP: &str =
    "default-src 'none'; style-src 'unsafe-inline'; form-action 'self' chrome-extension: moz-extension: civicproof:; base-uri 'none'; frame-ancestors 'none'";

fn html_page(body: String) -> Response {
    let mut response = Html(body).into_response();
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static(PAGE_CSP));
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    response
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

const STYLE: &str = r#"
  :root { color-scheme: light dark; --bg:#f6f4ef; --card:#fff; --ink:#1c2430; --muted:#5b6675; --line:#d9d4c7; --warn-bg:#fff3cd; --warn-ink:#5c4400; --accent:#0b5d57; }
  @media (prefers-color-scheme: dark) { :root { --bg:#14181d; --card:#1d232b; --ink:#e8ecf1; --muted:#9aa6b4; --line:#333c47; --warn-bg:#4a3b00; --warn-ink:#ffe9a3; --accent:#5cc9bf; } }
  * { box-sizing: border-box; }
  body { margin:0; font: 16px/1.5 system-ui, -apple-system, "Segoe UI", sans-serif; background:var(--bg); color:var(--ink); }
  main { max-width: 40rem; margin: 0 auto; padding: 2rem 1.25rem 4rem; }
  .banner { background:var(--warn-bg); color:var(--warn-ink); padding:.75rem 1.25rem; font-weight:600; text-align:center; }
  h1 { font-size:1.5rem; line-height:1.25; margin:1.5rem 0 .5rem; text-wrap:balance; }
  p { margin:.5rem 0 1rem; } .muted { color:var(--muted); }
  .card { background:var(--card); border:1px solid var(--line); border-radius:.75rem; padding:1rem 1.25rem; margin:1rem 0; }
  label.identity { display:flex; gap:.75rem; align-items:flex-start; padding:.75rem; border:1px solid var(--line); border-radius:.5rem; margin:.5rem 0; cursor:pointer; }
  label.identity:has(input:checked) { border-color:var(--accent); outline:2px solid var(--accent); outline-offset:-1px; }
  label.identity strong { display:block; } label.identity span { color:var(--muted); font-size:.875rem; }
  button { font:inherit; font-weight:600; padding:.65rem 1.25rem; border-radius:.5rem; border:0; background:var(--accent); color:var(--card); cursor:pointer; }
  button:focus-visible, input:focus-visible { outline:3px solid var(--accent); outline-offset:2px; }
  code { font: .875em ui-monospace, SFMono-Regular, Menlo, monospace; overflow-wrap:anywhere; }
  ul { padding-left:1.25rem; }
"#;

const BANNER: &str = "MOCK identity broker — this is not MitID. Test identities only. Never enter real credentials.";

async fn index(State(state): State<Arc<AppState>>) -> Response {
    html_page(format!(
        r#"<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>Civic Proof demo issuer</title><style>{STYLE}</style></head><body>
<div class="banner" role="note">{BANNER}</div>
<main><h1>Civic Proof demo issuer</h1>
<p class="muted">Reference issuer for the Authenticated Pseudonymity prototype. It issues demo credentials for fictional test identities.</p>
<div class="card"><p><strong>Issuer</strong> <code>{issuer}</code><br><strong>Key</strong> <code>{kid}</code><br><strong>Claim</strong> <code>{claim}</code></p>
<p class="muted">Trust material: <code>/.well-known/civic-proof-issuer</code></p></div>
<p>Enrollment starts from a wallet (the browser extension or the CLI), not from this page.</p></main></body></html>"#,
        issuer = escape(state.key.issuer()),
        kid = escape(state.key.kid()),
        claim = claims::DK_CPR_REGISTERED,
    ))
}

#[derive(Deserialize)]
struct AuthorizeParams {
    redirect_uri: String,
    state: String,
    code_challenge: String,
}

/// Where the phone apps receive their authorization code. Another app on the phone
/// can claim the same address, which is why the code is useless without the code
/// verifier that only the wallet that started the sign-in holds (PKCE).
const PHONE_APP_REDIRECT: &str = "civicproof://wallet/enroll";

/// Only wallets may receive authorization codes: the enrollment page of a browser
/// extension, or the phone app.
fn valid_redirect_uri(uri: &str) -> bool {
    if uri == PHONE_APP_REDIRECT {
        return true;
    }
    let Some((scheme, rest)) = uri.split_once("://") else {
        return false;
    };
    let Some((host, path)) = rest.split_once('/') else {
        return false;
    };
    let host_ok = match scheme {
        "chrome-extension" => host.len() == 32 && host.bytes().all(|b| (b'a'..=b'p').contains(&b)),
        "moz-extension" => host.len() == 36 && host.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-'),
        _ => false,
    };
    host_ok && path == "enroll.html"
}

fn valid_token(s: &str, min: usize, max: usize) -> bool {
    (min..=max).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn valid_params(p: &AuthorizeParams) -> bool {
    valid_redirect_uri(&p.redirect_uri) && valid_token(&p.state, 16, 128) && valid_token(&p.code_challenge, 43, 43)
}

fn bad_request(message: &str) -> Response {
    let mut response = html_page(format!(
        r#"<!doctype html><html lang="en"><head><meta charset="utf-8"><title>Request not accepted</title><style>{STYLE}</style></head><body>
<div class="banner" role="note">{BANNER}</div><main><h1>Request not accepted</h1><p>{}</p></main></body></html>"#,
        escape(message)
    ));
    *response.status_mut() = StatusCode::BAD_REQUEST;
    response
}

async fn authorize_page(Query(params): Query<AuthorizeParams>) -> Response {
    if !valid_params(&params) {
        return bad_request("This enrollment link is not valid. Start enrollment again from your wallet.");
    }
    let identities: String = TEST_IDENTITIES
        .iter()
        .enumerate()
        .map(|(i, id)| {
            format!(
                r#"<label class="identity"><input type="radio" name="identity" value="{}" {}><div><strong>{}</strong><span>{}</span></div></label>"#,
                id.id,
                if i == 0 { "checked" } else { "" },
                escape(id.display_name),
                escape(id.note)
            )
        })
        .collect();
    html_page(format!(
        r#"<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>Mock sign-in – Civic Proof demo issuer</title><style>{STYLE}</style></head><body>
<div class="banner" role="note">{BANNER}</div>
<main><h1>Choose a test identity</h1>
<p class="muted">A real deployment would send you to an authorized MitID broker here. This prototype lets you pick a fictional person instead.</p>
<form method="post" action="/authorize">
<input type="hidden" name="redirect_uri" value="{redirect_uri}"><input type="hidden" name="state" value="{state}"><input type="hidden" name="code_challenge" value="{challenge}">
<fieldset class="card" style="border-style:solid"><legend>Test identities</legend>{identities}</fieldset>
<div class="card"><strong>What the issuer learns</strong><ul><li>That the broker authenticated you, and at which assurance level</li><li>Whether you have a CPR number (yes or no, never the number)</li></ul>
<strong>What it does not learn</strong><ul><li>Your wallet's holder secret</li><li>Anything you later sign, or where you post it</li></ul></div>
<button type="submit">Continue as selected test identity</button></form></main></body></html>"#,
        redirect_uri = escape(&params.redirect_uri),
        state = escape(&params.state),
        challenge = escape(&params.code_challenge),
    ))
}

#[derive(Deserialize)]
struct AuthorizeForm {
    redirect_uri: String,
    state: String,
    code_challenge: String,
    identity: String,
}

fn new_code(state: &AppState, assertion: BrokerAssertion, code_challenge: String) -> String {
    let code = random_token();
    let mut codes = state.codes.lock().expect("lock");
    codes.retain(|_, pending| pending.created.elapsed() < CODE_TTL);
    codes.insert(
        code.clone(),
        PendingCode {
            assertion,
            code_challenge,
            created: Instant::now(),
        },
    );
    code
}

async fn authorize_submit(State(state): State<Arc<AppState>>, Form(form): Form<AuthorizeForm>) -> Response {
    let params = AuthorizeParams {
        redirect_uri: form.redirect_uri,
        state: form.state,
        code_challenge: form.code_challenge,
    };
    let Some(identity) = mock_broker::find(&form.identity).filter(|_| valid_params(&params)) else {
        return bad_request("This enrollment request is not valid. Start enrollment again from your wallet.");
    };
    let code = new_code(&state, identity.assertion, params.code_challenge);
    Redirect::to(&format!("{}?code={code}&state={}", params.redirect_uri, params.state)).into_response()
}

// ------------------------------------------------------------------ JSON API

fn api_error(status: StatusCode, error: &str, message: &str) -> Response {
    (status, Json(json!({ "error": error, "message": message }))).into_response()
}

async fn metadata(State(state): State<Arc<AppState>>) -> Json<TrustedIssuer> {
    Json(issuer_entry(&state.key))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MockLogin {
    identity: String,
    code_challenge: String,
}

/// Mock-only shortcut for command-line wallets and tests: "authenticates" a test
/// identity without a browser. A real broker integration has no equivalent.
async fn mock_login_api(State(state): State<Arc<AppState>>, Json(body): Json<MockLogin>) -> Response {
    let Some(identity) = mock_broker::find(&body.identity).filter(|_| valid_token(&body.code_challenge, 43, 43)) else {
        return api_error(StatusCode::BAD_REQUEST, "invalid_request", "Unknown test identity or malformed code challenge.");
    };
    Json(json!({ "code": new_code(&state, identity.assertion, body.code_challenge) })).into_response()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CredentialRequest {
    code: String,
    code_verifier: String,
    request: IssuanceRequest,
    /// The renewal token of a wallet that already holds this person's pseudonym.
    /// With it, the sign-in extends the enrollment and `request` is not used.
    #[serde(default)]
    renewal_token: Option<String>,
}

async fn credential(State(state): State<Arc<AppState>>, Json(body): Json<CredentialRequest>) -> Response {
    // Codes are single use: remove before checking anything else.
    let pending = state.codes.lock().expect("lock").remove(&body.code);
    let Some(pending) = pending.filter(|p| p.created.elapsed() < CODE_TTL) else {
        return api_error(
            StatusCode::BAD_REQUEST,
            "invalid_code",
            "The authorization code is unknown, already used or expired.",
        );
    };
    let challenge = b64::encode(Sha256::digest(body.code_verifier.as_bytes()));
    if !valid_token(&body.code_verifier, 43, 128) || challenge != pending.code_challenge {
        return api_error(StatusCode::BAD_REQUEST, "invalid_code", "The code verifier does not match this authorization.");
    }

    let assertion = pending.assertion;
    if assertion.assurance < MINIMUM_ASSURANCE {
        return api_error(
            StatusCode::FORBIDDEN,
            "assurance_too_low",
            &format!(
                "The authentication reached assurance level \"{}\"; \"{}\" or higher is required.",
                assertion.assurance.label(),
                MINIMUM_ASSURANCE.label()
            ),
        );
    }
    if !assertion.has_cpr {
        return api_error(
            StatusCode::FORBIDDEN,
            "not_eligible",
            "The identity source did not attest a registered CPR number, so this claim cannot be issued.",
        );
    }

    let subject: [u8; 32] = Sha256::new()
        .chain_update(state.subject_salt)
        .chain_update(assertion.subject.as_bytes())
        .finalize()
        .into();
    let today = Date::today_utc();
    let mut ledger = state.ledger.lock().expect("lock");
    // A wallet that still holds this person's pseudonym keeps it: the sign-in only
    // starts a new enrollment period. Any other wallet starts a new pseudonym.
    if let Some(Ok(standing)) = body.renewal_token.as_deref().map(|token| ledger.extend(subject, token, today)) {
        eprintln!("enrollment extended to {}", standing.eligible_until);
        return Json(json!({
            "extended": true,
            "pseudonyms_used": standing.pseudonyms_used,
            "pseudonyms_max": standing.pseudonyms_max,
            "eligible_until": standing.eligible_until,
        }))
        .into_response();
    }
    let enrolled = ledger.enroll(subject, &body.request, today, &state.key);
    drop(ledger);
    match enrolled {
        Ok((issued, renewal_token)) => {
            eprintln!(
                "enrolled: {} credential valid {}..{}",
                claims::DK_CPR_REGISTERED,
                issued.response.valid_from,
                issued.response.valid_until
            );
            let mut body = issued_json(&issued);
            body["renewal_token"] = renewal_token.into();
            Json(body).into_response()
        }
        Err(refusal) => refused(refusal),
    }
}

fn issued_json(issued: &Issued) -> serde_json::Value {
    json!({
        "response": issued.response,
        "pseudonyms_used": issued.pseudonyms_used,
        "pseudonyms_max": issued.pseudonyms_max,
        "eligible_until": issued.eligible_until,
    })
}

fn refused(refusal: Refusal) -> Response {
    let status = match refusal {
        Refusal::UnknownToken | Refusal::SignInAgain => StatusCode::UNAUTHORIZED,
        Refusal::PseudonymLimit => StatusCode::TOO_MANY_REQUESTS,
        Refusal::UpToDate => StatusCode::CONFLICT,
        Refusal::BadChallenge | Refusal::BadProof | Refusal::BadRequest => StatusCode::BAD_REQUEST,
    };
    api_error(status, refusal.code(), refusal.message())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ChallengeRequest {
    token: String,
}

/// Step 5: a challenge for the wallet to make its renewal proof over.
async fn renewal_challenge(State(state): State<Arc<AppState>>, Json(body): Json<ChallengeRequest>) -> Response {
    match state.ledger.lock().expect("lock").challenge(&body.token) {
        Ok(challenge) => Json(json!({ "challenge": challenge })).into_response(),
        Err(refusal) => refused(refusal),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RenewalRequest {
    token: String,
    challenge: String,
    proof: ProofObject,
    request: IssuanceRequest,
    #[serde(default)]
    change_pseudonym: bool,
}

/// Step 6: next month's credential, for the same pseudonym or, if asked, a new one.
async fn renewal(State(state): State<Arc<AppState>>, Json(body): Json<RenewalRequest>) -> Response {
    let renewal = Renewal {
        token: &body.token,
        challenge: &body.challenge,
        proof: &body.proof,
        request: &body.request,
        change_pseudonym: body.change_pseudonym,
    };
    let renewed = state.ledger.lock().expect("lock").renew(&renewal, Date::today_utc(), &state.key);
    match renewed {
        Ok(issued) => {
            eprintln!("renewed: credential valid {}..{}", issued.response.valid_from, issued.response.valid_until);
            Json(issued_json(&issued)).into_response()
        }
        Err(refusal) => refused(refusal),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redirect_uri_allowlist() {
        assert!(valid_redirect_uri("chrome-extension://abcdefghijklmnopabcdefghijklmnop/enroll.html"));
        assert!(valid_redirect_uri("moz-extension://3f1c6c1e-8a53-4c0b-9d3c-0d8f6f6a2b11/enroll.html"));
        assert!(valid_redirect_uri("civicproof://wallet/enroll"));
        for bad in [
            "https://evil.example/enroll.html",
            "chrome-extension://abcdefghijklmnopabcdefghijklmnop/other.html",
            "chrome-extension://abcdefghijklmnopabcdefghijklmnoz/enroll.html",
            "chrome-extension://short/enroll.html",
            "chrome-extension://abcdefghijklmnopabcdefghijklmnop/enroll.html?x=1",
            "javascript://abcdefghijklmnopabcdefghijklmnop/enroll.html",
            "civicproof://wallet/enroll?x=1",
            "civicproof://wallet/enroll.html",
            "civicproof://elsewhere/enroll",
            "",
        ] {
            assert!(!valid_redirect_uri(bad), "{bad}");
        }
    }
}
