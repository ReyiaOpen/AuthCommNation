#!/usr/bin/env python3
"""Authors canonicalization.json, markers.json and sealing.json.

The expected canonical forms, segment boundaries and marker fields below are
written by hand from the specification; they are the source of truth. This script
only fills in the values that follow mechanically from them (digests, lookup
identifiers, the sealed example) and refuses to write anything if the reference
implementation in reference.py disagrees with a hand-written expectation.

proofs.json is different: it needs BBS proofs and is produced by
`cargo run -p civic-proof-core --example make_proof_vectors`.
"""

import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import reference as ref  # noqa: E402

HERE = Path(__file__).resolve().parent

# (name, input, expected canonical form, note)
CANONICALIZATION = [
    ("ascii-sentence", "I think Denmark needs a broader discussion about digital sovereignty.", "I think Denmark needs a broader discussion about digital sovereignty.", "Ordinary text is unchanged."),
    ("trim", "  Hello world  ", "Hello world", "Leading and trailing spaces of a line are removed."),
    ("collapse-spaces", "Hello    world", "Hello world", "Runs of spaces collapse to one."),
    ("tabs", "Hello\tworld\t\t!", "Hello world !", "Tabs are horizontal white space."),
    ("crlf", "line one\r\nline two", "line one\nline two", "CRLF is one line break."),
    ("lone-cr", "line one\rline two", "line one\nline two", "A lone CR is a line break."),
    ("blank-lines", "para one\n\n\npara two", "para one\npara two", "Empty lines are removed."),
    ("crlf-paragraphs", "First paragraph.\r\n\r\nSecond paragraph.", "First paragraph.\nSecond paragraph.", "Paragraph spacing differs between platforms."),
    ("whitespace-only-lines", "para one\n \t \npara two\n", "para one\npara two", "Lines of only white space are empty lines."),
    ("leading-trailing-newlines", "\n\nstatement\n\n", "statement", "No leading or trailing line break remains."),
    ("mixed", " \t Hello,  world \r\n\r\n  second\tline \n", "Hello, world\nsecond line", "All white-space rules together."),
    ("nbsp", "100 kr", "100 kr", "NO-BREAK SPACE becomes SPACE."),
    ("nbsp-only-line", "a\n 　\nb", "a\nb", "A line of non-ASCII spaces is an empty line."),
    ("unicode-spaces", "a b c d e f g h　i", "a b c d e f g h i", "Every Unicode White_Space character that is not a line terminator."),
    ("unicode-line-terminators", "a\u000bb\u000cc\u0085d e f", "a\nb\nc\nd\ne\nf", "VT, FF, NEL, LS and PS are line breaks."),
    ("cjk-ideographic-space", "日本語　テキスト", "日本語 テキスト", "IDEOGRAPHIC SPACE becomes SPACE."),
    ("arabic", "مرحبا  بالعالم", "مرحبا بالعالم", "Right-to-left text is handled in logical order."),
    ("nfc-danish", "Rødgrød med fløde på rådhuset", "Rødgrød med fløde på rådhuset", "a + COMBINING RING ABOVE composes to U+00E5."),
    ("nfc-already-composed", "på rådhuset", "på rådhuset", "Composed text is unchanged."),
    ("nfc-singletons", "Ångström Ω", "Ångström Ω", "ANGSTROM SIGN and OHM SIGN map to their canonical equivalents."),
    ("nfc-reorder", "q̣̇", "q̣̇", "Combining marks are put in canonical order."),
    ("nfc-vietnamese", "Việt", "Việt", "Reordering and composition together."),
    ("nfc-hangul", "한", "한", "Hangul jamo compose to a syllable."),
    ("no-compatibility-folding", "ﬁn Ａ ² ①", "ﬁn Ａ ² ①", "Ligatures, fullwidth forms and superscripts are not folded (NFC, not NFKC)."),
    ("case-preserved", "Denmark DENMARK denmark", "Denmark DENMARK denmark", "Letter case is significant."),
    ("punctuation-preserved", "Yes. Yes! Yes? — “quoted” ’", "Yes. Yes! Yes? — “quoted” ’", "Punctuation and typographic quotes are significant."),
    ("zero-width-space-kept", "a​b", "a​b", "ZERO WIDTH SPACE is not white space and is never removed."),
    ("zwj-emoji-kept", "family \U0001f468‍\U0001f469‍\U0001f467 ok", "family \U0001f468‍\U0001f469‍\U0001f467 ok", "ZERO WIDTH JOINER inside an emoji sequence is kept."),
    ("variation-selector-kept", "❤️", "❤️", "Variation selectors are kept."),
    ("flag-emoji", "\U0001f1e9\U0001f1f0 Danmark", "\U0001f1e9\U0001f1f0 Danmark", "Regional indicator pairs are kept."),
    ("bidi-override-kept", "abc‮def‬", "abc‮def‬", "Bidirectional controls are significant; clients warn about them."),
    ("soft-hyphen-kept", "co­operate", "co­operate", "SOFT HYPHEN is significant."),
    ("bom-and-word-joiner-kept", "﻿a⁠b", "﻿a⁠b", "U+FEFF and WORD JOINER are not white space."),
    ("mongolian-vowel-separator-kept", "a᠎b", "a᠎b", "U+180E is not White_Space since Unicode 6.3."),
    ("information-separators-kept", "a\u001cb\u001fc", "a\u001cb\u001fc", "U+001C..U+001F are not White_Space, although some languages' split() treats them so."),
    ("control-kept", "a\u0001b", "a\u0001b", "Other control characters are significant."),
    ("empty", "", "", "Empty text has an empty canonical form (and cannot be signed)."),
    ("whitespace-only", " \t\r\n   ", "", "White space alone canonicalizes to nothing."),
]

