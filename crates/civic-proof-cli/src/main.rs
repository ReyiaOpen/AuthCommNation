//! `civic-proof` – command-line wallet and verifier.
//!
//! An independent client of the protocol next to the browser extension: it enrolls,
//! renews, signs, publishes, verifies, archives and withdraws proofs using the same
//! core library, and is handy for scripting and for checking what the extension
//! produced.

use civic_proof_core::credential::{begin_issuance, begin_renewal, finish_issuance};
use civic_proof_core::marker::{signed_segments, unsigned_tail, Marker};
use civic_proof_core::renewal::create_renewal_proof;
use civic_proof_core::verify::{Reason, Status, Verification};
use civic_proof_core::{
    authorize_lasting, authorize_text, b64, canon, lint, receipt_date, seal, verify_marked, verify_proof, Credential, Date, IssuanceResponse, ProofObject,
    ProofSource, Receipt, Scope, TrustPolicy, VerifyContext,
};
use clap::{Parser, Subcommand};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

#[derive(Parser)]
#[command(
    name = "civic-proof",
    version,
    about = "Sign and verify messages with privacy-preserving national credentials (prototype)"
)]
struct Cli {
    /// Trust policy: accepted issuers, their keys and the resolvers to query.
    #[arg(long, global = true, env = "CIVIC_PROOF_POLICY", default_value = "config/demo-trust-policy.json")]
    policy: PathBuf,
    /// Wallet file holding the credential and delete tokens. Contains secrets.
    #[arg(long, global = true, env = "CIVIC_PROOF_WALLET", default_value = ".data/cli-wallet.json")]
    wallet: PathBuf,
    /// Resolver base URL (defaults to the first resolver in the trust policy).
    #[arg(long, global = true, env = "CIVIC_PROOF_RESOLVER")]
    resolver: Option<String>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Print the text-v1 canonical form (or digest) of a text.
    Canon {
        /// Print the base64url digest instead of the canonical text.
        #[arg(long)]
        digest: bool,
        /// Input file (default: standard input).
        file: Option<PathBuf>,
    },
    /// Obtain a demo credential from an issuer's MOCK identity broker.
    Enroll {
        /// Issuer base URL.
        #[arg(long, default_value = "http://localhost:8787")]
        issuer: String,
        /// Mock test identity to authenticate as.
        #[arg(long, default_value = "anna")]
        identity: String,
    },
    /// Show the wallet's credentials and pseudonym.
    Status,
    /// Fetch next month's credential now. Signing does this by itself when needed.
    Renew {
        /// Start a new pseudonym with the next credential. A person has one pseudonym
        /// at a time and may start three a year; the change takes effect next month.
        #[arg(long)]
        change_pseudonym: bool,
    },
    /// Authorize a text: publish its sealed proof and print the text with its marker.
    Sign {
        /// Application context to bind the proof to (omit for public messages).
        #[arg(long)]
        context: Option<String>,
        /// Give the proof a pseudonym tag that lasts within the context instead of
        /// one for the day: one identity per platform or per thing reviewed.
        #[arg(long, requires = "context")]
        lasting: bool,
        /// Input file (default: standard input).
        file: Option<PathBuf>,
    },
    /// Verify every marker in a text.
    Verify {
        /// Verify as of this UTC date instead of today.
        #[arg(long)]
        today: Option<Date>,
        /// Application context the proofs must be bound to.
        #[arg(long)]
        context: Option<String>,
        /// Print machine-readable JSON.
        #[arg(long)]
        json: bool,
        /// Input file (default: standard input).
        file: Option<PathBuf>,
    },
    /// Fetch everything needed to verify a marker later without the resolver, and
    /// print it as one archive bundle: the sealed proof, the resolver's signed
    /// receipt for the day it was stored, and the proof in readable form.
    Export {
        /// The marker, e.g. "[cp1:DK:…]".
        marker: String,
    },
    /// Verify content against an archive bundle, without any network access. This is
    /// how a message is checked years later.
    VerifyExported {
        /// File containing the bundle written by `export` (or a bare proof object).
        #[arg(long, alias = "bundle")]
        proof: PathBuf,
        /// Verify as of this UTC date instead of today.
        #[arg(long)]
        today: Option<Date>,
        /// For a bare proof object only: the UTC date on which the proof is known to
        /// have existed. Taken on your word; a bundle's receipt needs no such claim.
        #[arg(long)]
        stored_on: Option<Date>,
        /// Application context the proof must be bound to.
        #[arg(long)]
        context: Option<String>,
        /// Print machine-readable JSON.
        #[arg(long)]
        json: bool,
        /// File with the content (default: standard input).
        file: Option<PathBuf>,
    },
    /// Withdraw a proof you published: delete it from the resolver.
    Withdraw {
        /// The marker of the proof to withdraw.
        marker: String,
    },
}

