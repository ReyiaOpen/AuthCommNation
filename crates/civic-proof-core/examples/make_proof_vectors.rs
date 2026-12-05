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

use civic_proof_core::credential::{begin_issuance, begin_renewal, finish_issuance};
use civic_proof_core::trust::{KeyStatus, TrustPolicy, TrustedIssuer};
use civic_proof_core::{
    authorize_lasting, authorize_text, b64, canon, claims, seal, Authorization, Credential, Date, IssuerSigningKey, Marker, ProofObject, Receipt,
    ReceiptSigningKey, Scope,
};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

const ISSUER: &str = "vectors-issuer.civic-proof.example";
const STRANGER: &str = "unlisted-issuer.civic-proof.example";
const VALID_FROM: &str = "2026-12-01";
const VALID_UNTIL: &str = "2026-12-31";
/// The following month's credential of the same pseudonym.
const NEXT_FROM: &str = "2027-01-01";
const NEXT_UNTIL: &str = "2027-01-31";
const SIGNED_ON: &str = "2026-12-04";
const CONTEXT: &str = "reyia:incident:2026-000123";
/// A review platform's context for one product, and for another.
const PRODUCT: &str = "reviews.example/cafe-norden";
const OTHER_PRODUCT: &str = "reviews.example/bageri-ost";
/// The day the verifier's policy says the revoked key was revoked.
const REVOKED_ON: &str = "2026-12-10";

const TEXT: &str = "I think Denmark needs a broader discussion about digital sovereignty.";
const TWO_PARAGRAPHS: &str = "R\u{f8}dgr\u{f8}d med fl\u{f8}de.\n\nAnden del: p\u{e5} r\u{e5}dhuset.";
const REPLY: &str = "I agree, and it should start with open standards.";
const SECOND: &str = "And it should happen in the open.";
const NEXT_DAY: &str = "2026-12-05";
const REPORT: &str = "Smoke from the third floor at Havnegade 12. Two people at the window.";
const REVIEW: &str = "Good coffee, slow service.";
const SECOND_REVIEW: &str = "Went back in January. Still slow.";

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

/// A new pseudonym's first credential, and the issuer's part of the pseudonym secret.
fn enroll(key: &IssuerSigningKey, policy: &TrustPolicy) -> (Credential, String) {
    let (request, state) = begin_issuance().expect("commitment");
    let response = key.issue(&request, claims::DK_CPR_REGISTERED, d(VALID_FROM), d(VALID_UNTIL)).expect("issuance");
    (finish_issuance(&state, &response, policy).expect("credential"), response.nym_entropy)
}

