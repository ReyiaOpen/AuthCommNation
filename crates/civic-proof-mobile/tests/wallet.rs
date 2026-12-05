//! The wallet a phone app drives, tested the way an app uses it: through its public
//! interface, with the app's secure storage replaced by memory.

use std::io::Write;
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use civic_proof_mobile::wallet::{today_utc, SecretStore, Wallet};
use civic_proof_mobile::CivicProofError;

const TEXT: &str = "I think Denmark needs a broader discussion about digital sovereignty.";
const DAY: &str = "2026-12-05";

/// Stands in for the Keychain or the Keystore.
#[derive(Default)]
struct Memory(Mutex<Option<String>>);

impl SecretStore for Memory {
    fn load(&self) -> Option<String> {
        self.0.lock().unwrap().clone()
    }

    fn save(&self, wallet: String) {
        *self.0.lock().unwrap() = Some(wallet);
    }
}

fn new_wallet() -> (Arc<Memory>, Arc<Wallet>) {
    let store = Arc::new(Memory::default());
    let wallet = Wallet::open(store.clone()).unwrap();
    (store, wallet)
}

fn day() -> String {
    DAY.to_owned()
}

#[test]
fn the_built_in_demo_signs_and_checks_with_nothing_but_the_phone() {
    let (store, wallet) = new_wallet();
    let before = wallet.status(day()).unwrap();
    assert!(before.demo && !before.enrolled && !before.can_sign);
    assert!(wallet.sign(TEXT.into(), day(), None, false).is_err(), "nothing signs without a credential");
    assert!(store.load().is_none(), "a failed call saves nothing");

    let status = wallet.enroll_demo(day()).unwrap();
    assert!(status.enrolled && status.can_sign && !status.needs_sign_in);
    assert_eq!(status.valid_from.as_deref(), Some("2026-12-01"));
    assert_eq!(status.valid_until.as_deref(), Some("2026-12-31"));
    assert!(status.issuer_name.unwrap().contains("Demo"));
    assert!(status.claim_label.is_some());

    let preview = wallet.preview(format!("  {TEXT}  "));
    assert_eq!(preview.canonical_text, TEXT);
    assert!(preview.warnings.is_empty());
    assert!(
        !wallet.preview("pay\u{202E}me".into()).warnings.is_empty(),
        "misleading characters are pointed out"
    );

    let signed = wallet.sign(TEXT.into(), day(), None, false).unwrap();
    assert_eq!(signed.text, format!("{TEXT} {}", signed.marker));
    assert_eq!(signed.canonical_text, TEXT);
    assert!(!signed.checkable_by_others, "the demo keeps its proofs on the phone");

    let checked = wallet.check(signed.text.clone(), day(), None).unwrap();
    assert_eq!(checked.len(), 1);
    assert_eq!((checked[0].status.as_str(), checked[0].reason.as_str()), ("verified", "ok"));
    assert!(checked[0].demo, "a demo result says that it is one");
    assert_eq!(checked[0].content, TEXT);
    assert_eq!(checked[0].headline, "Verified");
    assert!(checked[0].tag.is_some() && !checked[0].lasting_tag);

    let altered = wallet.check(signed.text.replace("broader", "narrower"), day(), None).unwrap();
    assert_eq!((altered[0].status.as_str(), altered[0].reason.as_str()), ("invalid", "content_mismatch"));
    assert!(
        altered[0].tag.is_none() && altered[0].claim_label.is_none(),
        "an altered text shows nothing from the proof"
    );
    assert!(
        wallet.check(TEXT.into(), day(), None).unwrap().is_empty(),
        "a text without a code has nothing to check"
    );

    // From the code alone, another phone cannot check a demo message, and says so without calling it fake.
    let (_, other) = new_wallet();
    let elsewhere = other.check(signed.text, day(), None).unwrap();
    assert_eq!((elsewhere[0].status.as_str(), elsewhere[0].reason.as_str()), ("unavailable", "proof_not_found"));

    let history = wallet.history();
    assert_eq!(history.len(), 1);
    assert_eq!(
        (history[0].marker.as_str(), history[0].signed_on.as_str(), history[0].preview.as_str()),
        (signed.marker.as_str(), DAY, TEXT)
    );
    assert_eq!(wallet.status(day()).unwrap().messages_signed, 1);
    assert!(wallet.sign("   ".into(), day(), None, false).is_err(), "there has to be text");
    assert!(
        wallet.begin_sign_in().is_err() && wallet.request_new_pseudonym(day()).is_err(),
        "the demo has no issuer to ask"
    );
}

