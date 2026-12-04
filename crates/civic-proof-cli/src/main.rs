//! `civic-proof` – command-line wallet and verifier.
//!
//! An independent client of the protocol next to the browser extension: it enrolls,
//! signs, publishes, verifies, exports and withdraws proofs using the same core
//! library, and is handy for scripting and for checking what the extension produced.

use civic_proof_core::credential::{begin_issuance, finish_issuance};
use civic_proof_core::marker::{signed_segments, unsigned_tail, Marker};
use civic_proof_core::verify::{Reason, Status, Verification};
use civic_proof_core::{
    authorize_text, b64, canon, lint, seal, verify_marked, verify_proof, Credential, Date, IssuanceResponse, ProofObject, ProofSource, TrustPolicy,
    VerifyContext,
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
    /// Show the wallet's credential.
    Status,
    /// Authorize a text: publish its sealed proof and print the text with its marker.
    Sign {
        /// Application context to bind the proof to (omit for public messages).
        #[arg(long)]
        context: Option<String>,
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
    /// Fetch and open the proof of a marker, printing the full proof object for
    /// archival or offline verification.
    Export {
        /// The marker, e.g. "[cp1:DK:…]".
        marker: String,
    },
    /// Verify content against an exported proof object, without any network access.
    VerifyExported {
        /// File containing the exported proof object.
        #[arg(long)]
        proof: PathBuf,
        /// Verify as of this UTC date instead of today.
        #[arg(long)]
        today: Option<Date>,
        /// The UTC date on which the proof is known to have existed, if any.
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
    credential: Option<Credential>,
    #[serde(default)]
    published: Vec<Published>,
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

/// Asks the resolver for a marker's sealed proof.
fn fetch_sealed(agent: &ureq::Agent, resolver: &str, marker: &Marker) -> (Option<Vec<u8>>, &'static str, Option<Date>) {
    let url = format!("{resolver}/v1/proofs/{}", seal::lookup_id(&marker.secret));
    let Ok(mut response) = agent.get(&url).call() else {
        return (None, "unreachable", None);
    };
    match response.status().as_u16() {
        200 => {
            let stored_on = response
                .headers()
                .get("x-stored-on")
                .and_then(|v| v.to_str().ok())
                .and_then(|v| Date::parse(v).ok());
            match response.body_mut().with_config().limit(seal::MAX_SEALED_BYTES as u64).read_to_vec() {
                Ok(bytes) => (Some(bytes), "found", stored_on),
                Err(_) => (None, "unreachable", None),
            }
        }
        404 => (None, "not_found", None),
        410 => (None, "withdrawn", None),
        _ => (None, "unreachable", None),
    }
}

fn describe(v: &Verification) -> String {
    let demo = if v.demo_issuer { " [DEMO issuer – not a real credential]" } else { "" };
    let label = v.claim_label.as_deref().unwrap_or("credential claim");
    match (v.status, v.reason) {
        (Status::Verified, Reason::OkHistorical) => format!(
            "VERIFIED (historical): {label}{demo}; message integrity verified; the credential expired on {} but the proof was recorded while it was valid",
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
            "EXPIRED: message integrity verified, but the credential expired on {} and nothing shows the proof existed before that",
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
                println!(
                    "  pseudonym tag for {signed_on}: {} (shared by every message this pseudonym signs that day)",
                    &tag[..tag.len().min(12)]
                );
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
            let mut response = agent
                .post(&format!("{issuer}/credential"))
                .send_json(json!({ "code": code, "code_verifier": verifier, "request": request }))
                .map_err(|e| format!("cannot reach issuer at {issuer}: {e}"))?;
            if response.status().as_u16() != 200 {
                let body: serde_json::Value = response.body_mut().read_json().unwrap_or_default();
                return Err(format!(
                    "the issuer refused to issue a credential: {}",
                    body["message"].as_str().unwrap_or("unknown reason")
                ));
            }
            let issued: IssuanceResponse = response.body_mut().read_json().map_err(|e| format!("issuer answered unexpectedly: {e}"))?;
            let credential = finish_issuance(&state, &issued, &policy).map_err(|e| format!("the issuer's response was not accepted: {e}"))?;

            let mut wallet = load_wallet(&cli.wallet)?;
            println!("Credential stored in {}", cli.wallet.display());
            println!(
                "  claim: {}  issuer: {}  valid: {} to {}",
                credential.claim, credential.issuer, credential.valid_from, credential.valid_until
            );
            if policy.issuer(&credential.issuer).is_some_and(|i| i.demo) {
                println!("  DEMO credential from a mock identity broker: it proves nothing about a real person.");
            }
            wallet.credential = Some(credential);
            save_wallet(&cli.wallet, &wallet)?;
            Ok(ExitCode::SUCCESS)
        }

        Command::Status => {
            let wallet = load_wallet(&cli.wallet)?;
            match &wallet.credential {
                Some(c) => {
                    println!(
                        "claim: {}\nissuer: {} (key {})\nvalid: {} to {}",
                        c.claim, c.issuer, c.kid, c.valid_from, c.valid_until
                    );
                    println!("published proofs you can withdraw: {}", wallet.published.len());
                    Ok(ExitCode::SUCCESS)
                }
                None => {
                    println!("No credential. Run `civic-proof enroll`.");
                    Ok(ExitCode::from(2))
                }
            }
        }

        Command::Sign { context, file } => {
            let policy = load_policy(&cli.policy)?;
            let resolver = resolver_url(&cli.resolver, &policy)?;
            let mut wallet = load_wallet(&cli.wallet)?;
            let credential = wallet
                .credential
                .as_ref()
                .ok_or("no credential in the wallet: run `civic-proof enroll` first")?;
            let text = read_input(file)?;
            let to_sign = unsigned_tail(&text);
            for warning in lint::lint_text(to_sign) {
                eprintln!("warning: {} ({} found)", warning.message, warning.count);
            }
            let today = Date::today_utc();
            let auth = authorize_text(to_sign, credential, &policy, today, context.as_deref()).map_err(|e| e.to_string())?;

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
                let (sealed, state, stored_on) = fetch_sealed(&agent, &resolver, &segment.marker);
                let source = match (state, &sealed) {
                    ("found", Some(bytes)) => ProofSource::Sealed(bytes),
                    ("not_found", _) => ProofSource::NotFound,
                    ("withdrawn", _) => ProofSource::Withdrawn,
                    _ => ProofSource::Unreachable,
                };
                let ctx = VerifyContext {
                    today,
                    stored_on,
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
            let (sealed, state, stored_on) = fetch_sealed(&http(), &resolver, &marker);
            let sealed = sealed.ok_or_else(|| format!("no proof available for this marker ({state})"))?;
            let plain = seal::open(&marker.secret, &sealed).map_err(|_| "the stored data could not be opened with this marker".to_owned())?;
            let proof = ProofObject::from_json(&plain).map_err(|e| format!("the stored proof is malformed: {e}"))?;
            println!("{}", serde_json::to_string_pretty(&proof).expect("serializable"));
            if let Some(day) = stored_on {
                eprintln!("resolver first stored this proof on {day}");
            }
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
            let proof_json = std::fs::read(proof).map_err(|e| format!("cannot read {}: {e}", proof.display()))?;
            let proof = ProofObject::from_json(&proof_json).map_err(|e| format!("malformed proof object: {e}"))?;
            let content = read_input(file)?;
            let ctx = VerifyContext {
                today: today.unwrap_or_else(Date::today_utc),
                stored_on: *stored_on,
                expected_context: context.clone(),
            };
            let v = verify_proof(&content, &proof, &policy, &ctx);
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
