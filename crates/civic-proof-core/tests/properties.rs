//! Property tests: invariants that must hold for every input, not just the vectors.

use civic_proof_core::marker::{find_markers, signed_segments, unsigned_tail, SECRET_LEN};
use civic_proof_core::trust::TrustPolicy;
use civic_proof_core::verify::{Reason, Status};
use civic_proof_core::{canon, verify_marked, Date, Marker, ProofObject, ProofSource, VerifyContext};
use proptest::prelude::*;

const HORIZONTAL: &[char] = &[
    '\t', ' ', '\u{a0}', '\u{1680}', '\u{2000}', '\u{2003}', '\u{2009}', '\u{200a}', '\u{202f}', '\u{205f}', '\u{3000}',
];
const TERMINATORS: &[&str] = &["\n", "\r", "\r\n", "\u{b}", "\u{c}", "\u{85}", "\u{2028}", "\u{2029}"];

/// Characters that stress the canonicalization: white space of every kind, combining
/// marks, characters with canonical decompositions, invisible characters, and marker
/// punctuation, mixed with arbitrary Unicode.
fn interesting_char() -> impl Strategy<Value = char> {
    prop_oneof![
        4 => prop::char::range('a', 'z'),
        2 => prop::sample::select(HORIZONTAL.to_vec()),
        2 => prop::sample::select(vec!['\n', '\r', '\u{b}', '\u{c}', '\u{85}', '\u{2028}', '\u{2029}']),
        2 => prop::sample::select(vec!['\u{301}', '\u{30a}', '\u{323}', '\u{307}', '\u{e5}', '\u{212b}', '\u{1161}', '\u{11ab}', '\u{1112}']),
        1 => prop::sample::select(vec!['\u{200b}', '\u{200d}', '\u{202e}', '\u{feff}', '\u{ad}', '\u{1c}', '\u{180e}', '[', ']', ':']),
        1 => any::<char>(),
    ]
}

fn interesting_text() -> impl Strategy<Value = String> {
    prop::collection::vec(interesting_char(), 0..80).prop_map(|chars| chars.into_iter().collect())
}

fn marker() -> impl Strategy<Value = Marker> {
    (any::<[u8; SECRET_LEN]>(), prop::option::of("[A-Z]{2}")).prop_map(|(secret, hint)| Marker { hint, secret })
}

/// A text with markers scattered through it.
fn text_with_markers() -> impl Strategy<Value = String> {
    prop::collection::vec(
        prop_oneof![interesting_text(), marker().prop_map(|m| m.to_string()), Just("[cp1:".to_owned())],
        0..8,
    )
    .prop_map(|parts| parts.concat())
}

fn empty_policy() -> TrustPolicy {
    TrustPolicy {
        version: 1,
        issuers: vec![],
        resolvers: vec![],
        receipt_keys: vec![],
    }
}

