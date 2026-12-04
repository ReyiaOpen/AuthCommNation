//! Unpadded base64url helpers (RFC 4648 §5). Non-canonical encodings are rejected.

use crate::Error;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;

/// Encodes bytes as unpadded base64url.
pub fn encode(bytes: impl AsRef<[u8]>) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

/// Decodes unpadded base64url. Padding, whitespace and non-canonical trailing bits are
/// rejected.
pub fn decode(s: &str) -> Result<Vec<u8>, Error> {
    URL_SAFE_NO_PAD.decode(s).map_err(|_| Error::Base64)
}

/// Decodes unpadded base64url into a fixed-size array.
pub fn decode_array<const N: usize>(s: &str) -> Result<[u8; N], Error> {
    decode(s)?.try_into().map_err(|_| Error::Base64)
}