#[derive(Serialize, Deserialize, Default)]
struct Wallet {
    /// One credential per calendar month, oldest first. All of one pseudonym, unless
    /// it was changed.
    #[serde(default)]
    credentials: Vec<Credential>,
    /// Where to renew, and the token that identifies this wallet there.
    issuer: Option<String>,
    renewal_token: Option<String>,
    /// Ask for a new pseudonym at the next renewal.
    #[serde(default)]
    change_pseudonym: bool,
    /// Pseudonyms started this calendar year, and how many are allowed.
    pseudonyms: Option<(u32, u32)>,
    /// Last day of the enrollment period.
    eligible_until: Option<Date>,
    #[serde(default)]
    published: Vec<Published>,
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

/// What the issuer returns when a sign-in extended the enrollment of a wallet that
/// kept its pseudonym.
#[derive(Deserialize)]
struct Standing {
    pseudonyms_used: u32,
    pseudonyms_max: u32,
    eligible_until: Date,
}

/// Everything needed to verify one marker without the resolver.
#[derive(Serialize, Deserialize)]
struct Bundle {
    marker: String,
    /// The sealed proof, base64url.
    sealed: String,
    /// The resolver's receipt for the day it first stored the proof, if it gave one.
    receipt: Option<Receipt>,
    /// The proof in readable form. Verification uses `sealed`, not this copy.
    proof: ProofObject,
}

impl Wallet {
    fn credential_for(&self, day: Date) -> Option<&Credential> {
        self.credentials.iter().find(|c| c.valid_from <= day && day <= c.valid_until)
    }

    fn latest(&self) -> Option<&Credential> {
        self.credentials.iter().max_by_key(|c| c.valid_from)
    }
}

#[derive(Serialize, Deserialize)]
struct Published {
    marker: String,
    delete_token: String,
    signed_on: Date,
}

type CliResult<T> = Result<T, String>;

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(code) => code,
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::from(3)
        }
    }
}

fn read_input(file: &Option<PathBuf>) -> CliResult<String> {
    match file {
        Some(path) => std::fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display())),
        None => {
            let mut text = String::new();
            std::io::stdin()
                .read_to_string(&mut text)
                .map_err(|e| format!("cannot read standard input: {e}"))?;
            Ok(text)
        }
    }
}

fn load_policy(path: &Path) -> CliResult<TrustPolicy> {
    let json = std::fs::read_to_string(path).map_err(|e| format!("cannot read trust policy {}: {e}", path.display()))?;
    TrustPolicy::from_json(&json).map_err(|e| format!("trust policy {}: {e}", path.display()))
}

fn load_wallet(path: &Path) -> CliResult<Wallet> {
    match std::fs::read_to_string(path) {
        Ok(json) => serde_json::from_str(&json).map_err(|e| format!("wallet {}: {e}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Wallet::default()),
        Err(e) => Err(format!("cannot read wallet {}: {e}", path.display())),
    }
}

fn save_wallet(path: &Path, wallet: &Wallet) -> CliResult<()> {
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    }
    let json = serde_json::to_string_pretty(wallet).expect("serializable");
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    use std::io::Write;
    options
        .open(path)
        .and_then(|mut f| f.write_all(json.as_bytes()))
        .map_err(|e| format!("cannot write wallet {}: {e}", path.display()))
}

fn resolver_url(cli_resolver: &Option<String>, policy: &TrustPolicy) -> CliResult<String> {
    cli_resolver
        .clone()
        .or_else(|| policy.resolvers.first().cloned())
        .map(|u| u.trim_end_matches('/').to_owned())
        .ok_or_else(|| "no resolver configured: pass --resolver or add one to the trust policy".to_owned())
}

fn http() -> ureq::Agent {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(15)))
        .build()
        .into()
}