proptest! {
    #[test]
    fn canonicalization_is_idempotent(text in interesting_text()) {
        let once = canon::canonicalize(&text);
        prop_assert_eq!(&canon::canonicalize(&once), &once);
    }

    #[test]
    fn canonical_form_has_no_redundant_white_space(text in interesting_text()) {
        let canonical = canon::canonicalize(&text);
        prop_assert!(!canonical.starts_with([' ', '\n']) && !canonical.ends_with([' ', '\n']));
        for forbidden in ["  ", "\n\n", " \n", "\n "] {
            prop_assert!(!canonical.contains(forbidden), "{:?} contains {:?}", canonical, forbidden);
        }
        // Only U+0020 and LF remain of all white space.
        prop_assert!(canonical.chars().all(|c| c == ' ' || c == '\n' || !c.is_whitespace()));
    }

    /// What platforms do to white space never changes the digest: any horizontal
    /// space may be replaced by a run of others, any line break by other terminators
    /// and blank lines, and lines may gain indentation and trailing spaces.
    #[test]
    fn white_space_noise_does_not_change_the_digest(
        text in interesting_text(),
        noise in prop::collection::vec((0usize..HORIZONTAL.len(), 0usize..TERMINATORS.len(), 1usize..4), 1..12),
    ) {
        let canonical = canon::canonicalize(&text);
        let mut noisy = String::new();
        let mut picks = noise.iter().cycle();
        for c in canonical.chars() {
            let (space, terminator, repeat) = *picks.next().unwrap();
            match c {
                ' ' => (0..repeat).for_each(|i| noisy.push(HORIZONTAL[(space + i) % HORIZONTAL.len()])),
                '\n' => {
                    noisy.push(HORIZONTAL[space]);
                    (0..repeat).for_each(|i| noisy.push_str(TERMINATORS[(terminator + i) % TERMINATORS.len()]));
                    noisy.push(HORIZONTAL[space]);
                }
                c => noisy.push(c),
            }
        }
        prop_assert_eq!(canon::digest(&noisy), canon::digest(&canonical));
    }

    /// Changing, inserting or deleting a visible character always changes the digest.
    #[test]
    fn visible_edits_change_the_digest(words in prop::collection::vec("[a-z0-9]{1,8}", 1..12), position in any::<prop::sample::Index>(), edit in 0u8..3) {
        let text = words.join(" ");
        let at = position.index(text.len());
        let mut edited = text.clone();
        match edit {
            0 => edited.insert(at, 'X'),
            1 if text.as_bytes()[at] != b' ' => { edited.remove(at); }
            _ => edited.replace_range(at..at + 1, "#"),
        }
        prop_assert_ne!(canon::digest(&text), canon::digest(&edited), "{:?} vs {:?}", text, edited);
    }

    #[test]
    fn markers_round_trip(marker in marker()) {
        let printed = marker.to_string();
        prop_assert_eq!(Marker::parse(&printed).unwrap(), marker.clone());
        // ... also when embedded in other text.
        let found = find_markers(&format!("before {printed} after"));
        prop_assert_eq!(found.len(), 1);
        prop_assert_eq!(&found[0].marker, &marker);
    }

    /// Splitting a text into signed segments loses nothing: the segments, their
    /// markers and the unsigned tail reassemble to the original text.
    #[test]
    fn segments_partition_the_text(text in text_with_markers()) {
        let mut rebuilt = String::new();
        for segment in signed_segments(&text) {
            prop_assert!(find_markers(segment.content).is_empty());
            rebuilt.push_str(segment.content);
            rebuilt.push_str(&segment.marker.to_string());
        }
        let tail = unsigned_tail(&text);
        prop_assert!(find_markers(tail).is_empty());
        rebuilt.push_str(tail);
        prop_assert_eq!(rebuilt, text);
    }

    /// Whatever a resolver returns, verification answers and never calls honest text
    /// invalid on the resolver's word alone.
    #[test]
    fn arbitrary_resolver_data_is_never_invalid(content in interesting_text(), marker in marker(), sealed in prop::collection::vec(any::<u8>(), 0..600), first in prop::option::of(Just(1u8))) {
        let mut sealed = sealed;
        if let (Some(version), Some(byte)) = (first, sealed.first_mut()) {
            *byte = version;
        }
        let ctx = VerifyContext::public_message(Date::parse("2026-12-04").unwrap());
        let v = verify_marked(&content, &marker, ProofSource::Sealed(&sealed), &empty_policy(), &ctx);
        prop_assert_eq!((v.status, v.reason), (Status::Unavailable, Reason::ProofUnreadable));
        prop_assert!(!v.integrity && v.claim.is_none() && v.issuer.is_none());
    }

    #[test]
    fn proof_object_parser_never_panics(bytes in prop::collection::vec(any::<u8>(), 0..400), text in ".{0,200}") {
        let _ = ProofObject::from_json(&bytes);
        let _ = ProofObject::from_json(text.as_bytes());
    }
}
