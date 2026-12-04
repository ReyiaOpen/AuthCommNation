//! The compact text marker that travels with a signed message.
//!
//! ```text
//! [cp1:DK:7kF9mX2pQ8vL4sT6zR2AQA]
//! ```
//!
//! * `cp1` – marker format version 1.
//! * `DK` – optional ISO 3166-1 alpha-2 jurisdiction *hint*. It is a presentation and
//!   routing hint only and is never trusted: the jurisdiction shown to a reader always
//!   comes from the verified proof.
//! * 22 unpadded base64url characters – a random 128-bit *reference secret*. It is not
//!   a signature. The proof lookup identifier and the key that seals the proof at the
//!   resolver are both derived from it (see [`seal`](crate::seal)).
//!
//! A marker authenticates the text that precedes it, back to the previous marker or
//! the start of the message. Text after the last marker is not authenticated.

use crate::{b64, Error};
use std::fmt;

/// Length in bytes of the reference secret.
pub const SECRET_LEN: usize = 16;
const SECRET_CHARS: usize = 22;
const OPEN: &str = "[cp1:";

/// A parsed marker.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Marker {
    /// Optional, untrusted jurisdiction hint (two upper-case ASCII letters).
    pub hint: Option<String>,
    /// The 128-bit reference secret.
    pub secret: [u8; SECRET_LEN],
}

fn valid_hint(h: &str) -> bool {
    h.len() == 2 && h.bytes().all(|b| b.is_ascii_uppercase())
}

impl Marker {
    /// Generates a fresh marker with a random reference secret.
    ///
    /// The secret is resampled until its encoding is purely alphanumeric. This costs
    /// about one bit of entropy (≈127 bits remain) and keeps the marker free of `-`
    /// and `_`, which some platforms treat as formatting or word boundaries.
    pub fn generate(hint: Option<&str>) -> Result<Self, Error> {
        if let Some(h) = hint {
            if !valid_hint(h) {
                return Err(Error::Marker);
            }
        }
        loop {
            let mut secret = [0u8; SECRET_LEN];
            crate::random_bytes(&mut secret)?;
            if b64::encode(secret).bytes().all(|b| b.is_ascii_alphanumeric()) {
                return Ok(Self {
                    hint: hint.map(str::to_owned),
                    secret,
                });
            }
        }
    }

    /// Parses a string that consists of exactly one marker.
    pub fn parse(s: &str) -> Result<Self, Error> {
        match parse_at(s) {
            Some((marker, len)) if len == s.len() => Ok(marker),
            _ => Err(Error::Marker),
        }
    }
}

impl fmt::Display for Marker {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(OPEN)?;
        if let Some(h) = &self.hint {
            write!(f, "{h}:")?;
        }
        write!(f, "{}]", b64::encode(self.secret))
    }
}

/// Tries to parse a marker at the start of `s`; returns it with its byte length.
fn parse_at(s: &str) -> Option<(Marker, usize)> {
    let rest = s.strip_prefix(OPEN)?;
    let bytes = rest.as_bytes();
    let (hint, body_start) = if bytes.len() > 2 && bytes[2] == b':' && valid_hint(rest.get(..2)?) {
        (Some(rest[..2].to_owned()), 3)
    } else {
        (None, 0)
    };
    let body = rest.get(body_start..body_start + SECRET_CHARS)?;
    if rest.as_bytes().get(body_start + SECRET_CHARS) != Some(&b']') {
        return None;
    }
    let secret = b64::decode_array::<SECRET_LEN>(body).ok()?;
    Some((Marker { hint, secret }, OPEN.len() + body_start + SECRET_CHARS + 1))
}

/// A marker located inside a longer text.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FoundMarker {
    /// The parsed marker.
    pub marker: Marker,
    /// Byte offset of the opening `[`.
    pub start: usize,
    /// Byte offset just past the closing `]`.
    pub end: usize,
}

/// Finds every well-formed marker in `text`, in order.
pub fn find_markers(text: &str) -> Vec<FoundMarker> {
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(pos) = text[from..].find(OPEN) {
        let start = from + pos;
        match parse_at(&text[start..]) {
            Some((marker, len)) => {
                found.push(FoundMarker {
                    marker,
                    start,
                    end: start + len,
                });
                from = start + len;
            }
            None => from = start + OPEN.len(),
        }
    }
    found
}