# Pairs that must not share a digest.
DISTINCT = [
    ("word", "I agree", "I disagree"),
    ("case", "Denmark", "denmark"),
    ("digit", "pay 100 kr", "pay 1000 kr"),
    ("punctuation", "yes.", "yes!"),
    ("space-inside-word", "ab", "a b"),
    ("line-break-vs-space", "a b", "a\nb"),
    ("zero-width-space", "a​b", "ab"),
    ("bidi-override", "a‮b", "ab"),
    ("fullwidth-letter", "xＡ", "xA"),
    ("cyrillic-homoglyph", "а", "a"),
    ("negation", "We should not sign", "We should sign"),
]

M1 = "[cp1:DK:7kF9mX2pQ8vL4sT6zR2AQA]"
M2 = "[cp1:7kF9mX2pQ8vL4sT6zR2AQA]"
M3 = "[cp1:SE:AAAAAAAAAAAAAAAAAAAAAA]"
M4 = "[cp1:DK:_-_-_-_-_-_-_-_-_-_-_w]"
M5 = "[cp1:DK:Zm9vYmFyYmF6cXV4MTIzNA]"

# (marker, hint, secret as hex)
VALID_MARKERS = [
    (M1, "DK", "ee417d997da943cbcbe2c4facd1d8040"),
    (M2, None, "ee417d997da943cbcbe2c4facd1d8040"),
    (M3, "SE", "00000000000000000000000000000000"),
    (M4, "DK", "ffeffeffeffeffeffeffeffeffeffeff"),
    (M5, "DK", "666f6f62617262617a71757831323334"),
]

# (string, why it is not a marker)
INVALID_MARKERS = [
    ("", "empty"),
    ("cp1:DK:7kF9mX2pQ8vL4sT6zR2AQA", "no brackets"),
    ("[cp1:DK:7kF9mX2pQ8vL4sT6zR2AQ]", "21 characters"),
    ("[cp1:DK:7kF9mX2pQ8vL4sT6zR2AQAA]", "23 characters"),
    ("[cp1:DK:7kF9mX2pQ8vL4sT6zR2AQB]", "unused trailing bits are not zero"),
    ("[cp1:dk:7kF9mX2pQ8vL4sT6zR2AQA]", "lower-case hint"),
    ("[cp1:DNK:7kF9mX2pQ8vL4sT6zR2AQA]", "three-letter hint"),
    ("[cp1:D1:7kF9mX2pQ8vL4sT6zR2AQA]", "hint is not two letters"),
    ("[cp2:DK:7kF9mX2pQ8vL4sT6zR2AQA]", "unknown format version"),
    ("[CP1:DK:7kF9mX2pQ8vL4sT6zR2AQA]", "upper-case prefix"),
    ("[cp1:DK:7kF9mX2pQ8vL4sT6zR2A+A]", "standard base64 alphabet"),
    ("[cp1:DK:7kF9mX2pQ8vL4sT6zR2AQ=]", "padding"),
    ("[cp1:DK: 7kF9mX2pQ8vL4sT6zR2AQA]", "inner space"),
    ("[cp1:DK:7kF9mX2pQ8vL4sT6zR2AQA] ", "trailing data"),
    (" [cp1:DK:7kF9mX2pQ8vL4sT6zR2AQA]", "leading data"),
    ("[cp1::7kF9mX2pQ8vL4sT6zR2AQA]", "empty hint"),
    ("［cp1:DK:7kF9mX2pQ8vL4sT6zR2AQA］", "fullwidth brackets"),
]

# (name, text, [(marker, content it authenticates)], unsigned tail)
SEGMENTATION = [
    ("no-marker", "Just a message.", [], "Just a message."),
    ("marker-at-end", f"Statement.\n\n{M1}", [(M1, "Statement.\n\n")], ""),
    ("marker-on-same-line", f"Statement. {M1}", [(M1, "Statement. ")], ""),
    ("unsigned-tail", f"Statement. {M1} Added later.", [(M1, "Statement. ")], " Added later."),
    ("quote-and-reply", f"> Quoted statement.\n> {M1}\n\nMy reply.\n{M5}\n", [(M1, "> Quoted statement.\n> "), (M5, "\n\nMy reply.\n")], "\n"),
    ("adjacent-markers", f"{M1}{M3}", [(M1, ""), (M3, "")], ""),
    ("malformed-marker-is-text", f"Reply with [cp1:broken] noise {M2} tail", [(M2, "Reply with [cp1:broken] noise ")], " tail"),
    ("lower-case-hint-is-text", "Text [cp1:dk:7kF9mX2pQ8vL4sT6zR2AQA]", [], "Text [cp1:dk:7kF9mX2pQ8vL4sT6zR2AQA]"),
    ("prefix-before-marker", f"[cp1:{M1}", [(M1, "[cp1:")], ""),
    ("multibyte", f"Rødgrød med fløde \U0001f1e9\U0001f1f0 {M1} æøå", [(M1, "Rødgrød med fløde \U0001f1e9\U0001f1f0 ")], " æøå"),
]

