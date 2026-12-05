//! A stand-in issuer for the tests of the generated Kotlin and Swift bindings
//! (`scripts/test-mobile-bindings.sh`). It is not part of any app.
//!
//! Reads an issuance request as JSON on standard input, as a phone app would send
//! it to the issuer, and prints `{ "response": …, "policy": … }`: the issuer's
//! answer, and a trust policy that accepts this issuer. The key is a fixed test
//! key, and the credential is valid for December 2026.

use std::io::Read;

use civic_proof_core::trust::TrustedIssuer;
use civic_proof_core::{claims, Date, IssuanceRequest, IssuerSigningKey, TrustPolicy};

fn main() {
    let mut input = String::new();
    std::io::stdin().read_to_string(&mut input).expect("a request on standard input");
    let request: IssuanceRequest = serde_json::from_str(&input).expect("an issuance request as JSON");

    let key = IssuerSigningKey::from_seed("issuer.example", "k1", &[7u8; 32]).expect("a test key");
    let policy = TrustPolicy {
        version: 1,
        issuers: vec![TrustedIssuer {
            id: "issuer.example".into(),
            name: "Test issuer".into(),
            jurisdiction: "DK".into(),
            demo: true,
            claims: vec![claims::DK_CPR_REGISTERED.into()],
            keys: vec![key.public_key_entry()],
        }],
        resolvers: vec![],
        receipt_keys: vec![],
    };
    let from = Date::parse("2026-12-01").expect("a date");
    let until = Date::parse("2026-12-31").expect("a date");
    let response = key.issue(&request, claims::DK_CPR_REGISTERED, from, until).expect("a credential");
    println!("{}", serde_json::json!({ "response": response, "policy": policy }));
}
