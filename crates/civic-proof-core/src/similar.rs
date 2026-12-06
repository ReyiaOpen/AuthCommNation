//! Numbers for comparing comments: a vector for "how similar are these two", and a
//! fingerprint for "is this nearly the same text".
//!
//! This is the method `civic-proof/lexical-256/v1` of `spec/protocol.md`, section 12.
//! It is computed from the words alone by fixed rules, so that a phone, a browser
//! and a server obtain the same numbers from the same text. It is not part of a
//! proof and nothing in verification depends on it.
//!
//! The JavaScript implementation in `analysis/` is the other one. The tests here
//! pin the same values as its tests do.

use unicode_general_category::{get_general_category, GeneralCategory as G};
use unicode_normalization::UnicodeNormalization;

/// Names the method, so that stored vectors can be told apart from later versions.
pub const METHOD: &str = "civic-proof/lexical-256/v1";
/// Number of components in a vector.
pub const DIMS: usize = 256;

/// True for a letter or a number in the sense of the Unicode general categories L and N.
fn is_word_char(c: char) -> bool {
    matches!(
        get_general_category(c),
        G::UppercaseLetter | G::LowercaseLetter | G::TitlecaseLetter | G::ModifierLetter | G::OtherLetter | G::DecimalNumber | G::LetterNumber | G::OtherNumber
    )
}

/// Length in bytes of a marker starting at `bytes[at]`, if there is one:
/// `[cp1:` + optional two capitals and `:` + 22 base64url characters + `]`.
fn marker_len(bytes: &[u8], at: usize) -> Option<usize> {
    let rest = bytes.get(at..)?.strip_prefix(b"[cp1:")?;
    let with_hint = rest.len() > 3 && rest[0].is_ascii_uppercase() && rest[1].is_ascii_uppercase() && rest[2] == b':';
    let body = if with_hint { &rest[3..] } else { rest };
    let is_b64 = |b: &u8| b.is_ascii_alphanumeric() || *b == b'_' || *b == b'-';
    let ok = body.len() > 22 && body[..22].iter().all(is_b64) && body[22] == b']';
    let plain = rest.len() > 22 && rest[..22].iter().all(is_b64) && rest[22] == b']';
    match (ok, plain) {
        (true, _) if with_hint => Some(5 + 3 + 23),
        (_, true) => Some(5 + 23),
        _ => None,
    }
}

/// The words of a text: markers removed, compatibility forms folded, lower case,
/// letters and digits only.
pub fn words(text: &str) -> Vec<String> {
    // Replace each marker by a space.
    let bytes = text.as_bytes();
    let mut cleaned = String::with_capacity(text.len());
    let mut i = 0;
    while i < bytes.len() {
        if let Some(len) = marker_len(bytes, i) {
            cleaned.push(' ');
            i += len;
        } else {
            let c = text[i..].chars().next().expect("on a character boundary");
            cleaned.push(c);
            i += c.len_utf8();
        }
    }
    let folded: String = cleaned.nfkc().collect::<String>().to_lowercase();
    let mut out = Vec::new();
    let mut word = String::new();
    for c in folded.chars() {
        if is_word_char(c) {
            word.push(c);
        } else if !word.is_empty() {
            out.push(std::mem::take(&mut word));
        }
    }
    if !word.is_empty() {
        out.push(word);
    }
    out
}

fn hash32(feature: &str) -> u32 {
    feature.bytes().fold(0x811c_9dc5u32, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193))
}

fn hash64(feature: &str) -> u64 {
    feature
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3))
}

/// The vector of a text: 256 numbers of length 1 (all zero for a text without words).
/// Two texts that share many words and phrases have vectors that point the same way.
pub fn vector(text: &str) -> [f64; DIMS] {
    let list = words(text);
    let mut sums = [0f64; DIMS];
    let mut add = |feature: &str, weight: f64| {
        let h = hash32(feature);
        sums[h as usize % DIMS] += if (h >> 16) & 1 == 1 { weight } else { -weight };
    };
    for (i, word) in list.iter().enumerate() {
        add(&format!("w:{word}"), 1.0);
        if let Some(next) = list.get(i + 1) {
            add(&format!("b:{word} {next}"), 1.0);
        }
        // Four-character pieces make inflected and misspelt forms of a word resemble each other.
        let letters: Vec<char> = std::iter::once('^').chain(word.chars()).chain(std::iter::once('$')).collect();
        for piece in letters.windows(4) {
            add(&format!("c:{}", piece.iter().collect::<String>()), 0.5);
        }
    }
    let mut length = 0f64;
    for x in &mut sums {
        // A square root keeps a word used ten times from counting ten times as much.
        *x = if *x == 0.0 { 0.0 } else { x.signum() * x.abs().sqrt() };
        length += *x * *x;
    }
    let length = length.sqrt();
    if length > 0.0 {
        for x in &mut sums {
            *x /= length;
        }
    }
    sums
}

/// How alike two vectors are: 1 for the same direction, 0 for nothing in common.
pub fn cosine(a: &[f64], b: &[f64]) -> f64 {
    let (mut dot, mut la, mut lb) = (0f64, 0f64, 0f64);
    for (x, y) in a.iter().zip(b) {
        dot += x * y;
        la += x * x;
        lb += y * y;
    }
    if la > 0.0 && lb > 0.0 {
        dot / (la * lb).sqrt()
    } else {
        0.0
    }
}