/// A marker together with the raw (not yet canonicalized) text it authenticates.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SignedSegment<'a> {
    /// The marker.
    pub marker: Marker,
    /// The text between the previous marker (or the start) and this marker.
    pub content: &'a str,
}

/// Splits `text` into the segments authenticated by each marker it contains.
pub fn signed_segments(text: &str) -> Vec<SignedSegment<'_>> {
    let mut segments = Vec::new();
    let mut prev_end = 0;
    for found in find_markers(text) {
        segments.push(SignedSegment {
            marker: found.marker,
            content: &text[prev_end..found.start],
        });
        prev_end = found.end;
    }
    segments
}

/// The text after the last marker: the part a new signature would cover.
pub fn unsigned_tail(text: &str) -> &str {
    match find_markers(text).last() {
        Some(last) => &text[last.end..],
        None => text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "[cp1:DK:7kF9mX2pQ8vL4sT6zR2AQA]";

    #[test]
    fn roundtrip() {
        let m = Marker::parse(SAMPLE).unwrap();
        assert_eq!(m.hint.as_deref(), Some("DK"));
        assert_eq!(m.to_string(), SAMPLE);
        let bare = Marker { hint: None, secret: m.secret };
        assert_eq!(bare.to_string(), "[cp1:7kF9mX2pQ8vL4sT6zR2AQA]");
        assert_eq!(Marker::parse(&bare.to_string()).unwrap(), bare);
    }

    #[test]
    fn generated_markers_are_alphanumeric_and_unique() {
        let a = Marker::generate(Some("DK")).unwrap();
        let b = Marker::generate(Some("DK")).unwrap();
        assert_ne!(a.secret, b.secret);
        let s = a.to_string();
        assert_eq!(s.len(), SAMPLE.len());
        assert!(s[8..30].bytes().all(|c| c.is_ascii_alphanumeric()));
        assert_eq!(Marker::parse(&s).unwrap(), a);
        assert!(Marker::generate(Some("dk")).is_err());
    }

    #[test]
    fn rejects_malformed() {
        for bad in [
            "",
            "cp1:DK:7kF9mX2pQ8vL4sT6zR2AQA",
            "[cp1:DK:7kF9mX2pQ8vL4sT6zR2AQ]",   // too short
            "[cp1:DK:7kF9mX2pQ8vL4sT6zR2AQAA]", // too long
            "[cp1:DK:7kF9mX2pQ8vL4sT6zR2AQB]",  // non-canonical trailing bits
            "[cp1:dk:7kF9mX2pQ8vL4sT6zR2AQA]",  // lower-case hint
            "[cp1:DNK:7kF9mX2pQ8vL4sT6zR2AQA]", // three-letter hint
            "[cp2:DK:7kF9mX2pQ8vL4sT6zR2AQA]",  // unknown version
            "[cp1:DK:7kF9mX2pQ8vL4sT6zR2A+A]",  // not base64url
            "[cp1:DK:7kF9mX2pQ8vL4sT6zR2AQA] ", // trailing data
            " [cp1:DK:7kF9mX2pQ8vL4sT6zR2AQA]",
        ] {
            assert!(Marker::parse(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn finds_markers_and_segments() {
        let text = format!("First statement.\n\n{SAMPLE}\nReply with [cp1:broken] noise [cp1:7kF9mX2pQ8vL4sT6zR2AQA] tail");
        let found = find_markers(&text);
        assert_eq!(found.len(), 2);
        assert_eq!(&text[found[0].start..found[0].end], SAMPLE);
        let segs = signed_segments(&text);
        assert_eq!(segs[0].content, "First statement.\n\n");
        assert_eq!(segs[1].content, "\nReply with [cp1:broken] noise ");
        assert_eq!(unsigned_tail(&text), " tail");
        assert_eq!(unsigned_tail("no marker"), "no marker");
        // Multi-byte text around a marker must not break offsets.
        let text = format!("Rødgrød med fløde 🇩🇰 {SAMPLE} æøå");
        assert_eq!(signed_segments(&text)[0].content, "Rødgrød med fløde 🇩🇰 ");
        assert_eq!(unsigned_tail(&text), " æøå");
    }
}
