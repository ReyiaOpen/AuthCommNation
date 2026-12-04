//! End-to-end protocol tests: issuance, authorization, verification outcomes.

use civic_proof_core::credential::{begin_issuance, finish_issuance};
use civic_proof_core::marker::{signed_segments, Marker};
use civic_proof_core::trust::{KeyStatus, TrustPolicy, TrustedIssuer};
use civic_proof_core::verify::{Reason, Status};
use civic_proof_core::*;

const ISSUER: &str = "test-issuer.example";
const KID: &str = "k1";

fn d(s: &str) -> Date {
    Date::parse(s).unwrap()
}

fn issuer_key(seed: u8) -> IssuerSigningKey {
    IssuerSigningKey::from_seed(ISSUER, KID, &[seed; 32]).unwrap()
}

fn policy_for(key: &IssuerSigningKey) -> TrustPolicy {
    TrustPolicy {
        version: 1,
        issuers: vec![TrustedIssuer {
            id: ISSUER.into(),
            name: "Test Issuer".into(),
            jurisdiction: "DK".into(),
            demo: true,
            claims: vec![claims::DK_CPR_REGISTERED.into()],
            keys: vec![key.public_key_entry()],
        }],
        resolvers: vec![],
    }
}

fn enroll(key: &IssuerSigningKey, policy: &TrustPolicy) -> Credential {
    let (request, state) = begin_issuance().unwrap();
    let response = key.issue(&request, claims::DK_CPR_REGISTERED, d("2026-12-01"), d("2027-01-31")).unwrap();
    finish_issuance(&state, &response, policy).unwrap()
}

fn setup() -> (IssuerSigningKey, TrustPolicy, Credential) {
    let key = issuer_key(1);
    let policy = policy_for(&key);
    let credential = enroll(&key, &policy);
    (key, policy, credential)
}

fn ctx(today: &str) -> VerifyContext {
    VerifyContext::public_message(d(today))
}

const TEXT: &str = "I think Denmark needs a broader discussion about digital sovereignty.";

#[test]
fn sign_and_verify_roundtrip() {
    let (_, policy, credential) = setup();
    let auth = authorize_text(TEXT, &credential, &policy, d("2026-12-04"), None).unwrap();
    assert_eq!(auth.marker.hint.as_deref(), Some("DK"));

    let v = verify_marked(TEXT, &auth.marker, ProofSource::Sealed(&auth.sealed), &policy, &ctx("2026-12-05"));
    assert_eq!((v.status, v.reason), (Status::Verified, Reason::Ok));
    assert!(v.integrity && v.demo_issuer);
    assert_eq!(v.claim.as_deref(), Some("DK_CPR_REGISTERED"));
    assert_eq!(v.claim_label.as_deref(), Some("Danish civil registration verified"));
    assert_eq!(v.jurisdiction.as_deref(), Some("DK"));
    assert!(v.warnings.is_empty());
}

#[test]
fn published_text_with_marker_verifies_after_platform_reformatting() {
    let (_, policy, credential) = setup();
    let text = "First paragraph,  with   spacing.\n\nSecond paragraph – with “quotes” and æøå 🇩🇰";
    let auth = authorize_text(text, &credential, &policy, d("2026-12-04"), None).unwrap();

    // A platform that trims, converts line endings, collapses blank lines, uses NBSP
    // and decomposes characters must still verify.
    let published = format!(
        "  First paragraph, with spacing.\r\nSecond paragraph\u{00A0}– with “quotes” and æøa\u{030A} 🇩🇰\r\n\r\n{}\nTranslate post",
        auth.marker
    );
    let segments = signed_segments(&published);
    assert_eq!(segments.len(), 1);
    assert_eq!(segments[0].marker, auth.marker);
    let v = verify_marked(
        segments[0].content,
        &segments[0].marker,
        ProofSource::Sealed(&auth.sealed),
        &policy,
        &ctx("2026-12-04"),
    );
    assert_eq!(v.status, Status::Verified, "{v:?}");
}

