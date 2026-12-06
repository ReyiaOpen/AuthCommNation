//! # civic-proof-core
//!
//! Reference implementation of the Civic Proof protocol core ("Authenticated
//! Pseudonymity"): a holder of a nationally issued, privacy-preserving credential can
//! authorize an individual message, and anyone can verify that authorization, without
//! the holder's legal identity being disclosed.
//!
//! The crate is transport-free: it never performs network I/O. Clients (browser
//! extension, CLI, mobile keyboard, Reyia) fetch and publish sealed proofs themselves.
//!
//! * [`canon`] – the `text-v1` canonicalization and message digest.
//! * [`marker`] – the compact `[cp1:DK:…]` text marker.
//! * [`seal`] – lookup identifier and sealing keys derived from the marker secret.
//! * [`credential`] – blind issuance of the holder credential (BBS, BLS12-381).
//! * [`proof`] – message-bound anonymous credential presentations.
//! * [`verify`] – verification results (verified / invalid / expired / revoked /
//!   unavailable / unverified).
//! * [`trust`] – verifier-side trust policy (accepted issuers, keys and claims).
//! * [`renewal`] – monthly renewal that keeps a person to one pseudonym at a time.
//! * [`receipt`] – signed storage receipts, for verifying long after a credential expired.
//!
//! **Status:** research prototype. Not security reviewed. See `spec/` in the repository.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod b64;
pub mod canon;
pub mod claims;
pub mod credential;
pub mod date;
pub mod error;
mod jcs;
pub mod lint;
pub mod marker;
pub mod proof;
pub mod receipt;
pub mod renewal;
pub mod seal;
pub mod similar;
pub mod trust;
pub mod verify;

pub use credential::{Credential, IssuanceRequest, IssuanceResponse, IssuanceState, IssuerSigningKey};
pub use date::Date;
pub use error::Error;
pub use marker::Marker;
pub use proof::{authorize_lasting, authorize_text, create_lasting_proof, create_proof, Authorization, ProofObject, Scope};
pub use receipt::{receipt_date, Receipt, ReceiptSigningKey};
pub use trust::TrustPolicy;
pub use verify::{verify_marked, verify_proof, ProofSource, Status, Verification, VerifyContext};

/// Protocol version implemented by this crate.
pub const PROTOCOL_VERSION: u32 = 1;

/// Fills `buf` with cryptographically secure random bytes.
pub(crate) fn random_bytes(buf: &mut [u8]) -> Result<(), Error> {
    getrandom::fill(buf).map_err(|_| Error::Randomness)
}