SEALING_PLAINTEXT = '{"example":"sealed payload, not a real proof","note":"Rødgrød med fløde"}'
SEALING_NONCE = bytes(range(0x40, 0x58))


def flip_last_bit(data: bytes) -> bytes:
    return data[:-1] + bytes([data[-1] ^ 1])


def main() -> int:
    problems = []

    canonicalization = {
        "format": "civic-proof test vectors: text-v1 canonicalization",
        "digest": "SHA-256(\"civic-proof/v1/text-v1\\n\" || UTF-8(canonical)); `digest` is unpadded base64url, `digest_hex` is hexadecimal",
        "cases": [],
        "distinct": [],
    }
    for name, text, canonical, note in CANONICALIZATION:
        if ref.canonicalize(text) != canonical:
            problems.append(f"canonicalization/{name}: reference gives {ref.canonicalize(text)!r}")
        value = ref.digest_canonical(canonical)
        canonicalization["cases"].append(
            {"name": name, "note": note, "input": text, "canonical": canonical, "digest": ref.b64u(value), "digest_hex": value.hex()}
        )
    for name, a, b in DISTINCT:
        if ref.digest(a) == ref.digest(b):
            problems.append(f"distinct/{name}: digests collide")
        canonicalization["distinct"].append({"name": name, "a": a, "b": b})

    markers = {"format": "civic-proof test vectors: cp1 markers", "valid": [], "invalid": [], "segmentation": []}
    for marker, hint, secret_hex in VALID_MARKERS:
        try:
            parsed = ref.parse_marker(marker)
        except ValueError:
            parsed = None
        if parsed != (hint, bytes.fromhex(secret_hex)):
            problems.append(f"markers/{marker}: reference gives {parsed!r}")
        markers["valid"].append(
            {"marker": marker, "hint": hint, "secret_hex": secret_hex, "lookup_id": ref.lookup_id(bytes.fromhex(secret_hex))}
        )
    for marker, why in INVALID_MARKERS:
        try:
            ref.parse_marker(marker)
            problems.append(f"markers/invalid/{marker!r}: reference accepts it")
        except ValueError:
            pass
        markers["invalid"].append({"marker": marker, "why": why})
    for name, text, segments, tail in SEGMENTATION:
        if ref.signed_segments(text) != (segments, tail):
            problems.append(f"segmentation/{name}: reference gives {ref.signed_segments(text)!r}")
        markers["segmentation"].append(
            {"name": name, "text": text, "segments": [{"marker": m, "content": c} for m, c in segments], "unsigned_tail": tail}
        )

    secret = bytes.fromhex(VALID_MARKERS[4][2])
    sealed = ref.seal(secret, SEALING_NONCE, SEALING_PLAINTEXT.encode("utf-8"))
    sealing = {
        "format": "civic-proof test vectors: sealed proofs",
        "layout": "0x01 || nonce (24 bytes) || XChaCha20-Poly1305 ciphertext and tag; associated data is the 16-byte lookup identifier",
        "cases": [
            {
                "name": "python-sealed",
                "marker": M5,
                "lookup_id": ref.lookup_id(secret),
                "seal_key_hex": ref.seal_key(secret).hex(),
                "nonce_hex": SEALING_NONCE.hex(),
                "plaintext": SEALING_PLAINTEXT,
                "sealed": ref.b64u(sealed),
            }
        ],
        "must_fail": [
            {"name": "other-marker", "marker": M1, "sealed": ref.b64u(sealed)},
            {"name": "flipped-tag-bit", "marker": M5, "sealed": ref.b64u(flip_last_bit(sealed))},
            {"name": "flipped-ciphertext-bit", "marker": M5, "sealed": ref.b64u(sealed[:30] + bytes([sealed[30] ^ 0x80]) + sealed[31:])},
            {"name": "unknown-version", "marker": M5, "sealed": ref.b64u(b"\x02" + sealed[1:])},
            {"name": "truncated", "marker": M5, "sealed": ref.b64u(sealed[:-1])},
            {"name": "too-short", "marker": M5, "sealed": ref.b64u(sealed[:40])},
            {"name": "empty", "marker": M5, "sealed": ""},
        ],
    }

    if problems:
        for problem in problems:
            print("MISMATCH", problem)
        return 1
    ref.self_test()
    for name, value in (("canonicalization.json", canonicalization), ("markers.json", markers), ("sealing.json", sealing)):
        (HERE / name).write_text(json.dumps(value, indent=2, ensure_ascii=True) + "\n", encoding="utf-8")
        print("wrote", name)
    return 0


if __name__ == "__main__":
    sys.exit(main())