#[test]
fn altered_text_is_invalid() {
    let (_, policy, credential) = setup();
    let auth = authorize_text(TEXT, &credential, &policy, d("2026-12-04"), None).unwrap();
    for altered in [
        "I think Denmark needs a narrower discussion about digital sovereignty.",
        "I think Denmark needs a broader discussion about digital sovereignty",
        "i think Denmark needs a broader discussion about digital sovereignty.",
        "I think Denmark needs a broader discussion about digital sovereignty. Not!",
        "",
    ] {
        let v = verify_marked(altered, &auth.marker, ProofSource::Sealed(&auth.sealed), &policy, &ctx("2026-12-04"));
        assert_eq!((v.status, v.reason), (Status::Invalid, Reason::ContentMismatch), "{altered:?}");
        // A failed check reports nothing about the genuine proof it was copied from.
        assert!(!v.integrity && !v.demo_issuer);
        assert!(v.claim.is_none() && v.issuer.is_none() && v.issuer_name.is_none() && v.signed_on.is_none());
    }
}

#[test]
fn marker_copied_onto_other_proof_does_not_validate() {
    let (_, policy, credential) = setup();
    let a = authorize_text("Statement A", &credential, &policy, d("2026-12-04"), None).unwrap();
    let b = authorize_text("Statement B", &credential, &policy, d("2026-12-04"), None).unwrap();
    // B's sealed proof cannot be opened with A's marker.
    let v = verify_marked("Statement A", &a.marker, ProofSource::Sealed(&b.sealed), &policy, &ctx("2026-12-04"));
    assert_eq!((v.status, v.reason), (Status::Unavailable, Reason::ProofUnreadable));
    // A's marker on B's text is a content mismatch.
    let v = verify_marked("Statement B", &a.marker, ProofSource::Sealed(&a.sealed), &policy, &ctx("2026-12-04"));
    assert_eq!((v.status, v.reason), (Status::Invalid, Reason::ContentMismatch));
}

#[test]
fn unavailable_and_unverified_are_not_invalid() {
    let (_, policy, _) = setup();
    let marker = Marker::generate(Some("DK")).unwrap();
    let v = verify_marked(TEXT, &marker, ProofSource::NotFound, &policy, &ctx("2026-12-04"));
    assert_eq!((v.status, v.reason), (Status::Unavailable, Reason::ProofNotFound));
    let v = verify_marked(TEXT, &marker, ProofSource::Withdrawn, &policy, &ctx("2026-12-04"));
    assert_eq!((v.status, v.reason), (Status::Unavailable, Reason::ProofWithdrawn));
    let v = verify_marked(TEXT, &marker, ProofSource::Unreachable, &policy, &ctx("2026-12-04"));
    assert_eq!((v.status, v.reason), (Status::Unavailable, Reason::ResolverUnreachable));
    let v = verify_marked(
        TEXT,
        &marker,
        ProofSource::Sealed(b"garbage from a broken resolver, long enough to parse"),
        &policy,
        &ctx("2026-12-04"),
    );
    assert_eq!((v.status, v.reason), (Status::Unavailable, Reason::ProofUnreadable));
    assert_eq!(Verification::unverified().status, Status::Unverified);
}

