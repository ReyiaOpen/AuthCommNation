//! End-to-end protocol tests: issuance, authorization, verification outcomes.

use civic_proof_core::credential::{begin_issuance, begin_renewal, finish_issuance};
use civic_proof_core::marker::{signed_segments, Marker};
use civic_proof_core::renewal::{create_renewal_proof, renewal_context, verify_renewal_proof};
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
        receipt_keys: vec![],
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
        receipt_keys: vec![],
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
    let blank = |p: &ProofObject| ProofObject {
        proof: String::new(),
        nym: String::new(),
        ..p.clone()
    };
    let a = create_proof(TEXT, &credential, &policy, d("2026-12-04"), None).unwrap();
    let b = create_proof(TEXT, &credential, &policy, d("2026-12-04"), None).unwrap();
    // Same holder, same text, same day: the proofs are freshly randomized, and every
    // other public field is identical.
    assert_ne!(a.proof, b.proof);
    assert_eq!(blank(&a), blank(&b));

    // Two different holders enrolled in the same period produce proofs whose public
    // attributes are identical apart from the day tag.
    let key = issuer_key(1);
    let other_holder = enroll(&key, &policy);
    let c = create_proof(TEXT, &other_holder, &policy, d("2026-12-04"), None).unwrap();
    assert_eq!(blank(&a), blank(&c));

    // The public proof contains only the documented fields; none of the wallet secrets.
    let wallet: serde_json::Value = serde_json::to_value(&credential).unwrap();
    let json = a.to_json();
    for secret in ["signature", "nym_secret", "prover_blind"] {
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
            "nym",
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

#[test]
fn the_day_tag_links_one_pseudonym_within_one_day_and_nothing_else() {
    let (key, policy, credential) = setup();
    let tag = |text: &str, credential: &Credential, day: &str| create_proof(text, credential, &policy, d(day), None).unwrap().nym;

    // One pseudonym, one day: the same tag whatever is signed. This is what lets a
    // platform count a pseudonym's messages in a day.
    let today = tag(TEXT, &credential, "2026-12-04");
    assert_eq!(today, tag("Something else entirely.", &credential, "2026-12-04"));
    assert_eq!(b64::decode(&today).unwrap().len(), 48);

    // Another day: an unrelated tag, so days cannot be linked to each other.
    let tomorrow = tag(TEXT, &credential, "2026-12-05");
    assert_ne!(today, tomorrow);
    assert_eq!(tomorrow, tag(TEXT, &credential, "2026-12-05"));

    // Another credential is another pseudonym, even for the same person at the same
    // issuer: holder and issuer both contribute fresh randomness to its secret.
    let second = enroll(&key, &policy);
    assert_ne!(today, tag(TEXT, &second, "2026-12-04"));

    // A proof bound to an application context is tagged inside that context: a
    // witness's report cannot be linked to their public messages of the same day,
    // nor to their reports in another incident, but repeats within one incident can.
    let in_context = |context: &str| create_proof(TEXT, &credential, &policy, d("2026-12-04"), Some(context)).unwrap().nym;
    let incident = in_context("reyia:incident:2026-000123");
    assert_ne!(incident, today);
    assert_ne!(incident, in_context("reyia:incident:2026-000999"));
    assert_eq!(incident, in_context("reyia:incident:2026-000123"));

    // A verifier reports the tag only for a proof that covers the content.
    let auth = authorize_text(TEXT, &credential, &policy, d("2026-12-04"), None).unwrap();
    let v = verify_marked(TEXT, &auth.marker, ProofSource::Sealed(&auth.sealed), &policy, &ctx("2026-12-04"));
    assert_eq!(v.pseudonym.as_deref(), Some(today.as_str()));
    let altered = verify_marked("Altered.", &auth.marker, ProofSource::Sealed(&auth.sealed), &policy, &ctx("2026-12-04"));
    assert_eq!(altered.pseudonym, None);
}

#[test]
fn a_tag_cannot_be_swapped_forged_or_moved_to_another_day() {
    let (key, policy, credential) = setup();
    let other = enroll(&key, &policy);
    let proof = create_proof(TEXT, &credential, &policy, d("2026-12-04"), None).unwrap();
    let verdict = |p: &ProofObject, today: &str| {
        let v = verify_proof(TEXT, p, &policy, &ctx(today));
        (v.status, v.reason, v.pseudonym)
    };
    assert_eq!(verdict(&proof, "2026-12-04"), (Status::Verified, Reason::Ok, Some(proof.nym.clone())));

    // Someone else's genuine tag for the same day.
    let borrowed = create_proof(TEXT, &other, &policy, d("2026-12-04"), None).unwrap().nym;
    // The signer's own genuine tag for another day (to dodge a daily count).
    let own_other_day = create_proof(TEXT, &credential, &policy, d("2026-12-05"), None).unwrap().nym;
    for nym in [
        borrowed,
        own_other_day,
        String::new(),
        "AAAA".into(),
        b64::encode([0u8; 48]),
        b64::encode([0xffu8; 48]),
    ] {
        let forged = ProofObject { nym, ..proof.clone() };
        assert_eq!(verdict(&forged, "2026-12-04"), (Status::Invalid, Reason::BadProof, None), "{}", forged.nym);
    }
    // Moving the stated day moves the tag's scope, which the proof does not cover.
    let redated = ProofObject {
        signed_on: d("2026-12-05"),
        ..proof.clone()
    };
    assert_eq!(verdict(&redated, "2026-12-05"), (Status::Invalid, Reason::BadProof, None));
}

/// Issues the next month's credential the way the issuer does at renewal.
fn renew(key: &IssuerSigningKey, policy: &TrustPolicy, current: &Credential, entropy: &str, keep_pseudonym: bool, month: (&str, &str)) -> Credential {
    let (request, state) = if keep_pseudonym {
        begin_renewal(current).unwrap()
    } else {
        begin_issuance().unwrap()
    };
    let response = key.reissue(&request, claims::DK_CPR_REGISTERED, d(month.0), d(month.1), entropy).unwrap();
    finish_issuance(&state, &response, policy).unwrap()
}

#[test]
fn a_renewed_credential_carries_the_same_pseudonym_into_the_next_month() {
    let key = issuer_key(1);
    let policy = policy_for(&key);
    let (request, state) = begin_issuance().unwrap();
    let first_response = key.issue(&request, claims::DK_CPR_REGISTERED, d("2026-12-01"), d("2026-12-31")).unwrap();
    let december = finish_issuance(&state, &first_response, &policy).unwrap();
    let january = renew(&key, &policy, &december, &first_response.nym_entropy, true, ("2027-01-01", "2027-01-31"));

    // Months do not overlap: each credential signs only inside its own month.
    assert_eq!(
        create_proof(TEXT, &december, &policy, d("2027-01-01"), None).unwrap_err(),
        Error::CredentialNotValid
    );
    assert_eq!(
        create_proof(TEXT, &january, &policy, d("2026-12-31"), None).unwrap_err(),
        Error::CredentialNotValid
    );

    // The same pseudonym: its lasting tag on a platform is the same in both months.
    let lasting = |credential: &Credential, day: &str, context: &str| create_lasting_proof(TEXT, credential, &policy, d(day), context).unwrap().nym;
    let profile = lasting(&december, "2026-12-04", "dating.example");
    assert_eq!(profile, lasting(&december, "2026-12-20", "dating.example"));
    assert_eq!(profile, lasting(&january, "2027-01-15", "dating.example"));
    // On another platform it is someone else entirely, and day tags are unrelated to both.
    assert_ne!(profile, lasting(&december, "2026-12-04", "reviews.example/product/17"));
    assert_ne!(
        profile,
        create_proof(TEXT, &december, &policy, d("2026-12-04"), Some("dating.example")).unwrap().nym
    );

    // A verifier that expects the platform's context sees the lasting tag and its scope.
    let proof = create_lasting_proof(TEXT, &january, &policy, d("2027-01-15"), "dating.example").unwrap();
    let expecting = |context: Option<&str>| VerifyContext {
        today: d("2027-01-15"),
        stored_on: None,
        expected_context: context.map(str::to_owned),
    };
    let v = verify_proof(TEXT, &proof, &policy, &expecting(Some("dating.example")));
    assert_eq!(
        (v.status, v.pseudonym, v.pseudonym_scope),
        (Status::Verified, Some(profile), Some(Scope::Context))
    );
    assert_eq!(verify_proof(TEXT, &proof, &policy, &expecting(None)).reason, Reason::ContextMismatch);
    // The scope is part of what is signed: a lasting tag cannot be passed off as a day tag.
    let relabelled = ProofObject {
        scope: Scope::Day,
        ..proof.clone()
    };
    assert_eq!(
        verify_proof(TEXT, &relabelled, &policy, &expecting(Some("dating.example"))).reason,
        Reason::BadProof
    );
    assert_eq!(create_lasting_proof(TEXT, &january, &policy, d("2027-01-15"), "").unwrap_err(), Error::Context);

    // A wallet that commits to a new secret at renewal gets a new pseudonym.
    let swapped = renew(&key, &policy, &december, &first_response.nym_entropy, false, ("2027-01-01", "2027-01-31"));
    assert_ne!(
        lasting(&swapped, "2027-01-15", "dating.example"),
        lasting(&january, "2027-01-15", "dating.example")
    );
}

#[test]
fn the_issuer_sees_at_renewal_whether_the_pseudonym_is_still_the_same() {
    let key = issuer_key(1);
    let policy = policy_for(&key);
    let (request, state) = begin_issuance().unwrap();
    let response = key.issue(&request, claims::DK_CPR_REGISTERED, d("2026-12-01"), d("2026-12-31")).unwrap();
    let december = finish_issuance(&state, &response, &policy).unwrap();
    let january = renew(&key, &policy, &december, &response.nym_entropy, true, ("2027-01-01", "2027-01-31"));
    let swapped = renew(&key, &policy, &january, &response.nym_entropy, false, ("2027-02-01", "2027-02-28"));

    let evidence = |credential: &Credential, challenge: &str| {
        verify_renewal_proof(challenge, &create_renewal_proof(challenge, credential, &policy).unwrap(), &key).unwrap()
    };
    let first = evidence(&december, "challenge-1");
    assert_eq!((first.valid_from, first.claim.as_str()), (d("2026-12-01"), "DK_CPR_REGISTERED"));
    // Same pseudonym, same tag toward the issuer, month after month and challenge after challenge.
    assert_eq!(first.tag, evidence(&january, "challenge-2").tag);
    // A changed pseudonym shows.
    assert_ne!(first.tag, evidence(&swapped, "challenge-3").tag);
    // The tag is the issuer's alone: no tag the pseudonym shows in public matches it.
    assert_ne!(first.tag, create_proof(TEXT, &december, &policy, d("2026-12-04"), None).unwrap().nym);
    assert_ne!(
        first.tag,
        create_lasting_proof(TEXT, &december, &policy, d("2026-12-04"), "dating.example").unwrap().nym
    );

    // A renewal proof answers one challenge, for one issuer, and nothing else passes for one.
    let proof = create_renewal_proof("challenge-1", &december, &policy).unwrap();
    assert_eq!(verify_renewal_proof("challenge-2", &proof, &key).unwrap_err(), Error::RenewalProof);
    assert_eq!(verify_renewal_proof("challenge-1", &proof, &issuer_key(2)).unwrap_err(), Error::RenewalProof);
    let public = create_proof("challenge-1", &december, &policy, d("2026-12-04"), None).unwrap();
    assert_eq!(verify_renewal_proof("challenge-1", &public, &key).unwrap_err(), Error::RenewalProof);
    // Nor can a renewal proof be shown anywhere as a message.
    assert_eq!(verify_proof("challenge-1", &proof, &policy, &ctx("2026-12-04")).reason, Reason::ContextMismatch);

    // The context of renewal proofs is reserved. A platform that asked a wallet to sign
    // under it would be shown the tag the issuer sees, and the issuer knows whose it is.
    let reserved = renewal_context(ISSUER);
    let day = d("2026-12-04");
    assert_eq!(create_proof(TEXT, &december, &policy, day, Some(&reserved)).unwrap_err(), Error::Context);
    assert_eq!(create_lasting_proof(TEXT, &december, &policy, day, &reserved).unwrap_err(), Error::Context);
    assert_eq!(authorize_text(TEXT, &december, &policy, day, Some(&reserved)).unwrap_err(), Error::Context);
    assert_eq!(
        authorize_lasting(TEXT, &december, &policy, day, "civic-proof/anything").unwrap_err(),
        Error::Context
    );
}

#[test]
fn what_verified_once_still_verifies_ten_years_later() {
    let (key, policy, credential) = setup();
    let auth = authorize_text(TEXT, &credential, &policy, d("2026-12-04"), None).unwrap();
    let resolver = ReceiptSigningKey::from_seed("resolver-2026", &[9u8; 32]).unwrap();
    let receipt = resolver.sign(&auth.lookup_id, &auth.sealed, d("2026-12-04"));

    // Ten years on: the issuer and the resolver have long moved to new keys, and the
    // old ones are kept in the policy as retired.
    let mut later = policy_for(&key);
    later.issuers[0].keys[0].status = KeyStatus::Retired;
    later.receipt_keys = vec![civic_proof_core::trust::ReceiptKey {
        status: KeyStatus::Retired,
        ..resolver.public_key_entry()
    }];
    let verify = |policy: &TrustPolicy, stored_on: Option<Date>| {
        let v = verify_marked(
            TEXT,
            &auth.marker,
            ProofSource::Sealed(&auth.sealed),
            policy,
            &VerifyContext {
                today: d("2036-12-04"),
                stored_on,
                expected_context: None,
            },
        );
        (v.status, v.reason)
    };
    let stored_on = receipt_date(&receipt, &auth.lookup_id, &auth.sealed, &later);
    assert_eq!(stored_on, Some(d("2026-12-04")));
    assert_eq!(verify(&later, stored_on), (Status::Verified, Reason::OkHistorical));
    // Without evidence of when the proof existed, an old proof is only "expired".
    assert_eq!(verify(&later, None), (Status::Expired, Reason::CredentialExpired));
    // A receipt for a day after the credential ran out is no evidence either.
    assert_eq!(verify(&later, Some(d("2027-02-10"))), (Status::Expired, Reason::CredentialExpired));

    // The issuer key is compromised in 2030 and revoked. Proofs shown to predate the
    // revocation stand; everything else under that key falls.
    later.issuers[0].keys[0].status = KeyStatus::Revoked;
    later.issuers[0].keys[0].revoked_on = Some(d("2030-06-01"));
    assert_eq!(verify(&later, stored_on), (Status::Verified, Reason::OkHistorical));
    assert_eq!(verify(&later, None), (Status::Revoked, Reason::KeyRevoked));
    assert_eq!(verify(&later, Some(d("2030-06-01"))), (Status::Revoked, Reason::KeyRevoked));
    later.issuers[0].keys[0].revoked_on = None;
    assert_eq!(
        verify(&later, stored_on),
        (Status::Revoked, Reason::KeyRevoked),
        "revoked with no date: nothing is known to predate it"
    );
}