/// A vector as 256 signed bytes, for storing or handing to another program.
pub fn pack(vector: &[f64; DIMS]) -> [i8; DIMS] {
    // Halves round toward positive infinity, as in the JavaScript implementation.
    vector.map(|x| (x * 127.0 + 0.5).floor().clamp(-127.0, 127.0) as i8)
}

/// The reverse of [`pack`].
pub fn unpack(packed: &[i8]) -> Vec<f64> {
    packed.iter().map(|&b| f64::from(b) / 127.0).collect()
}

/// A 64-bit fingerprint of a text, as 16 hex digits. Texts that differ by a few
/// words have fingerprints that differ in a few bits.
pub fn fingerprint(text: &str) -> String {
    let list = words(text);
    let mut votes = [0i32; 64];
    let mut vote = |part: &str| {
        let h = hash64(part);
        for (bit, v) in votes.iter_mut().enumerate() {
            *v += if (h >> bit) & 1 == 1 { 1 } else { -1 };
        }
    };
    // Each word and each pair of neighbouring words votes on every bit.
    for word in &list {
        vote(word);
    }
    for pair in list.windows(2) {
        vote(&format!("{} {}", pair[0], pair[1]));
    }
    let out = votes
        .iter()
        .enumerate()
        .fold(0u64, |out, (bit, v)| if *v > 0 { out | (1u64 << bit) } else { out });
    format!("{out:016x}")
}

/// In how many of their 64 bits two fingerprints differ. `None` if either is not 16 hex digits.
pub fn distance(a: &str, b: &str) -> Option<u32> {
    let parse = |s: &str| (s.len() == 16).then(|| u64::from_str_radix(s, 16).ok()).flatten();
    Some((parse(a)? ^ parse(b)?).count_ones())
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIBRARY: &str = "I strongly oppose the plan to close the local library. It serves our children and our elderly.";
    const REWORDED: &str = "I firmly oppose the proposal to close the local library. It serves our kids and our elderly.";
    const LANES: &str = "The new bicycle lanes on Havnegade are a great improvement for commuters.";

    /// The packed vector in standard base64 with padding, as the JavaScript implementation prints it.
    fn packed_base64(text: &str) -> String {
        use base64::Engine as _;
        let bytes: Vec<u8> = pack(&vector(text)).iter().map(|&b| b as u8).collect();
        base64::engine::general_purpose::STANDARD.encode(bytes)
    }

    #[test]
    fn words_match_the_other_implementation() {
        assert_eq!(words("Rødgrød med FLØDE! [cp1:DK:7kF9mX2pQ8vL4sT6zR2AQA]"), ["rødgrød", "med", "fløde"]);
        assert_eq!(
            words("  “Quoted”,\ttabbed\nand full‑width ＡＢＣ 123 "),
            ["quoted", "tabbed", "and", "full", "width", "abc", "123"]
        );
        assert_eq!(words("before[cp1:7kF9mX2pQ8vL4sT6zR2AQA]after"), ["before", "after"]);
        assert_eq!(words("not a marker [cp1:DK:short] here"), ["not", "a", "marker", "cp1", "dk", "short", "here"]);
        assert!(words("").is_empty());
    }

    #[test]
    fn the_same_values_as_the_javascript_implementation() {
        // Pinned in analysis/test/vectorize.test.mjs as well.
        assert_eq!(fingerprint("I strongly oppose the plan to close the local library."), "84ef29158501c0f0");
        assert!(packed_base64("I strongly oppose the plan to close the local library.").starts_with("FgAAAAAAAAAAAAAAABYAAPAAAOrqAAAAAAAAAAAQAAAA"));
        assert_eq!(fingerprint("Rødgrød med fløde på rådhuset."), "08c57f7d13c83b19");
        assert!(packed_base64("Rødgrød med fløde på rådhuset.").starts_with("AAAAIAAAAAAAACDgAAAAAAAAAAAA4AAA4AAAAAAA6hYg"));
    }

    #[test]
    fn reworded_copies_are_alike_and_other_subjects_are_not() {
        let alike = |a: &str, b: &str| cosine(&vector(a), &vector(b));
        assert!(alike(LIBRARY, REWORDED) > 0.65);
        assert!(alike(LIBRARY, LIBRARY) > 0.999);
        assert!(alike(LIBRARY, LANES) < 0.25);
        assert_eq!(cosine(&vector(""), &vector(LIBRARY)), 0.0);
        // Layout, case and a marker do not change the vector.
        let dressed = format!("  {}\n\n[cp1:DK:7kF9mX2pQ8vL4sT6zR2AQA]", LIBRARY.to_uppercase().replace(' ', "   "));
        assert_eq!(pack(&vector(&dressed)), pack(&vector(LIBRARY)));
    }

    #[test]
    fn packing_and_fingerprints() {
        let original = vector(LIBRARY);
        assert!(cosine(&original, &unpack(&pack(&original))) > 0.99);
        assert_eq!(distance(&fingerprint(LIBRARY), &fingerprint(LIBRARY)), Some(0));
        assert!(distance(&fingerprint(LIBRARY), &fingerprint(LANES)).unwrap() >= 20);
        assert_eq!(distance("xyz", &fingerprint(LIBRARY)), None);
    }
}