fn random_token(bytes: usize) -> String {
    let mut buf = vec![0u8; bytes];
    getrandom::fill(&mut buf).expect("system randomness");
    b64::encode(buf)
}

/// What a resolver answered for a marker.
struct Fetched {
    sealed: Option<Vec<u8>>,
    state: &'static str,
    receipt: Option<Receipt>,
    /// The day the proof is shown to have existed: from the receipt if the policy
    /// names receipt keys, otherwise from the resolver's plain answer.
    stored_on: Option<Date>,
}

/// Asks the resolver for a marker's sealed proof and its receipt.
fn fetch_sealed(agent: &ureq::Agent, resolver: &str, marker: &Marker, policy: &TrustPolicy) -> Fetched {
    let none = |state| Fetched {
        sealed: None,
        state,
        receipt: None,
        stored_on: None,
    };
    let lookup_id = seal::lookup_id(&marker.secret);
    let Ok(mut response) = agent.get(&format!("{resolver}/v1/proofs/{lookup_id}")).call() else {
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
            let stored_on = if policy.receipt_keys.is_empty() {
                plain_date
            } else {
                receipt.as_ref().and_then(|r| receipt_date(r, &lookup_id, &sealed, policy))
            };
            Fetched {
                sealed: Some(sealed),
                state: "found",
                receipt,
                stored_on,
            }
        }
        404 => none("not_found"),
        410 => none("withdrawn"),
        _ => none("unreachable"),
    }
}

/// Reads an issuer's answer to an issuance or renewal request.
fn read_issued(mut response: ureq::http::Response<ureq::Body>, what: &str) -> CliResult<Issued> {
    if response.status().as_u16() != 200 {
        let body: serde_json::Value = response.body_mut().read_json().unwrap_or_default();
        return Err(format!("the issuer refused {what}: {}", body["message"].as_str().unwrap_or("unknown reason")));
    }
    response.body_mut().read_json().map_err(|e| format!("issuer answered unexpectedly: {e}"))
}

/// Fetches the wallet's next monthly credential from its issuer.
fn renew(wallet: &mut Wallet, policy: &TrustPolicy) -> CliResult<Date> {
    let (Some(issuer), Some(token)) = (wallet.issuer.clone(), wallet.renewal_token.clone()) else {
        return Err("this wallet is not enrolled: run `civic-proof enroll` first".into());
    };
    let latest = wallet.latest().ok_or("this wallet holds no credential: run `civic-proof enroll` first")?;
    let agent = http();
    let unreachable = |e| format!("cannot reach issuer at {issuer}: {e}");

    let mut answer = agent
        .post(&format!("{issuer}/renewal/challenge"))
        .send_json(json!({ "token": token }))
        .map_err(unreachable)?;
    let body: serde_json::Value = answer.body_mut().read_json().unwrap_or_default();
    let challenge = body["challenge"]
        .as_str()
        .ok_or_else(|| format!("the issuer refused the renewal: {}", body["message"].as_str().unwrap_or("unknown reason")))?;

    let proof = create_renewal_proof(challenge, latest, policy).map_err(|e| e.to_string())?;
    let change = wallet.change_pseudonym;
    let (request, state) = if change { begin_issuance() } else { begin_renewal(latest) }.map_err(|e| e.to_string())?;
    let mut response = agent
        .post(&format!("{issuer}/renewal"))
        .send_json(json!({ "token": token, "challenge": challenge, "proof": proof, "request": request, "change_pseudonym": change }))
        .map_err(unreachable)?;
    if change && response.status().as_u16() == 429 {
        // No pseudonym left this year. Drop the request and carry on with the current one.
        let body: serde_json::Value = response.body_mut().read_json().unwrap_or_default();
        eprintln!(
            "note: no new pseudonym: {} The current one carries on.",
            body["message"].as_str().unwrap_or("the yearly limit is reached.")
        );
        wallet.change_pseudonym = false;
        return renew(wallet, policy);
    }
    let issued = read_issued(response, "the renewal")?;
    let credential = finish_issuance(&state, &issued.response, policy).map_err(|e| format!("the issuer's response was not accepted: {e}"))?;
    let starts = credential.valid_from;

    wallet.credentials.push(credential);
    // Old months are of no further use: a credential signs only inside its month.
    let keep_from = wallet.credentials.len().saturating_sub(3);
    wallet.credentials.drain(..keep_from);
    wallet.change_pseudonym = false;
    wallet.pseudonyms = Some((issued.pseudonyms_used, issued.pseudonyms_max));
    wallet.eligible_until = Some(issued.eligible_until);
    Ok(starts)
}