#[test]
fn every_bound_field_is_bound() {
    let (_, policy, credential) = setup();
    let proof = create_proof(TEXT, &credential, &policy, d("2026-12-04"), None).unwrap();
    assert_eq!(verify_proof(TEXT, &proof, &policy, &ctx("2026-12-04")).status, Status::Verified);

    let tamper = |f: &dyn Fn(&mut ProofObject)| {
        let mut p = proof.clone();
        f(&mut p);
        verify_proof(TEXT, &p, &policy, &ctx("2026-12-04"))
    };
    // Extending validity, changing the date, digest, claim or context breaks the proof.
    for v in [
        tamper(&|p| p.valid_until = d("2029-12-31")),
        tamper(&|p| p.valid_from = d("2026-11-01")),
        tamper(&|p| p.signed_on = d("2026-12-05")),
        tamper(&|p| p.context = Some("reyia:incident:1".into())),
        tamper(&|p| p.digest = b64::encode(canon::digest("another statement"))),
    ] {
        assert_eq!((v.status, v.reason), (Status::Invalid, Reason::BadProof), "{v:?}");
        assert!(v.claim.is_none(), "unverified attributes must not be reported");
    }
    // A claim the issuer is not accredited for is rejected before any cryptography.
    let v = tamper(&|p| p.claim = claims::DK_EID_AUTHENTICATED.into());
    assert_eq!((v.status, v.reason), (Status::Invalid, Reason::ClaimNotAccredited));
    // Unknown claim, version or canonicalization: this client cannot judge.
    for v in [
        tamper(&|p| p.claim = "DK_CITIZEN".into()),
        tamper(&|p| p.v = 2),
        tamper(&|p| p.canon = "text-v2".into()),
    ] {
        assert_eq!((v.status, v.reason), (Status::Unavailable, Reason::Unsupported));
    }
    // Garbage or truncated proofs never panic.
    for bad in [
        "",
        "AAAA",
        &proof.proof[..proof.proof.len() - 4],
        &b64::encode([0xFFu8; proof::PROOF_BYTES]),
        &b64::encode([0u8; proof::PROOF_BYTES]),
    ] {
        let v = tamper(&|p| p.proof = bad.to_string());
        assert_eq!((v.status, v.reason), (Status::Invalid, Reason::BadProof));
    }
    // Unknown JSON fields are rejected at parse time.
    let mut json: serde_json::Value = serde_json::from_str(&proof.to_json()).unwrap();
    json["note"] = "unbound".into();
    assert!(ProofObject::from_json(json.to_string().as_bytes()).is_err());
}

#[test]
fn untrusted_issuer_is_indeterminate() {
    let (_, policy, credential) = setup();
    let proof = create_proof(TEXT, &credential, &policy, d("2026-12-04"), None).unwrap();

    // A verifier that does not know the issuer cannot judge.
    let empty = TrustPolicy {
        version: 1,
        issuers: vec![],
        resolvers: vec![],
    };
    let v = verify_proof(TEXT, &proof, &empty, &ctx("2026-12-04"));
    assert_eq!((v.status, v.reason), (Status::Unavailable, Reason::UnknownIssuer));

    // A different key under the same issuer identifier and kid: the proof is invalid.
    let other = policy_for(&issuer_key(2));
    let v = verify_proof(TEXT, &proof, &other, &ctx("2026-12-04"));
    assert_eq!((v.status, v.reason), (Status::Invalid, Reason::BadProof));

    // A credential from an impostor issuer is refused by the holder at enrollment.
    let (request, state) = begin_issuance().unwrap();
    let response = issuer_key(2)
        .issue(&request, claims::DK_CPR_REGISTERED, d("2026-12-01"), d("2027-01-31"))
        .unwrap();
    assert_eq!(finish_issuance(&state, &response, &policy).unwrap_err(), Error::IssuanceResponse);
}

