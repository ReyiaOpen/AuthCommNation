//! Runs the published test vectors in `test-vectors/` against this implementation.
//!
//! The canonicalization, marker and sealing vectors are authored independently of
//! this crate (see `test-vectors/make_vectors.py`); the proof vectors were produced by
//! `examples/make_proof_vectors.rs` and pin the behaviour of the verifier.

use civic_proof_core::marker::{signed_segments, unsigned_tail};
use civic_proof_core::{
    b64, canon, receipt_date, seal, verify_marked, verify_proof, Date, Marker, ProofObject, ProofSource, Receipt, TrustPolicy, Verification, VerifyContext,
};
use serde_json::Value;

fn load(name: &str) -> Value {
    let path = format!("{}/../../test-vectors/{name}", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"))).unwrap()
}

fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap_or_else(|| panic!("missing string field {key} in {value}"))
}

fn list<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    value[key].as_array().unwrap_or_else(|| panic!("missing array field {key}"))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[test]
fn canonicalization_vectors() {
    let vectors = load("canonicalization.json");
    let cases = list(&vectors, "cases");
    assert!(cases.len() >= 30);
    for case in cases {
        let name = text(case, "name");
        let canonical = canon::canonicalize(text(case, "input"));
        assert_eq!(canonical, text(case, "canonical"), "{name}");
        assert_eq!(canon::canonicalize(&canonical), canonical, "{name}: idempotent");
        let digest = canon::digest(text(case, "input"));
        assert_eq!(b64::encode(digest), text(case, "digest"), "{name}");
        assert_eq!(hex(&digest), text(case, "digest_hex"), "{name}");
    }
    for pair in list(&vectors, "distinct") {
        assert_ne!(canon::digest(text(pair, "a")), canon::digest(text(pair, "b")), "{}", text(pair, "name"));
    }
}

#[test]
fn marker_vectors() {
    let vectors = load("markers.json");
    for case in list(&vectors, "valid") {
        let marker = Marker::parse(text(case, "marker")).unwrap_or_else(|_| panic!("{case}"));
        assert_eq!(marker.hint.as_deref(), case["hint"].as_str(), "{case}");
        assert_eq!(hex(&marker.secret), text(case, "secret_hex"), "{case}");
        assert_eq!(seal::lookup_id(&marker.secret), text(case, "lookup_id"), "{case}");
        assert_eq!(marker.to_string(), text(case, "marker"), "{case}");
    }
    for case in list(&vectors, "invalid") {
        assert!(Marker::parse(text(case, "marker")).is_err(), "{case}");
    }
    for case in list(&vectors, "segmentation") {
        let name = text(case, "name");
        let segments = signed_segments(text(case, "text"));
        let expected = list(case, "segments");
        assert_eq!(segments.len(), expected.len(), "{name}");
        for (segment, expected) in segments.iter().zip(expected) {
            assert_eq!(segment.marker.to_string(), text(expected, "marker"), "{name}");
            assert_eq!(segment.content, text(expected, "content"), "{name}");
        }
        assert_eq!(unsigned_tail(text(case, "text")), text(case, "unsigned_tail"), "{name}");
    }
}

#[test]
fn sealing_vectors() {
    let vectors = load("sealing.json");
    for case in list(&vectors, "cases") {
        let marker = Marker::parse(text(case, "marker")).unwrap();
        assert_eq!(seal::lookup_id(&marker.secret), text(case, "lookup_id"));
        let sealed = b64::decode(text(case, "sealed")).unwrap();
        let plain = seal::open(&marker.secret, &sealed).unwrap_or_else(|_| panic!("{} does not open", text(case, "name")));
        assert_eq!(String::from_utf8(plain).unwrap(), text(case, "plaintext"));
    }
    for case in list(&vectors, "must_fail") {
        let marker = Marker::parse(text(case, "marker")).unwrap();
        let sealed = b64::decode(text(case, "sealed")).unwrap();
        assert!(seal::open(&marker.secret, &sealed).is_err(), "{}", text(case, "name"));
    }
}

fn context(case: &Value) -> VerifyContext {
    let date = |key: &str| case[key].as_str().map(|s| Date::parse(s).unwrap());
    VerifyContext {
        today: date("today").expect("today"),
        stored_on: date("stored_on"),
        expected_context: case["expected_context"].as_str().map(str::to_owned),
    }
}

/// Compares a result with the vector's `expect` object.
fn check(name: &str, v: &Verification, expect: &Value) {
    let got = serde_json::to_value(v).unwrap();
    for (key, expected) in expect.as_object().unwrap() {
        if key == "warning_count" {
            assert_eq!(v.warnings.len() as u64, expected.as_u64().unwrap(), "{name}: warnings {:?}", v.warnings);
        } else {
            assert_eq!(&got[key], expected, "{name}: {key}");
        }
    }
    if !v.integrity {
        for key in [
            "claim",
            "claim_label",
            "issuer",
            "issuer_name",
            "jurisdiction",
            "signed_on",
            "valid_until",
            "pseudonym",
            "pseudonym_scope",
        ] {
            assert!(got.get(key).is_none(), "{name}: {key} reported without integrity");
        }
        assert!(!v.demo_issuer, "{name}");
    }
}