#[test]
fn a_demo_wallet_survives_a_restart_and_renews_by_itself() {
    let (store, wallet) = new_wallet();
    wallet.enroll_demo(day()).unwrap();
    let tag = |wallet: &Wallet, on: &str, context: Option<&str>| {
        let signed = wallet.sign(TEXT.into(), on.into(), context.map(str::to_owned), context.is_some()).unwrap();
        (
            signed.clone(),
            wallet.check(signed.text, on.into(), context.map(str::to_owned)).unwrap()[0].clone(),
        )
    };
    let (december, december_check) = tag(&wallet, DAY, None);
    let (_, lasting_december) = tag(&wallet, DAY, Some("meet.example"));
    assert!(lasting_december.lasting_tag);
    let (bound, _) = tag(&wallet, DAY, Some("meet.example"));
    assert_eq!(
        wallet.check(bound.text, day(), None).unwrap()[0].reason,
        "context_mismatch",
        "a message bound to one platform does not verify as a public post"
    );
    assert_eq!(tag(&wallet, DAY, None).1.tag, december_check.tag, "one tag for everything signed on one day");
    drop(wallet);

    // The app is closed and opened again, in January.
    let wallet = Wallet::open(store.clone()).unwrap();
    let status = wallet.status("2027-01-10".into()).unwrap();
    assert!(status.can_sign, "a new month needs no new sign-in");
    assert_eq!(status.valid_until.as_deref(), Some("2026-12-31"), "reading the status fetches nothing");
    let (_, january_check) = tag(&wallet, "2027-01-10", None);
    assert_eq!(january_check.status, "verified");
    assert_ne!(january_check.tag, december_check.tag, "the tag changes from day to day");
    assert_eq!(
        tag(&wallet, "2027-01-10", Some("meet.example")).1.tag,
        lasting_december.tag,
        "a lasting tag stays, month after month"
    );
    assert_eq!(wallet.status("2027-01-10".into()).unwrap().valid_until.as_deref(), Some("2027-01-31"));

    // What was signed in December still checks in January, on the strength of the day it was stored.
    let old = wallet.check(december.text, "2027-01-10".into(), None).unwrap();
    assert_eq!((old[0].status.as_str(), old[0].reason.as_str()), ("verified", "ok_historical"));

    // Renewing when nothing is due changes nothing, and a wallet left unused picks up in the current month.
    assert_eq!(wallet.renew_if_due("2027-01-11".into()).unwrap().valid_until.as_deref(), Some("2027-01-31"));
    assert_eq!(wallet.renew_if_due("2027-06-02".into()).unwrap().valid_until.as_deref(), Some("2027-06-30"));
}

