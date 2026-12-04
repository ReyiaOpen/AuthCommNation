//! The `text-v1` canonicalization and message digest.
//!
//! Different clients and platforms must derive the same digest from the same statement
//! without accepting meaningful alterations. `text-v1` therefore removes only
//! differences that platforms routinely introduce and that do not change what a reader
//! sees as the wording:
//!
//! 1. Unicode Normalization Form C.
//! 2. Every line terminator (CRLF, CR, LF, VT, FF, NEL, LS, PS) becomes LF.
//! 3. Every horizontal white-space character becomes U+0020 SPACE.
//! 4. Runs of spaces collapse to one; leading and trailing spaces of a line are removed.
//! 5. Empty lines are removed, so paragraphs are separated by exactly one LF.
//!
//! Everything else is significant: letter case, punctuation, digits, emoji, and every
//! invisible or formatting character that is not white space. Such characters are
//! never stripped (stripping could change meaning in some scripts); instead
//! [`lint`](crate::lint) lets clients warn about them.
//!
//! The digest is `SHA-256("civic-proof/v1/text-v1\n" || UTF-8(canonical text))`.

use sha2::{Digest, Sha256};
use unicode_normalization::UnicodeNormalization;

/// Identifier of this canonicalization, as carried in the proof object.
pub const TEXT_V1: &str = "text-v1";

/// Domain separation prefix of the `text-v1` message digest.
pub const TEXT_V1_DIGEST_DOMAIN: &[u8] = b"civic-proof/v1/text-v1\n";

/// Maximum size, in UTF-8 bytes, of a canonical message that may be signed.
pub const MAX_TEXT_BYTES: usize = 64 * 1024;

/// Line terminators mapped to LF. CRLF is handled as a pair.
fn is_line_terminator(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{000B}' | '\u{000C}' | '\u{0085}' | '\u{2028}' | '\u{2029}')
}

/// Horizontal white space mapped to U+0020: the Unicode `White_Space` characters that
/// are not line terminators.
fn is_horizontal_space(c: char) -> bool {
    matches!(
        c,
        '\t' | ' ' | '\u{00A0}' | '\u{1680}' | '\u{2000}'..='\u{200A}' | '\u{202F}' | '\u{205F}' | '\u{3000}'
    )
}

/// Returns the `text-v1` canonical form of `input`.
///
/// The function is total and idempotent: `canonicalize(canonicalize(x)) == canonicalize(x)`.
pub fn canonicalize(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    // State of the line being assembled.
    let mut line_has_content = false; // a non-space character was emitted on this line
    let mut pending_space = false; // a space run is waiting for the next non-space char
    let mut any_line = false; // at least one non-empty line was emitted before

    for c in input.nfc() {
        if is_line_terminator(c) {
            // CRLF yields two terminators; the resulting empty line is dropped anyway.
            if line_has_content {
                any_line = true;
            }
            line_has_content = false;
            pending_space = false;
        } else if is_horizontal_space(c) {
            pending_space = line_has_content;
        } else {
            if !line_has_content {
                if any_line {
                    out.push('\n');
                }
                line_has_content = true;
            } else if pending_space {
                out.push(' ');
            }
            pending_space = false;
            out.push(c);
        }
    }
    out
}

/// Computes the `text-v1` digest of an already canonical text.
pub fn digest_canonical(canonical: &str) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(TEXT_V1_DIGEST_DOMAIN);
    h.update(canonical.as_bytes());
    h.finalize().into()
}

/// Canonicalizes `input` and returns its `text-v1` digest.
pub fn digest(input: &str) -> [u8; 32] {
    digest_canonical(&canonicalize(input))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collapses_whitespace_and_lines() {
        assert_eq!(canonicalize("  Hello,\t world \r\n\r\n\n  second   line  \n"), "Hello, world\nsecond line");
        assert_eq!(canonicalize("a\u{00A0}b\u{2003}c\u{3000}d"), "a b c d");
        assert_eq!(canonicalize("a\u{2028}b\u{2029}c\u{0085}d\u{000B}e\u{000C}f\rg"), "a\nb\nc\nd\ne\nf\ng");
        assert_eq!(canonicalize(""), "");
        assert_eq!(canonicalize(" \n\t\r\n "), "");
    }

    #[test]
    fn normalizes_to_nfc() {
        // "é" precomposed vs. "e" + combining acute accent.
        assert_eq!(canonicalize("caf\u{0065}\u{0301}"), "caf\u{00E9}");
        assert_eq!(
            digest("Sm\u{00F8}rrebr\u{00F8}d p\u{00E5} r\u{00E5}dhuset"),
            digest("Sm\u{00F8}rrebr\u{00F8}d pa\u{030A} ra\u{030A}dhuset")
        );
    }

    #[test]
    fn keeps_meaningful_differences() {
        for (a, b) in [
            ("I agree", "I disagree"),
            ("Denmark", "denmark"),
            ("pay 100 kr", "pay 1000 kr"),
            ("yes.", "yes!"),
            ("ab", "a b"),
            ("a\u{200B}b", "ab"), // zero width space is not white space
            ("a\u{202E}b", "ab"), // bidi override is significant
            ("x\u{FF21}", "xA"),  // fullwidth letter: no compatibility folding
            ("\u{0430}", "a"),    // Cyrillic a vs Latin a
        ] {
            assert_ne!(digest(a), digest(b), "{a:?} vs {b:?}");
        }
    }

    #[test]
    fn digest_is_domain_separated() {
        use sha2::{Digest, Sha256};
        let plain: [u8; 32] = Sha256::digest(b"hello").into();
        assert_ne!(digest("hello"), plain);
    }
}
