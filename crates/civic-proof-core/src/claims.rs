//! Claim semantics.
//!
//! A claim identifier names exactly one attestation. Clients must present the label
//! defined here and must not paraphrase it into something stronger: MitID
//! authentication and CPR registration are not equivalent to citizenship or current
//! residence.

use serde::Serialize;

/// Static description of a claim type.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
pub struct ClaimInfo {
    /// Stable identifier carried in credentials and proofs.
    pub id: &'static str,
    /// ISO 3166-1 alpha-2 jurisdiction whose trust framework defines the claim.
    pub jurisdiction: &'static str,
    /// Short label for badges.
    pub label: &'static str,
    /// What an accredited issuer attests.
    pub meaning: &'static str,
    /// What the claim explicitly does not establish.
    pub not_implied: &'static str,
}

/// A recognized Danish eID authentication succeeded at the issuer's stated assurance level.
pub const DK_EID_AUTHENTICATED: &str = "DK_EID_AUTHENTICATED";
/// An authorized identity source attested that the person has a CPR number.
pub const DK_CPR_REGISTERED: &str = "DK_CPR_REGISTERED";

const REGISTRY: &[ClaimInfo] = &[
    ClaimInfo {
        id: DK_CPR_REGISTERED,
        jurisdiction: "DK",
        label: "Danish civil registration verified",
        meaning: "An authorized identity source attested that the credential holder has a Danish CPR number.",
        not_implied: "Does not establish Danish citizenship, current residence in Denmark, or who the holder is.",
    },
    ClaimInfo {
        id: DK_EID_AUTHENTICATED,
        jurisdiction: "DK",
        label: "Danish eID authenticated",
        meaning: "The credential holder authenticated with a recognized Danish eID at the issuer's stated assurance level.",
        not_implied: "Does not establish civil registration, citizenship, residence, or who the holder is.",
    },
];

/// Looks up a claim definition.
pub fn claim_info(id: &str) -> Option<&'static ClaimInfo> {
    REGISTRY.iter().find(|c| c.id == id)
}

/// All claim definitions known to this implementation.
pub fn all_claims() -> &'static [ClaimInfo] {
    REGISTRY
}