#[test]
fn a_demo_message_sent_with_its_proof_is_checked_on_another_phone() {
    let (_, signer) = new_wallet();
    signer.enroll_demo(day()).unwrap();
    let signed = signer.sign(TEXT.into(), day(), None, false).unwrap();
    let with_proof = signed.text_with_proof.clone().expect("the demo hands the proof over as text");
    let proof = with_proof.rsplit('\n').next().unwrap().to_owned();
    assert_eq!(with_proof, format!("{}\n{proof}", signed.text));
    assert!(proof.starts_with("[cp1-proof:") && proof.ends_with(']'));
    let outcome = |wallet: &Wallet, text: &str, on: &str| {
        let checked = wallet.check(text.to_owned(), on.to_owned(), None).unwrap();
        (checked[0].status.clone(), checked[0].reason.clone())
    };

    // Another phone. The app was just installed there and holds no credential of its own.
    let (_, reader) = new_wallet();
    let seen = reader.check(with_proof.clone(), day(), None).unwrap();
    assert_eq!(seen.len(), 1);
    assert_eq!((seen[0].status.as_str(), seen[0].reason.as_str()), ("verified", "ok"));
    assert!(seen[0].demo, "it is still a demo result, and says so");
    assert!(seen[0].proof_came_with_message && seen[0].detail.ends_with("The proof came with the message."));
    assert_eq!(seen[0].content, TEXT, "the proof is no part of the message");
    let own = signer.check(with_proof.clone(), day(), None).unwrap();
    assert_eq!(own[0].tag, seen[0].tag, "both phones see the same signer");
    assert!(!own[0].proof_came_with_message, "the signer's phone uses the proof it kept");

    // Without the proof the code alone is not enough, which is not the same as fake.
    assert_eq!(outcome(&reader, &signed.text, DAY), ("unavailable".into(), "proof_not_found".into()));
    // The proof does not make an altered text pass.
    let altered = reader.check(with_proof.replace("broader", "narrower"), day(), None).unwrap();
    assert_eq!((altered[0].status.as_str(), altered[0].reason.as_str()), ("invalid", "content_mismatch"));
    assert!(altered[0].tag.is_none());

    // A proof belongs to one message. Beside another code it is of no use.
    let other = signer.sign("Another message.".into(), day(), None, false).unwrap();
    assert_eq!(
        outcome(&reader, &format!("{}\n{proof}", other.text), DAY),
        ("unavailable".into(), "proof_not_found".into())
    );
    // Nor is a damaged one, or something that only looks like one.
    for broken in [
        proof.replace("[cp1-proof:", "[cp1-proof:AAAA"),
        "[cp1-proof:not a proof]".to_owned(),
        "[cp1-proof:".to_owned(),
        proof[..proof.len() - 9].to_owned(),
    ] {
        assert_eq!(outcome(&reader, &format!("{}\n{broken}", signed.text), DAY).0, "unavailable", "{broken}");
    }

    // A mail program that breaks the long line does no harm.
    let broken_into_lines: String = proof
        .chars()
        .enumerate()
        .flat_map(|(i, c)| if i > 0 && i % 60 == 0 { vec!['\n', c] } else { vec![c] })
        .collect();
    assert_eq!(outcome(&reader, &format!("{}\n{broken_into_lines}", signed.text), DAY).0, "verified");

    // Two messages in one text, each with its proof.
    let both = reader
        .check(format!("{with_proof}\n\n{}", other.text_with_proof.clone().unwrap()), day(), None)
        .unwrap();
    assert_eq!(
        both.iter().map(|c| (c.status.as_str(), c.content.as_str())).collect::<Vec<_>>(),
        [("verified", TEXT), ("verified", "Another message.")]
    );

    // Next month it still verifies, on the strength of the day in the receipt that came with it.
    assert_eq!(outcome(&reader, &with_proof, "2027-01-10"), ("verified".into(), "ok_historical".into()));

    // The proof of an earlier message can be fetched again. Once sent, it cannot be taken back.
    assert_eq!(signer.proof_to_send(signed.marker.clone()), Some(proof));
    signer.withdraw(signed.marker.clone()).unwrap();
    assert_eq!(signer.proof_to_send(signed.marker.clone()), None);
    assert_eq!(outcome(&reader, &with_proof, DAY).0, "verified");
}

#[test]
fn withdrawing_starting_over_and_a_damaged_wallet() {
    let (store, wallet) = new_wallet();
    wallet.enroll_demo(day()).unwrap();
    let signed = wallet.sign(TEXT.into(), day(), None, false).unwrap();
    assert!(wallet.withdraw("[cp1:DK:7kF9mX2pQ8vL4sT6zR2AQA]".into()).is_err(), "only its own messages");
    wallet.withdraw(signed.marker.clone()).unwrap();
    assert!(wallet.history().is_empty());
    assert_eq!(wallet.check(signed.text, day(), None).unwrap()[0].status, "unavailable");

    wallet.use_demo().unwrap();
    assert!(!wallet.status(day()).unwrap().enrolled);

    store.save("not a wallet".into());
    let Err(error) = Wallet::open(store.clone()) else {
        panic!("a damaged wallet must not open as an empty one")
    };
    assert!(matches!(error, CivicProofError::Invalid(_)));
    store.save(String::new());
    assert!(Wallet::open(store).is_ok());
}

// ------------------------------------------------- against a real issuer and proof store

fn target_dir() -> PathBuf {
    // target/debug/deps/wallet-…  ->  target/debug
    std::env::current_exe().unwrap().parent().unwrap().parent().unwrap().to_owned()
}

fn repository() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}