/// Makes sure the wallet holds a credential for `today`, renewing if it does not,
/// and fetches next month's ahead of time in the last week of a month.
fn keep_current(wallet: &mut Wallet, policy: &TrustPolicy, today: Date, wallet_path: &Path) -> CliResult<()> {
    if wallet.credentials.is_empty() {
        return Err("no credential in the wallet: run `civic-proof enroll` first".into());
    }
    if wallet.credential_for(today).is_none() {
        // Either a new month began, or a new pseudonym has not started yet.
        if wallet.latest().is_some_and(|c| c.valid_from > today) {
            return Err(format!(
                "this wallet's pseudonym starts on {}; until then it cannot sign",
                wallet.latest().map(|c| c.valid_from.to_string()).unwrap_or_default()
            ));
        }
        renew(wallet, policy)?;
        save_wallet(wallet_path, wallet)?;
    }
    let month_end = today.month_period().1;
    if month_end.day() - today.day() < 7 && wallet.credential_for(today.next_month()).is_none() && renew(wallet, policy).is_ok() {
        save_wallet(wallet_path, wallet)?;
    }
    Ok(())
}

fn describe(v: &Verification) -> String {
    let demo = if v.demo_issuer { " [DEMO issuer – not a real credential]" } else { "" };
    let label = v.claim_label.as_deref().unwrap_or("credential claim");
    match (v.status, v.reason) {
        (Status::Verified, Reason::OkHistorical) => format!(
            "VERIFIED: {label}{demo}; message integrity verified; the proof was recorded on {}, while its credential (valid until {}) was current",
            v.stored_on.map(|d| d.to_string()).unwrap_or_default(),
            v.valid_until.map(|d| d.to_string()).unwrap_or_default()
        ),
        (Status::Verified, _) => format!("VERIFIED: {label}{demo}; message integrity verified; legal identity not disclosed by this proof"),
        (Status::Invalid, Reason::ContentMismatch) => {
            "INVALID: the text does not match what was signed (it was altered, or the marker was copied onto other text)".into()
        }
        (Status::Invalid, Reason::ClaimNotAccredited) => "INVALID: the issuer is not accredited for the stated claim".into(),
        (Status::Invalid, Reason::ContextMismatch) => "INVALID: the proof was made for a different context".into(),
        (Status::Invalid, Reason::SignedOutsideValidity) => "INVALID: the stated signing date is outside the credential's validity".into(),
        (Status::Invalid, _) => "INVALID: the cryptographic proof does not verify".into(),
        (Status::Expired, _) => format!(
            "EXPIRED: message integrity verified, but the credential expired on {} and nothing trustworthy shows the proof existed before that",
            v.valid_until.map(|d| d.to_string()).unwrap_or_default()
        ),
        (Status::Revoked, _) => "REVOKED: the issuer key behind this proof has been revoked".into(),
        (Status::Unavailable, Reason::ProofNotFound) => "UNAVAILABLE: no proof is stored for this marker (this does not mean the message is fake)".into(),
        (Status::Unavailable, Reason::ProofWithdrawn) => "UNAVAILABLE: the signer withdrew this proof".into(),
        (Status::Unavailable, Reason::ResolverUnreachable) => "UNAVAILABLE: the resolver could not be reached".into(),
        (Status::Unavailable, Reason::UnknownIssuer) => "UNAVAILABLE: the proof's issuer is not in your trust policy".into(),
        (Status::Unavailable, Reason::Unsupported) => "UNAVAILABLE: the proof uses a version or claim this client does not support".into(),
        (Status::Unavailable, _) => "UNAVAILABLE: the stored proof could not be read".into(),
        (Status::Unverified, _) => "UNVERIFIED: no proof marker found".into(),
    }
}