#[test]
fn expiry_revocation_and_history() {
    let (key, policy, credential) = setup();
    let proof = create_proof(TEXT, &credential, &policy, d("2026-12-04"), None).unwrap();

    // Last day of validity is still valid.
    assert_eq!(verify_proof(TEXT, &proof, &policy, &ctx("2027-01-31")).reason, Reason::Ok);

    // After expiry without evidence of when the proof was made: expired, integrity intact.
    let v = verify_proof(TEXT, &proof, &policy, &ctx("2027-02-01"));
    assert_eq!((v.status, v.reason, v.integrity), (Status::Expired, Reason::CredentialExpired, true));

    // A resolver recorded the proof while the credential was valid: historically verified.
    let mut c = ctx("2027-06-01");
    c.stored_on = Some(d("2026-12-04"));
    let v = verify_proof(TEXT, &proof, &policy, &c);
    assert_eq!((v.status, v.reason), (Status::Verified, Reason::OkHistorical));
    // ... but a proof first stored after expiry is not rescued by a back-dated signing date.
    c.stored_on = Some(d("2027-03-01"));
    assert_eq!(verify_proof(TEXT, &proof, &policy, &c).status, Status::Expired);

    // Revoked issuer key.
    let mut revoked = policy_for(&key);
    revoked.issuers[0].keys[0].status = KeyStatus::Revoked;
    let v = verify_proof(TEXT, &proof, &revoked, &ctx("2026-12-04"));
    assert_eq!((v.status, v.reason), (Status::Revoked, Reason::KeyRevoked));
    assert_eq!(create_proof(TEXT, &credential, &revoked, d("2026-12-04"), None).unwrap_err(), Error::KeyRevoked);

    // A retired key still verifies.
    let mut retired = policy_for(&key);
    retired.issuers[0].keys[0].status = KeyStatus::Retired;
    assert_eq!(verify_proof(TEXT, &proof, &retired, &ctx("2026-12-04")).status, Status::Verified);

    // The holder cannot sign outside the credential's validity.
    for day in ["2026-11-30", "2027-02-01"] {
        assert_eq!(create_proof(TEXT, &credential, &policy, d(day), None).unwrap_err(), Error::CredentialNotValid);
    }
}

#[test]
fn context_binding() {
    let (_, policy, credential) = setup();
    let report = "Flooding on Havnegade, water rising, two cars stuck.";
    let proof = create_proof(report, &credential, &policy, d("2026-12-04"), Some("reyia:incident:8f2c")).unwrap();

    let mut c = ctx("2026-12-04");
    c.expected_context = Some("reyia:incident:8f2c".into());
    assert_eq!(verify_proof(report, &proof, &policy, &c).status, Status::Verified);

    // Replaying the proof in another incident, or as a public post, fails.
    c.expected_context = Some("reyia:incident:0000".into());
    assert_eq!(verify_proof(report, &proof, &policy, &c).reason, Reason::ContextMismatch);
    assert_eq!(verify_proof(report, &proof, &policy, &ctx("2026-12-04")).reason, Reason::ContextMismatch);

    // And a public-message proof is not accepted where a context is required.
    let public = create_proof(report, &credential, &policy, d("2026-12-04"), None).unwrap();
    c.expected_context = Some("reyia:incident:8f2c".into());
    assert_eq!(verify_proof(report, &public, &policy, &c).reason, Reason::ContextMismatch);

    for bad in ["", "line\nbreak", &"x".repeat(300)] {
        assert_eq!(
            create_proof(report, &credential, &policy, d("2026-12-04"), Some(bad)).unwrap_err(),
            Error::Context
        );
    }
}

#[test]
fn proofs_disclose_nothing_identifying_and_are_unlinkable() {
    let (_, policy, credential) = setup();
    let a = create_proof(TEXT, &credential, &policy, d("2026-12-04"), None).unwrap();
    let b = create_proof(TEXT, &credential, &policy, d("2026-12-04"), None).unwrap();
    // Same holder, same text: every public field is identical except the randomized proof.
    assert_ne!(a.proof, b.proof);
    assert_eq!(
        ProofObject {
            proof: String::new(),
            ..a.clone()
        },
        ProofObject {
            proof: String::new(),
            ..b.clone()
        }
    );

    // Two different holders enrolled in the same period produce proofs with identical
    // public attributes: nothing in the proof object tells them apart.
    let key = issuer_key(1);
    let other_holder = enroll(&key, &policy);
    let c = create_proof(TEXT, &other_holder, &policy, d("2026-12-04"), None).unwrap();
    assert_eq!(
        ProofObject {
            proof: String::new(),
            ..a.clone()
        },
        ProofObject { proof: String::new(), ..c }
    );

    // The public proof contains only the documented fields; none of the wallet secrets.
    let wallet: serde_json::Value = serde_json::to_value(&credential).unwrap();
    let json = a.to_json();
    for secret in ["signature", "holder_secret", "prover_blind"] {
        let value = wallet[secret].as_str().unwrap();
        assert!(!json.contains(value), "{secret} leaked");
    }
    let mut keys: Vec<String> = serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(&json)
        .unwrap()
        .keys()
        .cloned()
        .collect();
    keys.sort();
    assert_eq!(
        keys,
        [
            "canon",
            "claim",
            "digest",
            "issuer",
            "kid",
            "proof",
            "signed_on",
            "v",
            "valid_from",
            "valid_until"
        ]
    );
}