fn verify_with_resolver(content: &str, marker: &str, source: &str, vectors: &Value, policy: &TrustPolicy, ctx: &VerifyContext) -> Verification {
    let marker = Marker::parse(marker).unwrap();
    let stored = vectors["resolver"][seal::lookup_id(&marker.secret)].as_str().map(|s| b64::decode(s).unwrap());
    let source = match (source, &stored) {
        ("resolver", Some(sealed)) => ProofSource::Sealed(sealed),
        ("resolver", None) => ProofSource::NotFound,
        ("withdrawn", _) => ProofSource::Withdrawn,
        ("unreachable", _) => ProofSource::Unreachable,
        (other, _) => panic!("unknown source {other}"),
    };
    verify_marked(content, &marker, source, policy, ctx)
}

#[test]
fn proof_vectors() {
    let vectors = load("proofs.json");
    let policy = TrustPolicy::from_json(&vectors["policy"].to_string()).unwrap();

    let cases = list(&vectors, "cases");
    assert!(cases.len() >= 30);
    // The day tag: same pseudonym and day, same tag; another day or credential, another tag.
    let tag = |name: &str| {
        let case = cases.iter().find(|c| text(c, "name") == name).unwrap_or_else(|| panic!("no case {name}"));
        text(&case["expect"], "pseudonym").to_owned()
    };
    assert_eq!(tag("verified"), tag("pseudonym-same-day"));
    assert_ne!(tag("verified"), tag("pseudonym-next-day"));
    assert_ne!(tag("verified"), tag("pseudonym-other-credential"));
    assert_ne!(tag("verified"), tag("context-bound"));
    // The lasting tag: same pseudonym and context, same tag, in whichever month.
    assert_eq!(tag("lasting-tag"), tag("lasting-tag-next-month"));
    assert_ne!(tag("lasting-tag"), tag("lasting-tag-other-context"));
    assert_ne!(tag("lasting-tag"), tag("lasting-tag-other-pseudonym"));
    assert_ne!(tag("lasting-tag"), tag("verified"));
    let mut reasons = std::collections::BTreeSet::new();
    for case in cases {
        let name = text(case, "name");
        let v = verify_with_resolver(
            text(case, "content"),
            text(case, "marker"),
            text(case, "source"),
            &vectors,
            &policy,
            &context(case),
        );
        check(name, &v, &case["expect"]);
        reasons.insert(text(&case["expect"], "reason").to_owned());
    }
    // The vectors exercise every reason a marked message can produce, except a proof
    // whose signing date lies outside its credential's validity: an honest signer
    // cannot create one, so there is no genuine proof to publish as a vector.
    for reason in [
        "ok",
        "ok_historical",
        "content_mismatch",
        "bad_proof",
        "claim_not_accredited",
        "context_mismatch",
        "credential_expired",
        "key_revoked",
        "proof_not_found",
        "proof_withdrawn",
        "resolver_unreachable",
        "proof_unreadable",
        "unknown_issuer",
        "unsupported",
    ] {
        assert!(reasons.contains(reason), "no vector for {reason}");
    }

    for document in list(&vectors, "documents") {
        let name = text(document, "name");
        let segments = signed_segments(text(document, "text"));
        let expected = list(document, "expect");
        assert_eq!(segments.len(), expected.len(), "{name}");
        for (segment, expect) in segments.iter().zip(expected) {
            let v = verify_with_resolver(segment.content, &segment.marker.to_string(), "resolver", &vectors, &policy, &context(document));
            check(name, &v, expect);
        }
        assert_eq!(unsigned_tail(text(document, "text")), text(document, "unsigned_tail"), "{name}");
    }

    for case in list(&vectors, "exported") {
        let name = text(case, "name");
        let parsed = ProofObject::from_json(case["proof"].to_string().as_bytes());
        if case["expect_error"].as_bool() == Some(true) {
            assert!(parsed.is_err(), "{name}");
            continue;
        }
        let proof = parsed.unwrap_or_else(|e| panic!("{name}: {e}"));
        if let Some(header) = case["presentation_header"].as_str() {
            assert_eq!(String::from_utf8(proof.presentation_header()).unwrap(), header, "{name}");
        }
        check(name, &verify_proof(text(case, "content"), &proof, &policy, &context(case)), &case["expect"]);
    }
}

#[test]
fn receipt_vectors() {
    let vectors = load("proofs.json");
    let policy = TrustPolicy::from_json(&vectors["policy"].to_string()).unwrap();
    let cases = list(&vectors, "receipts");
    assert!(cases.len() >= 10);
    let mut accepted = 0;
    for case in cases {
        let name = text(case, "name");
        let parsed = Receipt::from_json(case["receipt"].to_string().as_bytes());
        if case["expect_error"].as_bool() == Some(true) {
            assert!(parsed.is_err(), "{name}");
            continue;
        }
        let receipt = parsed.unwrap_or_else(|e| panic!("{name}: {e}"));
        if let Some(signed) = case["signed_bytes"].as_str() {
            assert_eq!(String::from_utf8(receipt.signed_bytes()).unwrap(), signed, "{name}");
        }
        let sealed = b64::decode(text(case, "sealed")).unwrap();
        let stored_on = receipt_date(&receipt, text(case, "lookup_id"), &sealed, &policy);
        assert_eq!(stored_on.map(|day| day.to_string()).as_deref(), case["expect_stored_on"].as_str(), "{name}");
        accepted += usize::from(stored_on.is_some());
    }
    assert_eq!(accepted, 2, "an active and a retired key");
}