fn exit_code(results: &[Verification]) -> ExitCode {
    if results.iter().any(|v| matches!(v.status, Status::Invalid | Status::Expired | Status::Revoked)) {
        ExitCode::from(1)
    } else if results.is_empty() || results.iter().any(|v| v.status != Status::Verified) {
        ExitCode::from(2)
    } else {
        ExitCode::SUCCESS
    }
}

fn print_results(results: &[(String, Verification)], as_json: bool) {
    if as_json {
        let items: Vec<_> = results.iter().map(|(marker, v)| json!({ "marker": marker, "result": v })).collect();
        println!("{}", serde_json::to_string_pretty(&items).expect("serializable"));
        return;
    }
    if results.is_empty() {
        println!("{}", describe(&Verification::unverified()));
    }
    for (marker, v) in results {
        println!("{marker}\n  {}", describe(v));
        if let (Some(signed_on), Some(issuer)) = (v.signed_on, v.issuer_name.as_deref()) {
            println!("  issuer: {issuer}; signing date stated by signer: {signed_on}");
            if let Some(tag) = &v.pseudonym {
                // Enough of the tag to compare by eye; platforms compare the whole value.
                let short = &tag[..tag.len().min(12)];
                if v.pseudonym_scope == Some(Scope::Context) {
                    println!("  lasting pseudonym tag in this context: {short} (the same for as long as this pseudonym is kept)");
                } else {
                    println!("  pseudonym tag for {signed_on}: {short} (shared by every message this pseudonym signs that day)");
                }
            }
        }
        for warning in &v.warnings {
            println!("  note: {warning}");
        }
    }
}

