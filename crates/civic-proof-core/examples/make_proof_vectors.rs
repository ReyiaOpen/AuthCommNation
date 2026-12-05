//! Generates `test-vectors/proofs.json`.
//!
//! ```text
//! cargo run -p civic-proof-core --example make_proof_vectors
//! ```
//!
//! Proofs are randomized, so every run produces different (equally valid) vectors.
//! Regenerate only when the protocol changes; `tests/vectors.rs`, the WebAssembly
//! test and `test-vectors/reference.py` all read the committed file.
//!
//! The issuer keys here are derived from public seeds. They exist only so that the
//! vectors are reproducible in structure; they must never appear in a real trust
//! policy.

use civic_proof_core::credential::{begin_issuance, finish_issuance};
use civic_proof_core::trust::{KeyStatus, TrustPolicy, TrustedIssuer};
use civic_proof_core::{authorize_text, b64, canon, claims, seal, Authorization, Credential, Date, IssuerSigningKey, Marker, ProofObject};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

const ISSUER: &str = "vectors-issuer.civic-proof.example";
const STRANGER: &str = "unlisted-issuer.civic-proof.example";
const VALID_FROM: &str = "2026-12-01";
const VALID_UNTIL: &str = "2027-01-31";
const SIGNED_ON: &str = "2026-12-04";
const CONTEXT: &str = "reyia:incident:2026-000123";

const TEXT: &str = "I think Denmark needs a broader discussion about digital sovereignty.";
const TWO_PARAGRAPHS: &str = "R\u{f8}dgr\u{f8}d med fl\u{f8}de.\n\nAnden del: p\u{e5} r\u{e5}dhuset.";
const REPLY: &str = "I agree, and it should start with open standards.";
const SECOND: &str = "And it should happen in the open.";
const NEXT_DAY: &str = "2026-12-05";
const REPORT: &str = "Smoke from the third floor at Havnegade 12. Two people at the window.";

fn d(s: &str) -> Date {
    Date::parse(s).expect("valid date")
}

fn issuer(id: &str, keys: &[(&IssuerSigningKey, KeyStatus)]) -> TrustedIssuer {
    TrustedIssuer {
        id: id.into(),
        name: "Test Vector Issuer (not a real issuer)".into(),
        jurisdiction: "DK".into(),
        demo: true,
        claims: vec![claims::DK_CPR_REGISTERED.into()],
        keys: keys
            .iter()
            .map(|(key, status)| {
                let mut entry = key.public_key_entry();
                entry.status = *status;
                entry
            })
            .collect(),
    }
}

fn enroll(key: &IssuerSigningKey, policy: &TrustPolicy) -> Credential {
    let (request, state) = begin_issuance().expect("commitment");
    let response = key.issue(&request, claims::DK_CPR_REGISTERED, d(VALID_FROM), d(VALID_UNTIL)).expect("issuance");
    finish_issuance(&state, &response, policy).expect("credential")
}

/// The stand-in for a resolver: lookup identifier to sealed proof.
#[derive(Default)]
struct Resolver(BTreeMap<String, String>);

impl Resolver {
    fn store(&mut self, auth: &Authorization) -> String {
        self.0.insert(auth.lookup_id.clone(), b64::encode(&auth.sealed));
        auth.marker.to_string()
    }

    /// Seals arbitrary bytes under a fresh marker and stores them.
    fn store_plaintext(&mut self, plaintext: &[u8]) -> String {
        let marker = Marker::generate(Some("DK")).expect("marker");
        let sealed = seal::seal(&marker.secret, plaintext).expect("seal");
        self.0.insert(seal::lookup_id(&marker.secret), b64::encode(sealed));
        marker.to_string()
    }

    fn store_proof(&mut self, proof: &ProofObject) -> String {
        self.store_plaintext(proof.to_json().as_bytes())
    }

    /// Stores bytes that were not sealed under the marker they are filed under.
    fn store_raw(&mut self, raw: &[u8]) -> String {
        let marker = Marker::generate(Some("DK")).expect("marker");
        self.0.insert(seal::lookup_id(&marker.secret), b64::encode(raw));
        marker.to_string()
    }
}

fn verified(reason: &str, proof: &ProofObject, warnings: usize) -> Value {
    with_attributes("verified", reason, proof, warnings)
}

