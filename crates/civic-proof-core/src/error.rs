//! Error type shared by the crate.

use thiserror::Error as ThisError;

/// Errors returned by signing-side and parsing operations.
///
/// Verification never returns an error: every outcome, including malformed input, is
/// mapped to a [`Verification`](crate::verify::Verification) so that clients cannot
/// accidentally present a failure as success.
#[derive(Debug, ThisError, Clone, PartialEq, Eq)]
pub enum Error {
    /// The operating system random number generator failed.
    #[error("secure random number generator unavailable")]
    Randomness,
    /// A value was not valid unpadded base64url.
    #[error("invalid base64url value")]
    Base64,
    /// A date was not a valid `YYYY-MM-DD` calendar date.
    #[error("invalid date (expected YYYY-MM-DD)")]
    Date,
    /// A string was not a well-formed marker.
    #[error("not a well-formed proof marker")]
    Marker,
    /// The message has no content once canonicalized.
    #[error("the message is empty")]
    EmptyMessage,
    /// The message exceeds [`MAX_TEXT_BYTES`](crate::canon::MAX_TEXT_BYTES).
    #[error("the message is too long to sign")]
    MessageTooLong,
    /// The text to sign already contains a proof marker.
    #[error("the text already contains a proof marker; sign only the text after it")]
    ContainsMarker,
    /// The credential's issuer or key is not part of the trust policy.
    #[error("the credential issuer is not in the trust policy")]
    UnknownIssuer,
    /// The claim is not one the issuer is accredited for.
    #[error("the issuer is not accredited for this claim")]
    ClaimNotAccredited,
    /// The credential is not valid on the signing date.
    #[error("the credential is not valid on the signing date")]
    CredentialNotValid,
    /// The issuer key has been revoked in the trust policy.
    #[error("the issuer key has been revoked")]
    KeyRevoked,
    /// A cryptographic value could not be parsed or failed validation.
    #[error("cryptographic operation failed: {0}")]
    Crypto(String),
    /// The issuance request was malformed.
    #[error("malformed issuance request")]
    IssuanceRequest,
    /// The issuer's response did not verify.
    #[error("the issuer's response did not verify")]
    IssuanceResponse,
    /// A sealed proof could not be opened with the marker secret.
    #[error("sealed proof could not be opened")]
    Seal,
    /// A JSON document was malformed.
    #[error("malformed JSON: {0}")]
    Json(String),
    /// A renewal proof did not verify against the issuer's challenge and key.
    #[error("the renewal proof did not verify")]
    RenewalProof,
    /// An optional context string was not acceptable.
    #[error("invalid context value")]
    Context,
}

impl From<zkryptium::errors::Error> for Error {
    fn from(e: zkryptium::errors::Error) -> Self {
        Error::Crypto(e.to_string())
    }
}

impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Error::Json(e.to_string())
    }
}
