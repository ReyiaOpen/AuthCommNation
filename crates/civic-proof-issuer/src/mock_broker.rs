//! MOCK identity broker.
//!
//! Stands in for an authorized MitID broker during prototyping. It is not connected
//! to MitID, authenticates nobody, and only knows the fictional test identities below.
//! What it hands to the issuer mirrors what a real broker integration is expected to
//! provide: a pairwise subject identifier, an assurance level and a boolean "has CPR"
//! attribute. A CPR number never reaches the issuer.

/// Assurance level reported by the broker (eIDAS-style).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Assurance {
    Low,
    Substantial,
    High,
}

impl Assurance {
    pub fn label(self) -> &'static str {
        match self {
            Assurance::Low => "low",
            Assurance::Substantial => "substantial",
            Assurance::High => "high",
        }
    }
}

/// What the broker asserts about an authenticated person.
#[derive(Clone, Copy, Debug)]
pub struct BrokerAssertion {
    /// Pairwise pseudonymous subject identifier for this issuer.
    pub subject: &'static str,
    /// Assurance level of the authentication.
    pub assurance: Assurance,
    /// Whether the person has a registered CPR number (cf. Signicat `mitidHasCpr`).
    pub has_cpr: bool,
}

/// A fictional test identity.
#[derive(Clone, Copy, Debug)]
pub struct TestIdentity {
    pub id: &'static str,
    pub display_name: &'static str,
    pub note: &'static str,
    pub assertion: BrokerAssertion,
}

pub const TEST_IDENTITIES: &[TestIdentity] = &[
    TestIdentity {
        id: "anna",
        display_name: "Anna Testesen",
        note: "Has a CPR number · assurance: substantial",
        assertion: BrokerAssertion {
            subject: "mock-sub-7d0c1f3e-anna",
            assurance: Assurance::Substantial,
            has_cpr: true,
        },
    },
    TestIdentity {
        id: "dana",
        display_name: "Dana Prøvegaard",
        note: "Has a CPR number · assurance: high",
        assertion: BrokerAssertion {
            subject: "mock-sub-2b9a6c41-dana",
            assurance: Assurance::High,
            has_cpr: true,
        },
    },
    TestIdentity {
        id: "erik",
        display_name: "Erik Mønstermand",
        note: "Has a CPR number · assurance: substantial",
        assertion: BrokerAssertion {
            subject: "mock-sub-9a4e02d7-erik",
            assurance: Assurance::Substantial,
            has_cpr: true,
        },
    },
    TestIdentity {
        id: "bo",
        display_name: "Bo Eksempel",
        note: "Has a CPR number · assurance: low (too low: issuance is refused)",
        assertion: BrokerAssertion {
            subject: "mock-sub-51e7d2aa-bo",
            assurance: Assurance::Low,
            has_cpr: true,
        },
    },
    TestIdentity {
        id: "chris",
        display_name: "Chris Udenlandsk",
        note: "No CPR number · assurance: substantial (not eligible: issuance is refused)",
        assertion: BrokerAssertion {
            subject: "mock-sub-c03f88b5-chris",
            assurance: Assurance::Substantial,
            has_cpr: false,
        },
    },
];

pub fn find(id: &str) -> Option<&'static TestIdentity> {
    TEST_IDENTITIES.iter().find(|i| i.id == id)
}