/// What a verifier must report for a genuine proof that covers the content.
fn with_attributes(status: &str, reason: &str, proof: &ProofObject, warnings: usize) -> Value {
    json!({
        "status": status,
        "reason": reason,
        "integrity": true,
        "claim": claims::DK_CPR_REGISTERED,
        "jurisdiction": "DK",
        "issuer": proof.issuer,
        "demo_issuer": true,
        "signed_on": proof.signed_on,
        "valid_until": VALID_UNTIL,
        "pseudonym": proof.nym,
        "warning_count": warnings,
    })
}

fn failed(status: &str, reason: &str) -> Value {
    json!({ "status": status, "reason": reason, "integrity": false, "warning_count": 0 })
}

struct Case<'a> {
    name: &'a str,
    note: &'a str,
    content: &'a str,
    marker: &'a str,
    today: &'a str,
    expect: Value,
    source: Option<&'a str>,
    stored_on: Option<&'a str>,
    expected_context: Option<&'a str>,
}

impl<'a> Case<'a> {
    fn new(name: &'a str, note: &'a str, content: &'a str, marker: &'a str, today: &'a str, expect: Value) -> Self {
        Self {
            name,
            note,
            content,
            marker,
            today,
            expect,
            source: None,
            stored_on: None,
            expected_context: None,
        }
    }

    fn source(mut self, source: &'a str) -> Self {
        self.source = Some(source);
        self
    }

    fn stored_on(mut self, date: &'a str) -> Self {
        self.stored_on = Some(date);
        self
    }

    fn expected_context(mut self, context: &'a str) -> Self {
        self.expected_context = Some(context);
        self
    }

    fn into_json(self) -> Value {
        let mut case = Map::new();
        case.insert("name".into(), self.name.into());
        case.insert("note".into(), self.note.into());
        case.insert("content".into(), self.content.into());
        case.insert("marker".into(), self.marker.into());
        case.insert("source".into(), self.source.unwrap_or("resolver").into());
        case.insert("today".into(), self.today.into());
        if let Some(date) = self.stored_on {
            case.insert("stored_on".into(), date.into());
        }
        if let Some(context) = self.expected_context {
            case.insert("expected_context".into(), context.into());
        }
        case.insert("expect".into(), self.expect);
        Value::Object(case)
    }
}

