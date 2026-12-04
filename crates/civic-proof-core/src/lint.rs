//! Warnings about characters that can make text look different from what is signed.
//!
//! `text-v1` never strips invisible or direction-changing characters, because doing so
//! could change meaning in some scripts and because silently "fixing" text is exactly
//! what a canonicalization must not do. They cannot be used to alter a signed message
//! (any change breaks the digest), but a signer could be tricked into authorizing text
//! that renders differently elsewhere. Signing clients should show these warnings
//! before approval; verifiers may show them next to the result.

use serde::Serialize;

/// A class of suspicious characters found in a text.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct LintWarning {
    /// Stable code: `bidi_control`, `invisible`, `tag_characters` or `control`.
    pub code: &'static str,
    /// Human-readable explanation.
    pub message: &'static str,
    /// How many such characters were found.
    pub count: usize,
}

fn is_bidi_control(c: char) -> bool {
    matches!(c, '\u{061C}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

fn is_invisible(c: char) -> bool {
    matches!(c, '\u{00AD}' | '\u{034F}' | '\u{180E}' | '\u{200B}' | '\u{2060}'..='\u{2064}' | '\u{FEFF}')
}

fn is_tag(c: char) -> bool {
    matches!(c, '\u{E0000}'..='\u{E007F}')
}

/// Inspects `text` and reports suspicious character classes.
pub fn lint_text(text: &str) -> Vec<LintWarning> {
    let (mut bidi, mut invisible, mut tags, mut control) = (0, 0, 0, 0);
    let mut in_flag_sequence = false;
    for c in text.chars() {
        if is_tag(c) {
            // Tag characters are legitimate only inside emoji subdivision flags
            // (U+1F3F4 followed by tags and a cancel tag).
            if !in_flag_sequence {
                tags += 1;
            }
            if c == '\u{E007F}' {
                in_flag_sequence = false;
            }
            continue;
        }
        in_flag_sequence = c == '\u{1F3F4}';
        if is_bidi_control(c) {
            bidi += 1;
        } else if is_invisible(c) {
            invisible += 1;
        } else if c.is_control() && !matches!(c, '\n' | '\r' | '\t') {
            control += 1;
        }
    }
    let mut out = Vec::new();
    let mut add = |count: usize, code: &'static str, message: &'static str| {
        if count > 0 {
            out.push(LintWarning { code, message, count });
        }
    };
    add(
        bidi,
        "bidi_control",
        "Contains text-direction control characters; the text may display in a different order than it is signed.",
    );
    add(invisible, "invisible", "Contains invisible characters that are part of the signed content.");
    add(
        tags,
        "tag_characters",
        "Contains hidden Unicode tag characters that are part of the signed content.",
    );
    add(
        control,
        "control",
        "Contains control characters that platforms may remove, which would break verification.",
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_text_has_no_warnings() {
        assert!(lint_text("Rødgrød med fløde 🇩🇰 👨‍👩‍👧 — “quotes”\nline two\t.").is_empty());
        // Flag of Scotland: black flag + tag sequence is legitimate.
        assert!(lint_text("\u{1F3F4}\u{E0067}\u{E0062}\u{E0073}\u{E0063}\u{E0074}\u{E007F}").is_empty());
    }

    #[test]
    fn flags_suspicious_characters() {
        let w = lint_text("pay \u{202E}001\u{202C} kr\u{200B}\u{200B} \u{E0041}\u{0007}");
        let codes: Vec<_> = w.iter().map(|w| (w.code, w.count)).collect();
        assert_eq!(codes, vec![("bidi_control", 2), ("invisible", 2), ("tag_characters", 1), ("control", 1)]);
    }
}