/// The next month's credential of the same pseudonym.
fn renew(key: &IssuerSigningKey, policy: &TrustPolicy, credential: &Credential, entropy: &str) -> Credential {
    let (request, state) = begin_renewal(credential).expect("commitment");
    let response = key
        .reissue(&request, claims::DK_CPR_REGISTERED, d(NEXT_FROM), d(NEXT_UNTIL), entropy)
        .expect("issuance");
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
        "valid_until": proof.valid_until,
        "pseudonym": proof.nym,
        "pseudonym_scope": proof.scope,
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
    let retired = IssuerSigningKey::from_seed(ISSUER, "vectors-2024", b"civic-proof test vectors: PUBLIC seed of the retired key").unwrap();
    let stranger = IssuerSigningKey::from_seed(STRANGER, "k1", b"civic-proof test vectors: PUBLIC seed of an unlisted issuer").unwrap();

    // Holders sign while every key is still in good standing ...
    let signing_policy = TrustPolicy {
        version: 1,
        issuers: vec![
            issuer(
                ISSUER,
                &[(&active, KeyStatus::Active), (&revoked, KeyStatus::Active), (&retired, KeyStatus::Active)],
            ),
            issuer(STRANGER, &[(&stranger, KeyStatus::Active)]),
        ],
        resolvers: vec![],
        receipt_keys: vec![],
    };
    // A proof store's receipt keys, in every state a policy can list them in, and one it does not list.
    let store_key = |kid: &str, seed: &[u8]| ReceiptSigningKey::from_seed(kid, seed).unwrap();
    let store_active = store_key("vectors-store-2026", b"civic-proof test vectors: PUBLIC seed of the store's active key");
    let store_retired = store_key("vectors-store-2025", b"civic-proof test vectors: PUBLIC seed of the store's retired key");
    let store_revoked = store_key("vectors-store-2024", b"civic-proof test vectors: PUBLIC seed of the store's revoked key");
    let store_unlisted = store_key("vectors-store-unlisted", b"civic-proof test vectors: PUBLIC seed of a key no policy lists");
    let receipt_key = |key: &ReceiptSigningKey, status| {
        let mut entry = key.public_key_entry();
        entry.status = status;
        entry
    };
    // ... and verifiers check against this policy.
    let mut policy = TrustPolicy {
        version: 1,
        issuers: vec![issuer(
            ISSUER,
            &[(&active, KeyStatus::Active), (&revoked, KeyStatus::Revoked), (&retired, KeyStatus::Retired)],
        )],
        resolvers: vec![],
        receipt_keys: vec![
            receipt_key(&store_active, KeyStatus::Active),
            receipt_key(&store_retired, KeyStatus::Retired),
            receipt_key(&store_revoked, KeyStatus::Revoked),
        ],
    };
    policy.issuers[0].keys[1].revoked_on = Some(d(REVOKED_ON));

    let (holder, holder_entropy) = enroll(&active, &signing_policy);
    let (other_holder, _) = enroll(&active, &signing_policy);
    let (holder_of_revoked, _) = enroll(&revoked, &signing_policy);
    let (holder_of_retired, _) = enroll(&retired, &signing_policy);
    let (holder_of_stranger, _) = enroll(&stranger, &signing_policy);
    // The first holder a month later: a new credential, the same pseudonym.
    let holder_in_january = renew(&active, &signing_policy, &holder, &holder_entropy);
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
    let under_retired_key = sign(TEXT, &holder_of_retired, None);
    let m_retired = resolver.store(&under_retired_key);

    // Messages bound to one platform, with a tag that lasts there.
    let lasting = |day: &str, text: &str, credential: &Credential, context: &str| {
        authorize_lasting(text, credential, &signing_policy, d(day), context).expect("authorization")
    };
    let review = lasting(SIGNED_ON, REVIEW, &holder, PRODUCT);
    let m_review = resolver.store(&review);
    let review_in_january = lasting("2027-01-15", SECOND_REVIEW, &holder_in_january, PRODUCT);
    let m_review_in_january = resolver.store(&review_in_january);
    let review_of_other_product = lasting(SIGNED_ON, REVIEW, &holder, OTHER_PRODUCT);
    let m_review_of_other_product = resolver.store(&review_of_other_product);
    let review_by_other_holder = lasting(SIGNED_ON, REVIEW, &other_holder, PRODUCT);
    let m_review_by_other_holder = resolver.store(&review_by_other_holder);
    assert_eq!(review_in_january.proof.nym, review.proof.nym);
    assert_ne!(review_of_other_product.proof.nym, review.proof.nym);
    assert_ne!(review_by_other_holder.proof.nym, review.proof.nym);
    assert_ne!(review.proof.nym, main.proof.nym);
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
    let mut scope_added = report.proof.clone();
    scope_added.scope = Scope::Context;
    let m_scope_added = resolver.store_proof(&scope_added);
    let mut scope_removed = review.proof.clone();
    scope_removed.scope = Scope::Day;
    let m_scope_removed = resolver.store_proof(&scope_removed);
    let mut lasting_tag_borrowed = review.proof.clone();
    lasting_tag_borrowed.nym = review_by_other_holder.proof.nym.clone();
    let m_lasting_tag_borrowed = resolver.store_proof(&lasting_tag_borrowed);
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
            "The day after the credential's month, with no record of when the proof was stored.",
            TEXT,
            &m_main,
            "2027-01-01",
            with_attributes("expired", "credential_expired", &main.proof, 0),
        ),
        Case::new(
            "expired-but-stored-in-time",
            "A resolver recorded the proof while the credential was valid.",
            TEXT,
            &m_main,
            "2027-01-01",
            verified("ok_historical", &main.proof, 0),
        )
        .stored_on("2026-12-04"),
        Case::new(
            "ten-years-later",
            "Ten years on, the record of when the proof was stored still carries it.",
            TEXT,
            &m_main,
            "2036-12-04",
            verified("ok_historical", &main.proof, 0),
        )
        .stored_on("2026-12-04"),
        Case::new(
            "ten-years-later-altered",
            "Ten years on, an altered text is still caught.",
            altered,
            &m_main,
            "2036-12-04",
            failed("invalid", "content_mismatch"),
        )
        .stored_on("2026-12-04"),
        Case::new(
            "stored-on-the-last-day-of-validity",
            "Stored on the credential's last day: in time.",
            TEXT,
            &m_main,
            "2027-06-01",
            verified("ok_historical", &main.proof, 0),
        )
        .stored_on(VALID_UNTIL),
        Case::new(
            "stored-the-day-after-validity",
            "Stored one day after the credential's last day: too late.",
            TEXT,
            &m_main,
            "2027-06-01",
            with_attributes("expired", "credential_expired", &main.proof, 0),
        )
        .stored_on("2027-01-01"),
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
            "Genuine proof under an issuer key the policy lists as revoked, with no record of when the proof was stored.",
            TEXT,
            &m_revoked,
            "2026-12-15",
            with_attributes("revoked", "key_revoked", &under_revoked_key.proof, 0),
        ),
        Case::new(
            "revoked-key-stored-before-revocation",
            "The policy dates the revocation, and the proof was stored before that day: it stays verifiable.",
            TEXT,
            &m_revoked,
            "2026-12-15",
            verified("ok_historical", &under_revoked_key.proof, 0),
        )
        .stored_on("2026-12-04"),
        Case::new(
            "revoked-key-stored-before-revocation-ten-years-later",
            "The same, ten years on.",
            TEXT,
            &m_revoked,
            "2036-12-04",
            verified("ok_historical", &under_revoked_key.proof, 0),
        )
        .stored_on("2026-12-04"),
        Case::new(
            "revoked-key-stored-on-the-revocation-day",
            "Stored on the day of the revocation: not before it.",
            TEXT,
            &m_revoked,
            "2026-12-15",
            with_attributes("revoked", "key_revoked", &under_revoked_key.proof, 0),
        )
        .stored_on(REVOKED_ON),
        Case::new(
            "revoked-key-stored-after-revocation",
            "Stored after the revocation, while the credential's dates were still current.",
            TEXT,
            &m_revoked,
            "2026-12-15",
            with_attributes("revoked", "key_revoked", &under_revoked_key.proof, 0),
        )
        .stored_on("2026-12-12"),
        Case::new(
            "retired-key",
            "A retired issuer key issues nothing new. Proofs under it are accepted as before.",
            TEXT,
            &m_retired,
            "2026-12-05",
            verified("ok", &under_retired_key.proof, 0),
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
            "lasting-tag",
            "A review bound to one product. Its tag is scoped to the product alone, not to the day.",
            REVIEW,
            &m_review,
            "2026-12-05",
            verified("ok", &review.proof, 0),
        )
        .expected_context(PRODUCT),
        Case::new(
            "lasting-tag-next-month",
            "The same pseudonym reviews the product again with the next month's credential: the same tag.",
            SECOND_REVIEW,
            &m_review_in_january,
            "2027-01-16",
            verified("ok", &review_in_january.proof, 0),
        )
        .expected_context(PRODUCT),
        Case::new(
            "lasting-tag-other-context",
            "The same pseudonym, the same day, another product: an unrelated tag.",
            REVIEW,
            &m_review_of_other_product,
            "2026-12-05",
            verified("ok", &review_of_other_product.proof, 0),
        )
        .expected_context(OTHER_PRODUCT),
        Case::new(
            "lasting-tag-other-pseudonym",
            "Another pseudonym reviews the same product: another tag.",
            REVIEW,
            &m_review_by_other_holder,
            "2026-12-05",
            verified("ok", &review_by_other_holder.proof, 0),
        )
        .expected_context(PRODUCT),
        Case::new(
            "lasting-tag-shown-for-other-product",
            "A review moved to the page of another product.",
            REVIEW,
            &m_review,
            "2026-12-05",
            failed("invalid", "context_mismatch"),
        )
        .expected_context(OTHER_PRODUCT),
        Case::new(
            "lasting-tag-shown-in-public",
            "A review presented as an ordinary public message.",
            REVIEW,
            &m_review,
            "2026-12-05",
            failed("invalid", "context_mismatch"),
        ),
        Case::new(
            "tampered-scope-added",
            "A day-scoped proof relabelled as lasting.",
            REPORT,
            &m_scope_added,
            "2026-12-05",
            failed("invalid", "bad_proof"),
        )
        .expected_context(CONTEXT),
        Case::new(
            "tampered-scope-removed",
            "A lasting proof relabelled as day-scoped, to escape a ban or a one-per-product rule.",
            REVIEW,
            &m_scope_removed,
            "2026-12-05",
            failed("invalid", "bad_proof"),
        )
        .expected_context(PRODUCT),
        Case::new(
            "tampered-lasting-tag-borrowed",
            "The lasting tag replaced with another pseudonym's genuine tag for the same product.",
            REVIEW,
            &m_lasting_tag_borrowed,
            "2026-12-05",
            failed("invalid", "bad_proof"),
        )
        .expected_context(PRODUCT),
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
    let mut scope_without_context = main.proof.clone();
    scope_without_context.scope = Scope::Context;
    let mut scope_spelled_out = serde_json::to_value(&main.proof).unwrap();
    scope_spelled_out["scope"] = "day".into();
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
        {
            "name": "exported-lasting-proof",
            "note": "A proof bound to one product. `scope` is part of the presentation header.",
            "content": REVIEW,
            "proof": review.proof,
            "presentation_header": String::from_utf8(review.proof.presentation_header()).unwrap(),
            "today": "2026-12-05",
            "expected_context": PRODUCT,
            "expect": verified("ok", &review.proof, 0),
        },
        {
            "name": "exported-lasting-scope-without-context",
            "note": "A lasting tag needs a context to last in.",
            "content": TEXT,
            "proof": scope_without_context,
            "today": "2026-12-05",
            "expect": failed("invalid", "bad_proof"),
        },
        {
            "name": "exported-proof-scope-day-spelled-out",
            "note": "`scope` is \"context\" or absent. The default is never written.",
            "content": TEXT,
            "proof": scope_spelled_out,
            "today": "2026-12-05",
            "expect_error": true,
        },
        { "name": "exported-proof-unknown-field", "content": TEXT, "proof": with_extra, "today": "2026-12-05", "expect_error": true },
        { "name": "exported-proof-missing-field", "content": TEXT, "proof": missing_digest, "today": "2026-12-05", "expect_error": true },
    ]);

    // Storage receipts for the main proof, and every way one can fail to count.
    let receipt_case = |name: &str, note: &str, receipt: Value, lookup_id: &str, sealed: &[u8], expect: Option<&str>| {
        json!({
            "name": name,
            "note": note,
            "receipt": receipt,
            "lookup_id": lookup_id,
            "sealed": b64::encode(sealed),
            "expect_stored_on": expect,
        })
    };
    let as_json = |receipt: &Receipt| serde_json::to_value(receipt).unwrap();
    let genuine = store_active.sign(&main.lookup_id, &main.sealed, d(SIGNED_ON));
    let change = |edit: &dyn Fn(&mut Receipt)| {
        let mut receipt = genuine.clone();
        edit(&mut receipt);
        as_json(&receipt)
    };
    let mut genuine_case = receipt_case(
        "receipt",
        "A receipt from a key the policy lists as active. `signed_bytes` is what the signature covers.",
        as_json(&genuine),
        &main.lookup_id,
        &main.sealed,
        Some(SIGNED_ON),
    );
    genuine_case["signed_bytes"] = String::from_utf8(genuine.signed_bytes()).unwrap().into();
    let mut with_extra_member = as_json(&genuine);
    with_extra_member["note"] = "unsigned extra member".into();
    let mut unknown_member_case = receipt_case(
        "receipt-unknown-member",
        "A receipt with a member outside the specification is rejected.",
        with_extra_member,
        &main.lookup_id,
        &main.sealed,
        None,
    );
    unknown_member_case["expect_error"] = true.into();
    let receipts = json!([
        genuine_case,
        receipt_case(
            "receipt-retired-key",
            "Receipts under a retired key keep counting. That is what lets old proofs be verified.",
            as_json(&store_retired.sign(&main.lookup_id, &main.sealed, d(SIGNED_ON))),
            &main.lookup_id,
            &main.sealed,
            Some(SIGNED_ON),
        ),
        receipt_case(
            "receipt-revoked-key",
            "Receipts under a revoked key count for nothing.",
            as_json(&store_revoked.sign(&main.lookup_id, &main.sealed, d(SIGNED_ON))),
            &main.lookup_id,
            &main.sealed,
            None,
        ),
        receipt_case(
            "receipt-unlisted-key",
            "A correctly signed receipt from a key the policy does not list.",
            as_json(&store_unlisted.sign(&main.lookup_id, &main.sealed, d(SIGNED_ON))),
            &main.lookup_id,
            &main.sealed,
            None,
        ),
        receipt_case(
            "receipt-redated",
            "The day changed after signing, to make a late proof look timely.",
            change(&|r| r.stored_on = d("2026-11-30")),
            &main.lookup_id,
            &main.sealed,
            None,
        ),
        receipt_case(
            "receipt-relabelled-key",
            "The key identifier changed to another listed key.",
            change(&|r| r.kid = "vectors-store-2025".into()),
            &main.lookup_id,
            &main.sealed,
            None,
        ),
        receipt_case(
            "receipt-for-other-bytes",
            "A genuine receipt offered for a different sealed proof under the same identifier.",
            as_json(&genuine),
            &main.lookup_id,
            &reply.sealed,
            None,
        ),
        receipt_case(
            "receipt-for-other-identifier",
            "A genuine receipt offered under a different lookup identifier.",
            as_json(&genuine),
            &reply.lookup_id,
            &main.sealed,
            None,
        ),
        receipt_case(
            "receipt-other-version",
            "A receipt of another protocol version.",
            change(&|r| r.v = 2),
            &main.lookup_id,
            &main.sealed,
            None,
        ),
        receipt_case(
            "receipt-signature-truncated",
            "A signature of the wrong length.",
            change(&|r| r.sig.truncate(r.sig.len() - 2)),
            &main.lookup_id,
            &main.sealed,
            None,
        ),
        unknown_member_case,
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
            "`pseudonym` is the proof's tag and `pseudonym_scope` what it is scoped to. Cases that expect the same day tag were signed by the same pseudonym on the same day; platforms count on exactly this. Cases that expect the same lasting tag were signed by the same pseudonym for the same context, in whichever month.",
            "`stored_on` is the day a verifier has established the proof was stored, normally from a receipt. A credential lasts one calendar month here, so most cases dated later depend on it.",
            "The second issuer key is revoked with `revoked_on` set. Proofs under it count only when stored before that day.",
            "`receipts` are storage receipts with the lookup identifier and sealed proof they are offered for. `expect_stored_on` is the day a verifier may rely on, or null when the receipt counts for nothing. `expect_error` marks receipts that must be rejected as malformed.",
            "`documents` are whole texts: split them into signed segments and verify each against its marker, in order.",
            "`exported` cases carry the proof object in the clear. `expect_error` marks proof objects that must be rejected as malformed.",
        ]),
    );
    root.insert("policy".into(), serde_json::to_value(&policy).unwrap());
    root.insert("resolver".into(), serde_json::to_value(&resolver.0).unwrap());
    root.insert("cases".into(), cases.into_iter().map(Case::into_json).collect::<Vec<_>>().into());
    root.insert("documents".into(), documents);
    root.insert("exported".into(), exported);
    root.insert("receipts".into(), receipts);

    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../test-vectors/proofs.json");
    let mut out = serde_json::to_string_pretty(&Value::Object(root)).unwrap();
    out.push('\n');
    std::fs::write(path, out).expect("write proofs.json");
    println!("wrote {path}");
}