fn main() {
    let active = IssuerSigningKey::from_seed(ISSUER, "vectors-2026", b"civic-proof test vectors: PUBLIC seed of the active key").unwrap();
    let revoked = IssuerSigningKey::from_seed(ISSUER, "vectors-2025", b"civic-proof test vectors: PUBLIC seed of the revoked key").unwrap();
    let stranger = IssuerSigningKey::from_seed(STRANGER, "k1", b"civic-proof test vectors: PUBLIC seed of an unlisted issuer").unwrap();

    // Holders sign while every key is still in good standing ...
    let signing_policy = TrustPolicy {
        version: 1,
        issuers: vec![
            issuer(ISSUER, &[(&active, KeyStatus::Active), (&revoked, KeyStatus::Active)]),
            issuer(STRANGER, &[(&stranger, KeyStatus::Active)]),
        ],
        resolvers: vec![],
        receipt_keys: vec![],
    };
    // ... and verifiers check against this policy.
    let policy = TrustPolicy {
        version: 1,
        issuers: vec![issuer(ISSUER, &[(&active, KeyStatus::Active), (&revoked, KeyStatus::Revoked)])],
        resolvers: vec![],
        receipt_keys: vec![],
    };

    let holder = enroll(&active, &signing_policy);
    let other_holder = enroll(&active, &signing_policy);
    let holder_of_revoked = enroll(&revoked, &signing_policy);
    let holder_of_stranger = enroll(&stranger, &signing_policy);
    let sign_on = |day: &str, text: &str, credential: &Credential, context: Option<&str>| {
        authorize_text(text, credential, &signing_policy, d(day), context).expect("authorization")
    };
    let sign = |text: &str, credential: &Credential, context: Option<&str>| sign_on(SIGNED_ON, text, credential, context);

    let mut resolver = Resolver::default();
    let main = sign(TEXT, &holder, None);
    let m_main = resolver.store(&main);
    let m_paragraphs = resolver.store(&sign(TWO_PARAGRAPHS, &holder, None));
    let reply = sign(REPLY, &other_holder, None);
    let m_reply = resolver.store(&reply);
    // The same pseudonym again on the same day, and once more on the next day.
    let second = sign(SECOND, &holder, None);
    let m_second = resolver.store(&second);
    let next_day = sign_on(NEXT_DAY, SECOND, &holder, None);
    let m_next_day = resolver.store(&next_day);
    assert_eq!(second.proof.nym, main.proof.nym);
    assert_ne!(next_day.proof.nym, main.proof.nym);
    assert_ne!(reply.proof.nym, main.proof.nym);
    let report = sign(REPORT, &holder, Some(CONTEXT));
    let m_context = resolver.store(&report);
    assert_ne!(report.proof.nym, main.proof.nym);
    let under_revoked_key = sign(TEXT, &holder_of_revoked, None);
    let m_revoked = resolver.store(&under_revoked_key);
    let m_stranger = resolver.store(&sign(TEXT, &holder_of_stranger, None));
    let m_absent = Marker::generate(Some("DK")).unwrap().to_string();
    let m_hint_se = Marker {
        hint: Some("SE".into()),
        secret: main.marker.secret,
    }
    .to_string();
    let m_no_hint = Marker {
        hint: None,
        secret: main.marker.secret,
    }
    .to_string();

    // Proof objects changed after signing, each stored under its own marker.
    let tampered = |change: &dyn Fn(&mut ProofObject)| {
        let mut proof = main.proof.clone();
        change(&mut proof);
        proof
    };
    let other_text = "I think Denmark needs no discussion about digital sovereignty.";
    let m_signed_on = resolver.store_proof(&tampered(&|p| p.signed_on = d("2026-12-20")));
    let m_validity = resolver.store_proof(&tampered(&|p| p.valid_until = d("2030-01-31")));
    let m_digest = resolver.store_proof(&tampered(&|p| p.digest = b64::encode(canon::digest(other_text))));
    let m_claim = resolver.store_proof(&tampered(&|p| p.claim = claims::DK_EID_AUTHENTICATED.into()));
    let m_context_added = resolver.store_proof(&tampered(&|p| p.context = Some(CONTEXT.into())));
    let m_nym_borrowed = resolver.store_proof(&tampered(&|p| p.nym = reply.proof.nym.clone()));
    let m_nym_other_day = resolver.store_proof(&tampered(&|p| p.nym = next_day.proof.nym.clone()));
    let m_version = resolver.store_proof(&tampered(&|p| p.v = 2));
    let m_canon = resolver.store_proof(&tampered(&|p| p.canon = "text-v2".into()));
    let mut with_extra = serde_json::to_value(&main.proof).unwrap();
    with_extra["note"] = "unauthenticated extra field".into();
    let m_extra_field = resolver.store_plaintext(with_extra.to_string().as_bytes());
    let m_not_json = resolver.store_plaintext(b"this is not a proof object");
    let m_swapped = resolver.store_raw(&main.sealed);
    let mut garbage = vec![0xA5u8; 96];
    garbage[0] = 0x01;
    let m_garbage = resolver.store_raw(&garbage);

    let reformatted = "\r\n  I think Denmark  needs a\u{a0}broader discussion about digital sovereignty. \r\n\r\n";
    let paragraphs_reformatted = "R\u{f8}dgr\u{f8}d med fl\u{f8}de.\r\n \r\nAnden del:\tpa\u{30a} ra\u{30a}dhuset.\u{2028}";
    let paragraphs_joined = "R\u{f8}dgr\u{f8}d med fl\u{f8}de. Anden del: p\u{e5} r\u{e5}dhuset.";
    let altered = "I think Denmark needs a narrower discussion about digital sovereignty.";
    let lower_case = "i think denmark needs a broader discussion about digital sovereignty.";
    let ok = |warnings| verified("ok", &main.proof, warnings);

    let cases = vec![
        Case::new("verified", "The exact signed text.", TEXT, &m_main, "2026-12-05", ok(0)),
        Case::new(
            "verified-reformatted",
            "White space and line endings changed by a platform.",
            reformatted,
            &m_main,
            "2026-12-05",
            ok(0),
        ),
        Case::new(
            "verified-paragraphs",
            "Two paragraphs, as signed.",
            TWO_PARAGRAPHS,
            &m_paragraphs,
            "2026-12-05",
            ok(0),
        ),
        Case::new(
            "verified-paragraphs-reformatted",
            "CRLF, a tab, a trailing LINE SEPARATOR and decomposed letters.",
            paragraphs_reformatted,
            &m_paragraphs,
            "2026-12-05",
            ok(0),
        ),
        Case::new(
            "paragraphs-joined",
            "A line break replaced by a space is a change of content.",
            paragraphs_joined,
            &m_paragraphs,
            "2026-12-05",
            failed("invalid", "content_mismatch"),
        ),
        Case::new(
            "altered-word",
            "One word changed.",
            altered,
            &m_main,
            "2026-12-05",
            failed("invalid", "content_mismatch"),
        ),
        Case::new(
            "altered-case",
            "Letter case changed.",
            lower_case,
            &m_main,
            "2026-12-05",
            failed("invalid", "content_mismatch"),
        ),
        Case::new(
            "empty-content",
            "The marker alone.",
            "",
            &m_main,
            "2026-12-05",
            failed("invalid", "content_mismatch"),
        ),
        Case::new(
            "pseudonym-same-day",
            "A second message from the same pseudonym on the same day carries the same tag as the first.",
            SECOND,
            &m_second,
            "2026-12-05",
            ok(0),
        ),
        Case::new(
            "pseudonym-next-day",
            "The same pseudonym a day later: a different tag, which cannot be linked to the first day's.",
            SECOND,
            &m_next_day,
            "2026-12-05",
            verified("ok", &next_day.proof, 0),
        ),
        Case::new(
            "pseudonym-other-credential",
            "Another credential on the same day: another pseudonym, another tag.",
            REPLY,
            &m_reply,
            "2026-12-05",
            verified("ok", &reply.proof, 0),
        ),
        Case::new(
            "tampered-pseudonym-borrowed",
            "The tag replaced with another pseudonym's genuine tag for the same day.",
            TEXT,
            &m_nym_borrowed,
            "2026-12-05",
            failed("invalid", "bad_proof"),
        ),
        Case::new(
            "tampered-pseudonym-other-day",
            "The tag replaced with the signer's own tag for another day, to escape a daily count.",
            TEXT,
            &m_nym_other_day,
            "2026-12-05",
            failed("invalid", "bad_proof"),
        ),
        Case::new("marker-without-hint", "The hint is optional.", TEXT, &m_no_hint, "2026-12-05", ok(0)),
        Case::new(
            "marker-hint-mismatch",
            "The hint is not trusted; a wrong hint only warns.",
            TEXT,
            &m_hint_se,
            "2026-12-05",
            ok(1),
        ),
        Case::new(
            "signed-in-the-future",
            "The verifier's clock is behind the stated signing date.",
            TEXT,
            &m_main,
            "2026-12-03",
            ok(1),
        ),
        Case::new("last-day-of-validity", "Still current on the last day.", TEXT, &m_main, VALID_UNTIL, ok(0)),
        Case::new(
            "expired",
            "After the credential's validity, with no record of when the proof was stored.",
            TEXT,
            &m_main,
            "2027-02-01",
            with_attributes("expired", "credential_expired", &main.proof, 0),
        ),
        Case::new(
            "expired-but-stored-in-time",
            "A resolver recorded the proof while the credential was valid.",
            TEXT,
            &m_main,
            "2027-02-01",
            verified("ok_historical", &main.proof, 0),
        )
        .stored_on("2026-12-04"),
        Case::new(
            "expired-and-stored-late",
            "The proof first appeared after the credential expired.",
            TEXT,
            &m_main,
            "2027-03-01",
            with_attributes("expired", "credential_expired", &main.proof, 0),
        )
        .stored_on("2027-02-10"),
        Case::new(
            "revoked-key",
            "Genuine proof under an issuer key the policy lists as revoked.",
            TEXT,
            &m_revoked,
            "2026-12-05",
            with_attributes("revoked", "key_revoked", &under_revoked_key.proof, 0),
        ),
        Case::new(
            "unknown-issuer",
            "Genuine proof from an issuer that is not in the policy.",
            TEXT,
            &m_stranger,
            "2026-12-05",
            failed("unavailable", "unknown_issuer"),
        ),
        Case::new(
            "proof-not-found",
            "No proof is stored for this marker.",
            TEXT,
            &m_absent,
            "2026-12-05",
            failed("unavailable", "proof_not_found"),
        ),
        Case::new(
            "proof-withdrawn",
            "The resolver reports the proof as withdrawn.",
            TEXT,
            &m_main,
            "2026-12-05",
            failed("unavailable", "proof_withdrawn"),
        )
        .source("withdrawn"),
        Case::new(
            "resolver-unreachable",
            "No resolver answered.",
            TEXT,
            &m_main,
            "2026-12-05",
            failed("unavailable", "resolver_unreachable"),
        )
        .source("unreachable"),
        Case::new(
            "resolver-returns-other-proof",
            "A resolver answers with a proof sealed under a different marker.",
            TEXT,
            &m_swapped,
            "2026-12-05",
            failed("unavailable", "proof_unreadable"),
        ),
        Case::new(
            "resolver-returns-garbage",
            "Stored bytes that do not open.",
            TEXT,
            &m_garbage,
            "2026-12-05",
            failed("unavailable", "proof_unreadable"),
        ),
        Case::new(
            "sealed-non-json",
            "Opens, but is not a proof object.",
            TEXT,
            &m_not_json,
            "2026-12-05",
            failed("unavailable", "proof_unreadable"),
        ),
        Case::new(
            "sealed-unknown-field",
            "A proof object with a field outside the specification is rejected.",
            TEXT,
            &m_extra_field,
            "2026-12-05",
            failed("unavailable", "proof_unreadable"),
        ),
        Case::new(
            "unsupported-version",
            "Protocol version 2.",
            TEXT,
            &m_version,
            "2026-12-05",
            failed("unavailable", "unsupported"),
        ),
        Case::new(
            "unsupported-canonicalization",
            "An unknown canonicalization.",
            TEXT,
            &m_canon,
            "2026-12-05",
            failed("unavailable", "unsupported"),
        ),
        Case::new(
            "tampered-signing-date",
            "signed_on changed after signing.",
            TEXT,
            &m_signed_on,
            "2026-12-21",
            failed("invalid", "bad_proof"),
        ),
        Case::new(
            "tampered-validity",
            "valid_until extended after signing.",
            TEXT,
            &m_validity,
            "2028-01-01",
            failed("invalid", "bad_proof"),
        ),
        Case::new(
            "tampered-digest",
            "The digest replaced with the digest of other text: a proof cannot be re-pointed.",
            other_text,
            &m_digest,
            "2026-12-05",
            failed("invalid", "bad_proof"),
        ),
        Case::new(
            "tampered-claim",
            "The claim replaced with one the issuer is not accredited for.",
            TEXT,
            &m_claim,
            "2026-12-05",
            failed("invalid", "claim_not_accredited"),
        ),
        Case::new(
            "tampered-context",
            "A context added after signing.",
            TEXT,
            &m_context_added,
            "2026-12-05",
            failed("invalid", "bad_proof"),
        )
        .expected_context(CONTEXT),
        Case::new(
            "context-bound",
            "A report bound to an incident, checked for that incident. Its tag is scoped to the incident and differs from the same pseudonym's public tag.",
            REPORT,
            &m_context,
            "2026-12-05",
            verified("ok", &report.proof, 0),
        )
        .expected_context(CONTEXT),
        Case::new(
            "context-bound-shown-in-public",
            "The same report presented as an ordinary public message.",
            REPORT,
            &m_context,
            "2026-12-05",
            failed("invalid", "context_mismatch"),
        ),
        Case::new(
            "context-bound-other-incident",
            "The same report replayed into a different incident.",
            REPORT,
            &m_context,
            "2026-12-05",
            failed("invalid", "context_mismatch"),
        )
        .expected_context("reyia:incident:2026-000999"),
        Case::new(
            "public-message-in-context",
            "An ordinary public message offered where a context-bound proof is required.",
            TEXT,
            &m_main,
            "2026-12-05",
            failed("invalid", "context_mismatch"),
        )
        .expected_context(CONTEXT),
    ];

    let documents = json!([
        {
            "name": "no-marker",
            "note": "Text without a marker is unverified, not invalid.",
            "text": TEXT,
            "today": "2026-12-05",
            "expect": [],
            "unsigned_tail": TEXT,
        },
        {
            "name": "statement-reply-and-postscript",
            "note": "Two signed statements by different holders, then unsigned text.",
            "text": format!("{TEXT} {m_main}\n\n{REPLY}\n{m_reply}\nUnsigned postscript."),
            "today": "2026-12-05",
            "expect": [ok(0), verified("ok", &reply.proof, 0)],
            "unsigned_tail": "\nUnsigned postscript.",
        },
        {
            "name": "preface-added",
            "note": "Text placed before a signed statement becomes part of what the marker covers.",
            "text": format!("BREAKING: {TEXT} {m_main}"),
            "today": "2026-12-05",
            "expect": [failed("invalid", "content_mismatch")],
            "unsigned_tail": "",
        },
        {
            "name": "quote-edited-reply-intact",
            "note": "An altered quotation fails without affecting the reply below it.",
            "text": format!("{altered} {m_main}\n\n{REPLY} {m_reply}"),
            "today": "2026-12-05",
            "expect": [failed("invalid", "content_mismatch"), verified("ok", &reply.proof, 0)],
            "unsigned_tail": "",
        },
        {
            "name": "marker-moved-to-other-text",
            "note": "A marker copied under a statement it was not issued for.",
            "text": format!("Denmark should leave every international standards body. {m_main}"),
            "today": "2026-12-05",
            "expect": [failed("invalid", "content_mismatch")],
            "unsigned_tail": "",
        },
    ]);

    let mut missing_digest = serde_json::to_value(&main.proof).unwrap();
    missing_digest.as_object_mut().unwrap().remove("digest");
    let exported = json!([
        {
            "name": "exported-proof",
            "note": "A proof object carried with the message, verified without a resolver.",
            "content": TEXT,
            "proof": main.proof,
            "presentation_header": String::from_utf8(main.proof.presentation_header()).unwrap(),
            "today": "2026-12-05",
            "expect": ok(0),
        },
        {
            "name": "exported-proof-altered-text",
            "content": altered,
            "proof": main.proof,
            "today": "2026-12-05",
            "expect": failed("invalid", "content_mismatch"),
        },
        { "name": "exported-proof-unknown-field", "content": TEXT, "proof": with_extra, "today": "2026-12-05", "expect_error": true },
        { "name": "exported-proof-missing-field", "content": TEXT, "proof": missing_digest, "today": "2026-12-05", "expect_error": true },
    ]);

    let mut root = Map::new();
    root.insert("format".into(), "civic-proof test vectors: proofs".into());
    root.insert(
        "how_to_read".into(),
        json!([
            "`policy` is the verifier's trust policy. Its issuer keys come from public seeds and are for testing only.",
            "`resolver` maps a lookup identifier to a base64url sealed proof, standing in for a proof resolver.",
            "For a case with source `resolver`, derive the lookup identifier from `marker`; an absent entry means the proof was not found. Sources `withdrawn` and `unreachable` are the resolver's other answers.",
            "`expect` lists the fields a conforming verifier must report. When `integrity` is false no claim, issuer, date or pseudonym may be reported.",
            "`pseudonym` is the proof's day tag. Cases that expect the same value were signed with the same credential on the same day; platforms count on exactly this.",
            "`documents` are whole texts: split them into signed segments and verify each against its marker, in order.",
            "`exported` cases carry the proof object in the clear. `expect_error` marks proof objects that must be rejected as malformed.",
        ]),
    );
    root.insert("policy".into(), serde_json::to_value(&policy).unwrap());
    root.insert("resolver".into(), serde_json::to_value(&resolver.0).unwrap());
    root.insert("cases".into(), cases.into_iter().map(Case::into_json).collect::<Vec<_>>().into());
    root.insert("documents".into(), documents);
    root.insert("exported".into(), exported);

    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../test-vectors/proofs.json");
    let mut out = serde_json::to_string_pretty(&Value::Object(root)).unwrap();
    out.push('\n');
    std::fs::write(path, out).expect("write proofs.json");
    println!("wrote {path}");
}