fn run(cli: Cli) -> CliResult<ExitCode> {
    match &cli.command {
        Command::Canon { digest, file } => {
            let text = read_input(file)?;
            if *digest {
                println!("{}", b64::encode(canon::digest(&text)));
            } else {
                println!("{}", canon::canonicalize(&text));
            }
            Ok(ExitCode::SUCCESS)
        }

        Command::Enroll { issuer, identity } => {
            let policy = load_policy(&cli.policy)?;
            let issuer = issuer.trim_end_matches('/');
            let agent = http();
            let verifier = random_token(32);
            let challenge = b64::encode(Sha256::digest(verifier.as_bytes()));

            let mut login = agent
                .post(&format!("{issuer}/mock-broker/login"))
                .send_json(json!({ "identity": identity, "code_challenge": challenge }))
                .map_err(|e| format!("cannot reach issuer at {issuer}: {e}"))?;
            let login_body: serde_json::Value = login.body_mut().read_json().map_err(|e| format!("issuer answered unexpectedly: {e}"))?;
            let code = login_body["code"]
                .as_str()
                .ok_or_else(|| format!("mock sign-in refused: {}", login_body["message"].as_str().unwrap_or("unknown error")))?;

            let (request, state) = begin_issuance().map_err(|e| e.to_string())?;
            let mut wallet = load_wallet(&cli.wallet)?;
            // A wallet that already holds a pseudonym from this issuer shows its token,
            // so that the sign-in extends the enrollment and the pseudonym carries on.
            let token = wallet
                .renewal_token
                .clone()
                .filter(|_| wallet.issuer.as_deref() == Some(issuer) && !wallet.credentials.is_empty());
            let mut body = json!({ "code": code, "code_verifier": verifier, "request": request });
            if let Some(token) = token {
                body["renewal_token"] = token.into();
            }
            let mut response = agent
                .post(&format!("{issuer}/credential"))
                .send_json(body)
                .map_err(|e| format!("cannot reach issuer at {issuer}: {e}"))?;
            if response.status().as_u16() != 200 {
                let body: serde_json::Value = response.body_mut().read_json().unwrap_or_default();
                return Err(format!(
                    "the issuer refused to issue a credential: {}",
                    body["message"].as_str().unwrap_or("unknown reason")
                ));
            }
            let answer: serde_json::Value = response.body_mut().read_json().map_err(|e| format!("issuer answered unexpectedly: {e}"))?;
            if answer["extended"] == true {
                let standing: Standing = serde_json::from_value(answer).map_err(|e| format!("issuer answered unexpectedly: {e}"))?;
                wallet.pseudonyms = Some((standing.pseudonyms_used, standing.pseudonyms_max));
                wallet.eligible_until = Some(standing.eligible_until);
                save_wallet(&cli.wallet, &wallet)?;
                println!(
                    "Signed in. Your pseudonym carries on and renews by itself each month until {}.",
                    standing.eligible_until
                );
                println!(
                    "  pseudonym {} of the {} allowed per calendar year",
                    standing.pseudonyms_used, standing.pseudonyms_max
                );
                // Fetch this month's credential now if the old enrollment had run out.
                keep_current(&mut wallet, &policy, Date::today_utc(), &cli.wallet)?;
                return Ok(ExitCode::SUCCESS);
            }
            let issued: Issued = serde_json::from_value(answer).map_err(|e| format!("issuer answered unexpectedly: {e}"))?;
            let credential = finish_issuance(&state, &issued.response, &policy).map_err(|e| format!("the issuer's response was not accepted: {e}"))?;

            println!("Credential stored in {}", cli.wallet.display());
            println!(
                "  claim: {}  issuer: {}  valid: {} to {}",
                credential.claim, credential.issuer, credential.valid_from, credential.valid_until
            );
            println!(
                "  pseudonym {} of the {} allowed per calendar year; it renews by itself each month until {}",
                issued.pseudonyms_used, issued.pseudonyms_max, issued.eligible_until
            );
            if credential.valid_from > Date::today_utc() {
                println!("  You already had a pseudonym this month, so the new one starts on {}.", credential.valid_from);
            }
            if policy.issuer(&credential.issuer).is_some_and(|i| i.demo) {
                println!("  DEMO credential from a mock identity broker: it proves nothing about a real person.");
            }
            // This sign-in started a new pseudonym. Earlier credentials belong to the old one.
            wallet.credentials = vec![credential];
            wallet.issuer = Some(issuer.to_owned());
            wallet.renewal_token = issued.renewal_token;
            wallet.change_pseudonym = false;
            wallet.pseudonyms = Some((issued.pseudonyms_used, issued.pseudonyms_max));
            wallet.eligible_until = Some(issued.eligible_until);
            save_wallet(&cli.wallet, &wallet)?;
            Ok(ExitCode::SUCCESS)
        }

        Command::Status => {
            let wallet = load_wallet(&cli.wallet)?;
            let Some(latest) = wallet.latest() else {
                println!("No credential. Run `civic-proof enroll`.");
                return Ok(ExitCode::from(2));
            };
            println!("claim: {}\nissuer: {} (key {})", latest.claim, latest.issuer, latest.kid);
            for credential in &wallet.credentials {
                println!("credential: {} to {}", credential.valid_from, credential.valid_until);
            }
            if let Some((used, max)) = wallet.pseudonyms {
                println!("pseudonym: {used} of the {max} allowed per calendar year");
            }
            if wallet.change_pseudonym {
                println!("a new pseudonym is requested and starts with the next credential");
            }
            if let Some(day) = wallet.eligible_until {
                println!("renews by itself each month until {day}; after that, sign in again");
            }
            println!("published proofs you can withdraw: {}", wallet.published.len());
            Ok(ExitCode::SUCCESS)
        }

        Command::Renew { change_pseudonym } => {
            let policy = load_policy(&cli.policy)?;
            let mut wallet = load_wallet(&cli.wallet)?;
            wallet.change_pseudonym |= *change_pseudonym;
            let changing = wallet.change_pseudonym;
            // Remember the request even if nothing can be fetched right now.
            save_wallet(&cli.wallet, &wallet)?;
            let starts = renew(&mut wallet, &policy).map_err(|e| {
                if changing {
                    format!("{e}\nThe request for a new pseudonym is noted and applies at the next renewal.")
                } else {
                    e
                }
            })?;
            save_wallet(&cli.wallet, &wallet)?;
            let (_, until) = starts.month_period();
            println!("Credential for {starts} to {until} stored.");
            if changing {
                println!("It starts a new pseudonym. Until {starts} the current one stays in use.");
            }
            if let Some((used, max)) = wallet.pseudonyms {
                println!("pseudonym {used} of the {max} allowed per calendar year");
            }
            Ok(ExitCode::SUCCESS)
        }

        Command::Sign { context, lasting, file } => {
            let policy = load_policy(&cli.policy)?;
            let resolver = resolver_url(&cli.resolver, &policy)?;
            let mut wallet = load_wallet(&cli.wallet)?;
            let today = Date::today_utc();
            keep_current(&mut wallet, &policy, today, &cli.wallet)?;
            let credential = wallet.credential_for(today).ok_or("the wallet holds no credential for today")?;
            let text = read_input(file)?;
            let to_sign = unsigned_tail(&text);
            for warning in lint::lint_text(to_sign) {
                eprintln!("warning: {} ({} found)", warning.message, warning.count);
            }
            let auth = match (lasting, context) {
                (true, Some(context)) => authorize_lasting(to_sign, credential, &policy, today, context),
                _ => authorize_text(to_sign, credential, &policy, today, context.as_deref()),
            }
            .map_err(|e| e.to_string())?;

            let delete_token = random_token(24);
            let response = http()
                .put(&format!("{resolver}/v1/proofs/{}", auth.lookup_id))
                .header("content-type", "application/octet-stream")
                .header("x-delete-token-hash", &b64::encode(Sha256::digest(delete_token.as_bytes())))
                .send(&auth.sealed[..])
                .map_err(|e| format!("cannot reach resolver at {resolver}: {e}"))?;
            if response.status().as_u16() != 201 {
                return Err(format!("the resolver did not accept the proof (HTTP {})", response.status().as_u16()));
            }
            wallet.published.push(Published {
                marker: auth.marker.to_string(),
                delete_token,
                signed_on: today,
            });
            save_wallet(&cli.wallet, &wallet)?;

            eprintln!("Signed exactly this content:\n---\n{}\n---", auth.canonical_text);
            println!("{}\n\n{}", text.trim_end(), auth.marker);
            Ok(ExitCode::SUCCESS)
        }

        Command::Verify { today, context, json, file } => {
            let policy = load_policy(&cli.policy)?;
            let resolver = resolver_url(&cli.resolver, &policy)?;
            let text = read_input(file)?;
            let agent = http();
            let today = today.unwrap_or_else(Date::today_utc);
            let mut results = Vec::new();
            for segment in signed_segments(&text) {
                let fetched = fetch_sealed(&agent, &resolver, &segment.marker, &policy);
                let source = match (fetched.state, &fetched.sealed) {
                    ("found", Some(bytes)) => ProofSource::Sealed(bytes),
                    ("not_found", _) => ProofSource::NotFound,
                    ("withdrawn", _) => ProofSource::Withdrawn,
                    _ => ProofSource::Unreachable,
                };
                let ctx = VerifyContext {
                    today,
                    stored_on: fetched.stored_on,
                    expected_context: context.clone(),
                };
                results.push((
                    segment.marker.to_string(),
                    verify_marked(segment.content, &segment.marker, source, &policy, &ctx),
                ));
            }
            print_results(&results, *json);
            let verdicts: Vec<_> = results.into_iter().map(|(_, v)| v).collect();
            Ok(exit_code(&verdicts))
        }

        Command::Export { marker } => {
            let policy = load_policy(&cli.policy)?;
            let resolver = resolver_url(&cli.resolver, &policy)?;
            let marker = Marker::parse(marker.trim()).map_err(|e| e.to_string())?;
            let fetched = fetch_sealed(&http(), &resolver, &marker, &policy);
            let sealed = fetched
                .sealed
                .ok_or_else(|| format!("no proof available for this marker ({})", fetched.state))?;
            let plain = seal::open(&marker.secret, &sealed).map_err(|_| "the stored data could not be opened with this marker".to_owned())?;
            let proof = ProofObject::from_json(&plain).map_err(|e| format!("the stored proof is malformed: {e}"))?;
            match fetched.stored_on {
                Some(day) => eprintln!("The resolver's receipt shows this proof was stored on {day}. Keep this bundle with the message."),
                None => {
                    eprintln!("warning: no receipt this trust policy accepts came with the proof; once its credential expires the bundle alone will not verify")
                }
            }
            let bundle = Bundle {
                marker: marker.to_string(),
                sealed: b64::encode(&sealed),
                receipt: fetched.receipt,
                proof,
            };
            println!("{}", serde_json::to_string_pretty(&bundle).expect("serializable"));
            Ok(ExitCode::SUCCESS)
        }

        Command::VerifyExported {
            proof,
            today,
            stored_on,
            context,
            json,
            file,
        } => {
            let policy = load_policy(&cli.policy)?;
            let file_json = std::fs::read(proof).map_err(|e| format!("cannot read {}: {e}", proof.display()))?;
            let content = read_input(file)?;
            let today = today.unwrap_or_else(Date::today_utc);
            let v = match serde_json::from_slice::<Bundle>(&file_json) {
                // A bundle carries its own evidence: the sealed proof and the receipt for it.
                Ok(bundle) => {
                    let marker = Marker::parse(&bundle.marker).map_err(|e| format!("the bundle's marker: {e}"))?;
                    let sealed = b64::decode(&bundle.sealed).map_err(|e| format!("the bundle's sealed proof: {e}"))?;
                    let receipted = bundle
                        .receipt
                        .as_ref()
                        .and_then(|r| receipt_date(r, &seal::lookup_id(&marker.secret), &sealed, &policy));
                    let ctx = VerifyContext {
                        today,
                        stored_on: receipted,
                        expected_context: context.clone(),
                    };
                    // The message as it was posted, marker included, or just the text it covers.
                    let segments = signed_segments(&content);
                    let covered = match segments.iter().find(|segment| segment.marker == marker) {
                        Some(segment) => segment.content,
                        None if segments.is_empty() => content.as_str(),
                        None => return Err("the text carries other markers, but not the one this bundle is for".into()),
                    };
                    verify_marked(covered, &marker, ProofSource::Sealed(&sealed), &policy, &ctx)
                }
                Err(_) => {
                    let proof = ProofObject::from_json(&file_json).map_err(|e| format!("neither an archive bundle nor a proof object: {e}"))?;
                    let ctx = VerifyContext {
                        today,
                        stored_on: *stored_on,
                        expected_context: context.clone(),
                    };
                    verify_proof(&content, &proof, &policy, &ctx)
                }
            };
            if *json {
                println!("{}", serde_json::to_string_pretty(&v).expect("serializable"));
            } else {
                println!("{}", describe(&v));
            }
            Ok(exit_code(&[v]))
        }

        Command::Withdraw { marker } => {
            let policy = load_policy(&cli.policy)?;
            let resolver = resolver_url(&cli.resolver, &policy)?;
            let parsed = Marker::parse(marker.trim()).map_err(|e| e.to_string())?;
            let mut wallet = load_wallet(&cli.wallet)?;
            let index = wallet
                .published
                .iter()
                .position(|p| p.marker == parsed.to_string())
                .ok_or("this wallet did not publish that marker, so it holds no delete token for it")?;
            let response = http()
                .delete(&format!("{resolver}/v1/proofs/{}", seal::lookup_id(&parsed.secret)))
                .header("x-delete-token", &wallet.published[index].delete_token)
                .call()
                .map_err(|e| format!("cannot reach resolver at {resolver}: {e}"))?;
            match response.status().as_u16() {
                204 | 404 => {
                    wallet.published.remove(index);
                    save_wallet(&cli.wallet, &wallet)?;
                    println!("Proof withdrawn. Copies of the message stay where they are, but the marker no longer verifies.");
                    Ok(ExitCode::SUCCESS)
                }
                code => Err(format!("the resolver refused to delete the proof (HTTP {code})")),
            }
        }
    }
}