#[test]
fn signing_input_validation() {
    let (_, policy, credential) = setup();
    assert_eq!(
        authorize_text("  \n\t ", &credential, &policy, d("2026-12-04"), None).unwrap_err(),
        Error::EmptyMessage
    );
    let long = "a".repeat(canon::MAX_TEXT_BYTES + 1);
    assert_eq!(
        authorize_text(&long, &credential, &policy, d("2026-12-04"), None).unwrap_err(),
        Error::MessageTooLong
    );
    let with_marker = format!("quote {} and more", Marker::generate(None).unwrap());
    assert_eq!(
        authorize_text(&with_marker, &credential, &policy, d("2026-12-04"), None).unwrap_err(),
        Error::ContainsMarker
    );
}

#[test]
fn quoting_a_signed_statement_and_signing_a_reply() {
    let (_, policy, credential) = setup();
    let original = authorize_text("Original statement.", &credential, &policy, d("2026-12-04"), None).unwrap();
    let quoted = format!("Original statement. {}\n", original.marker);
    let draft = format!("{quoted}My reply to it.");
    let reply = authorize_text(marker::unsigned_tail(&draft), &credential, &policy, d("2026-12-04"), None).unwrap();
    let published = format!("{quoted}My reply to it. {}", reply.marker);

    let segments = signed_segments(&published);
    assert_eq!(segments.len(), 2);
    let sealed = [&original.sealed, &reply.sealed];
    for (segment, sealed) in segments.iter().zip(sealed) {
        let v = verify_marked(segment.content, &segment.marker, ProofSource::Sealed(sealed), &policy, &ctx("2026-12-04"));
        assert_eq!(v.status, Status::Verified, "{segment:?}");
    }
}

#[test]
fn issuer_rejects_malformed_requests() {
    let key = issuer_key(1);
    let (request, _) = begin_issuance().unwrap();
    let issue = |commitment: String, claim: &str| key.issue(&IssuanceRequest { commitment }, claim, d("2026-12-01"), d("2027-01-31"));
    assert!(issue(request.commitment.clone(), claims::DK_CPR_REGISTERED).is_ok());
    assert!(issue(request.commitment.clone(), "DK_CITIZEN").is_err());
    assert!(issue(String::new(), claims::DK_CPR_REGISTERED).is_err());
    assert!(issue(b64::encode([0u8; 144]), claims::DK_CPR_REGISTERED).is_err());
    assert!(issue(b64::encode([0u8; 176]), claims::DK_CPR_REGISTERED).is_err());
    // A commitment with a corrupted proof of correctness.
    let mut bytes = b64::decode(&request.commitment).unwrap();
    bytes[100] ^= 1;
    assert!(issue(b64::encode(bytes), claims::DK_CPR_REGISTERED).is_err());
    assert!(key.issue(&request, claims::DK_CPR_REGISTERED, d("2027-01-31"), d("2026-12-01")).is_err());
}

#[test]
fn hint_mismatch_is_only_a_warning() {
    let (_, policy, credential) = setup();
    let auth = authorize_text(TEXT, &credential, &policy, d("2026-12-04"), None).unwrap();
    let relabelled = Marker {
        hint: Some("SE".into()),
        secret: auth.marker.secret,
    };
    let v = verify_marked(TEXT, &relabelled, ProofSource::Sealed(&auth.sealed), &policy, &ctx("2026-12-04"));
    assert_eq!(v.status, Status::Verified);
    assert_eq!(v.jurisdiction.as_deref(), Some("DK"));
    assert_eq!(v.warnings.len(), 1);
}