/// The issuer, the proof store and the command-line client. They are built first, so
/// that this test never runs against programs older than the source.
fn binary(name: &str) -> PathBuf {
    static BUILT: std::sync::Once = std::sync::Once::new();
    BUILT.call_once(|| {
        let built = Command::new(env!("CARGO"))
            .args(["build", "-q", "-p", "civic-proof-issuer", "-p", "civic-proof-resolver", "-p", "civic-proof-cli"])
            .current_dir(repository())
            .status()
            .unwrap();
        assert!(built.success(), "could not build the issuer, the proof store and the command-line client");
    });
    target_dir().join(name)
}

struct Server(Child);

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(10)))
        .build()
        .into()
}

/// Starts `name` on a free port and waits until it answers.
fn start(name: &str) -> (Server, String) {
    let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    // Held as a `Server` from the start, so that it is stopped on every way out of here.
    let server = Server(
        Command::new(binary(name))
            .args(["--listen", &format!("127.0.0.1:{port}")])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let url = format!("http://127.0.0.1:{port}");
    for _ in 0..200 {
        if agent().get(&url).call().is_ok() {
            return (server, url);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!("{name} did not start");
}

/// Runs the command-line client with `input` on standard input and returns what it printed.
fn cli(args: &[&str], input: &str) -> String {
    let mut child = Command::new(binary("civic-proof"))
        .args(args)
        .current_dir(repository())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
    String::from_utf8(child.wait_with_output().unwrap().stdout).unwrap()
}

#[test]
fn a_connected_wallet_works_with_the_real_issuer_proof_store_and_other_clients() {
    let (_issuer, issuer) = start("civic-proof-issuer");
    let (_store, proof_store) = start("civic-proof-resolver");
    let policy = std::fs::read_to_string(repository().join("config/demo-trust-policy.json")).unwrap();
    let today = today_utc();

    // Sign-in the way a phone does it: the issuer's page in the sign-in sheet, and back to the app's own address.
    let (_, wallet) = new_wallet();
    assert!(
        wallet.connect("issuer.example".into(), proof_store.clone(), policy.clone()).is_err(),
        "an address has to be one"
    );
    assert!(
        wallet.connect(issuer.clone(), proof_store.clone(), "{}".into()).is_err(),
        "a policy has to be one"
    );
    wallet.connect(format!("{issuer}/"), proof_store.clone(), policy.clone()).unwrap();
    let status = wallet.status(today.clone()).unwrap();
    assert!(!status.demo && !status.enrolled);
    assert_eq!(status.issuer_url.as_deref(), Some(issuer.as_str()));

    let sign_in = wallet.begin_sign_in().unwrap();
    assert!(sign_in.starts_with(&format!("{issuer}/authorize?redirect_uri=civicproof%3A%2F%2Fwallet%2Fenroll&state=")));
    assert_eq!(
        agent().get(&sign_in).call().unwrap().status().as_u16(),
        200,
        "the issuer shows its sign-in page to a phone"
    );
    let query = |name: &str| {
        sign_in
            .split(['?', '&'])
            .find_map(|pair| pair.strip_prefix(&format!("{name}=")).map(str::to_owned))
            .unwrap()
    };
    // The person picks a test identity on that page; the issuer answers with a redirect to the app.
    let chosen = agent()
        .post(&format!("{issuer}/authorize"))
        .send_form([
            ("redirect_uri", "civicproof://wallet/enroll"),
            ("state", query("state").as_str()),
            ("code_challenge", query("code_challenge").as_str()),
            ("identity", "anna"),
        ])
        .unwrap();
    let back = chosen.headers().get("location").unwrap().to_str().unwrap().to_owned();
    assert!(back.starts_with("civicproof://wallet/enroll?code="));
    assert!(
        wallet.finish_sign_in(back.replace("state=", "state=x"), today.clone()).is_err(),
        "an answer to another sign-in is refused"
    );
    assert!(
        wallet.finish_sign_in(back.clone(), today.clone()).is_err(),
        "and the sign-in it was sent to is over"
    );

    // Start again and finish properly.
    let sign_in = wallet.begin_sign_in().unwrap();
    let query = |name: &str| {
        sign_in
            .split(['?', '&'])
            .find_map(|pair| pair.strip_prefix(&format!("{name}=")).map(str::to_owned))
            .unwrap()
    };
    let chosen = agent()
        .post(&format!("{issuer}/authorize"))
        .send_form([
            ("redirect_uri", "civicproof://wallet/enroll"),
            ("state", query("state").as_str()),
            ("code_challenge", query("code_challenge").as_str()),
            ("identity", "anna"),
        ])
        .unwrap();
    let back = chosen.headers().get("location").unwrap().to_str().unwrap().to_owned();
    let status = wallet.finish_sign_in(back, today.clone()).unwrap();
    assert!(status.enrolled && status.can_sign);
    assert_eq!(status.pseudonyms_used, Some(1));
    assert!(status.eligible_until.is_some());

    // Signing stores the sealed proof at the proof store.
    let signed = wallet.sign(TEXT.into(), today.clone(), None, false).unwrap();
    assert!(signed.checkable_by_others);
    assert!(
        signed.text_with_proof.is_none() && wallet.proof_to_send(signed.marker.clone()).is_none(),
        "the proof is at the proof store"
    );

    // Another phone, signed in as someone else, checks it.
    let (_, reader) = new_wallet();
    reader.connect(issuer.clone(), proof_store.clone(), policy.clone()).unwrap();
    assert!(
        reader.sign_in_as_test_identity("bo".into(), today.clone()).is_err(),
        "a person who is not eligible gets no credential"
    );
    reader.sign_in_as_test_identity("dana".into(), today.clone()).unwrap();
    let seen = reader.check(signed.text.clone(), today.clone(), None).unwrap();
    assert_eq!((seen[0].status.as_str(), seen[0].reason.as_str()), ("verified", "ok"));
    assert!(seen[0].demo && seen[0].issuer_name.as_deref().unwrap().contains("demo issuer"));
    let theirs = reader.sign(TEXT.into(), today.clone(), None, false).unwrap();
    assert_ne!(
        reader.check(theirs.text.clone(), today.clone(), None).unwrap()[0].tag,
        seen[0].tag,
        "two people, two tags"
    );

    // The command-line client checks the phone's message, and the phone checks the client's.
    let workdir = std::env::temp_dir().join(format!("civic-proof-mobile-{}-{}", std::process::id(), proof_store.rsplit(':').next().unwrap()));
    std::fs::create_dir_all(&workdir).unwrap();
    let cli_wallet = workdir.join("wallet.json");
    let common = ["--wallet", cli_wallet.to_str().unwrap(), "--resolver", proof_store.as_str()];
    let verified = cli(&[&common[..], &["verify", "--json"]].concat(), &signed.text);
    let verified: serde_json::Value = serde_json::from_str(&verified).unwrap();
    assert_eq!(verified[0]["result"]["status"], "verified", "the command-line client said: {verified}");
    cli(&[&common[..], &["enroll", "--issuer", issuer.as_str(), "--identity", "erik"]].concat(), "");
    let from_cli = cli(&[&common[..], &["sign"]].concat(), "Signed at a terminal, checked on a phone.");
    assert_eq!(wallet.check(from_cli, today.clone(), None).unwrap()[0].status, "verified");
    std::fs::remove_dir_all(&workdir).unwrap();

    // Asking for a new pseudonym is noted, and takes effect with a later credential.
    assert!(wallet.request_new_pseudonym(today.clone()).is_ok());
    assert!(
        wallet.sign(TEXT.into(), today.clone(), None, false).is_ok(),
        "the current pseudonym signs until then"
    );

    // Withdrawing a proof shows to everyone.
    wallet.withdraw(signed.marker.clone()).unwrap();
    let after = reader.check(signed.text, today.clone(), None).unwrap();
    assert_eq!((after[0].status.as_str(), after[0].reason.as_str()), ("unavailable", "proof_withdrawn"));

    // A connected wallet asks its proof store and nothing else: a demo proof that comes along is not used.
    let (_, demo) = new_wallet();
    demo.enroll_demo(today.clone()).unwrap();
    let from_a_demo = demo.sign(TEXT.into(), today.clone(), None, false).unwrap().text_with_proof.unwrap();
    assert_eq!(reader.check(from_a_demo, today.clone(), None).unwrap()[0].reason, "proof_not_found");

    // With the proof store gone, nothing is signed: a code never exists without its proof.
    drop(_store);
    let signed_before = wallet.history().len();
    let Err(error) = wallet.sign("One more.".into(), today.clone(), None, false) else {
        panic!("signed without a proof store")
    };
    assert!(matches!(error, CivicProofError::Unreachable(_)), "{error}");
    assert_eq!(wallet.history().len(), signed_before);
    assert_eq!(reader.check(theirs.text, today, None).unwrap()[0].reason, "resolver_unreachable");
}
