#!/usr/bin/env python3
"""Independent reference implementation of the non-BBS parts of Civic Proof v1.

Written from the specification in spec/protocol.md, deliberately not as a port of
the Rust core, and using only the Python standard library. It covers:

  * the text-v1 canonicalization and message digest,
  * marker parsing and the split of a text into signed segments,
  * derivation of the resolver lookup identifier and sealing key,
  * opening and creating sealed proofs (XChaCha20-Poly1305),
  * the presentation header bound into a proof.

It does not implement BBS proofs, so it cannot decide whether a proof is genuine.

Usage:
    python3 test-vectors/reference.py check      verify every vector file
    python3 test-vectors/reference.py canon      canonicalize standard input
    python3 test-vectors/reference.py digest     print the text-v1 digest of standard input
"""

import base64
import hashlib
import hmac
import json
import re
import struct
import sys
import unicodedata
from pathlib import Path

HERE = Path(__file__).resolve().parent

# --- encoding -----------------------------------------------------------------


def b64u(data: bytes) -> str:
    return base64.urlsafe_b64encode(data).rstrip(b"=").decode("ascii")


def b64u_decode(text: str) -> bytes:
    """Strict unpadded base64url: rejects padding, foreign characters and
    encodings whose unused trailing bits are not zero."""
    if not re.fullmatch(r"[A-Za-z0-9_-]*", text):
        raise ValueError("not base64url")
    data = base64.urlsafe_b64decode(text + "=" * (-len(text) % 4))
    if b64u(data) != text:
        raise ValueError("non-canonical base64url")
    return data


# --- text-v1 ------------------------------------------------------------------

LINE_TERMINATORS = "\n\r\x0b\x0c\x85  "
# Unicode White_Space characters that are not line terminators.
HORIZONTAL_SPACE = "\t   " + "".join(chr(c) for c in range(0x2000, 0x200B)) + "  　"
DIGEST_DOMAIN = b"civic-proof/v1/text-v1\n"


def canonicalize(text: str) -> str:
    text = unicodedata.normalize("NFC", text)
    for terminator in LINE_TERMINATORS:
        text = text.replace(terminator, "\n")
    lines = []
    for line in text.split("\n"):
        for space in HORIZONTAL_SPACE:
            line = line.replace(space, " ")
        words = [word for word in line.split(" ") if word]
        if words:
            lines.append(" ".join(words))
    return "\n".join(lines)


def digest_canonical(canonical: str) -> bytes:
    return hashlib.sha256(DIGEST_DOMAIN + canonical.encode("utf-8")).digest()


def digest(text: str) -> bytes:
    return digest_canonical(canonicalize(text))


# --- markers ------------------------------------------------------------------

MARKER = re.compile(r"\[cp1:(?:([A-Z]{2}):)?([A-Za-z0-9_-]{22})\]")


def parse_marker(text: str):
    """Returns (hint, secret) for a string that is exactly one marker."""
    match = MARKER.fullmatch(text)
    if not match:
        raise ValueError("not a marker")
    return match.group(1), b64u_decode(match.group(2))


def find_markers(text: str):
    """Yields (start, end, hint, secret) for each well-formed marker, in order."""
    for match in MARKER.finditer(text):
        try:
            secret = b64u_decode(match.group(2))
        except ValueError:
            continue
        yield match.start(), match.end(), match.group(1), secret


def signed_segments(text: str):
    """Returns ([(marker string, content)], unsigned tail)."""
    segments, previous_end = [], 0
    for start, end, _hint, _secret in find_markers(text):
        segments.append((text[start:end], text[previous_end:start]))
        previous_end = end
    return segments, text[previous_end:]


# --- lookup identifier and sealing ----------------------------------------------

HKDF_SALT = b"civic-proof/v1"
SEAL_VERSION = 1
MAX_SEALED_BYTES = 4096


def hkdf_sha256(ikm: bytes, info: bytes, length: int, salt: bytes = HKDF_SALT) -> bytes:
    prk = hmac.new(salt, ikm, hashlib.sha256).digest()
    okm, block, counter = b"", b"", 1
    while len(okm) < length:
        block = hmac.new(prk, block + info + bytes([counter]), hashlib.sha256).digest()
        okm += block
        counter += 1
    return okm[:length]


def lookup_bytes(secret: bytes) -> bytes:
    return hkdf_sha256(secret, b"lookup", 16)


def lookup_id(secret: bytes) -> str:
    return b64u(lookup_bytes(secret))


def seal_key(secret: bytes) -> bytes:
    return hkdf_sha256(secret, b"seal", 32)


MASK32 = 0xFFFFFFFF
SIGMA = struct.unpack("<4I", b"expand 32-byte k")


def _rotl(value: int, count: int) -> int:
    return ((value << count) & MASK32) | (value >> (32 - count))


def _quarter_round(s, a, b, c, d):
    s[a] = (s[a] + s[b]) & MASK32
    s[d] = _rotl(s[d] ^ s[a], 16)
    s[c] = (s[c] + s[d]) & MASK32
    s[b] = _rotl(s[b] ^ s[c], 12)
    s[a] = (s[a] + s[b]) & MASK32
    s[d] = _rotl(s[d] ^ s[a], 8)
    s[c] = (s[c] + s[d]) & MASK32
    s[b] = _rotl(s[b] ^ s[c], 7)


def _twenty_rounds(s):
    for _ in range(10):
        _quarter_round(s, 0, 4, 8, 12)
        _quarter_round(s, 1, 5, 9, 13)
        _quarter_round(s, 2, 6, 10, 14)
        _quarter_round(s, 3, 7, 11, 15)
        _quarter_round(s, 0, 5, 10, 15)
        _quarter_round(s, 1, 6, 11, 12)
        _quarter_round(s, 2, 7, 8, 13)
        _quarter_round(s, 3, 4, 9, 14)


def chacha20_block(key: bytes, counter: int, nonce12: bytes) -> bytes:
    initial = list(SIGMA) + list(struct.unpack("<8I", key)) + [counter] + list(struct.unpack("<3I", nonce12))
    state = initial[:]
    _twenty_rounds(state)
    return struct.pack("<16I", *[(a + b) & MASK32 for a, b in zip(state, initial)])


def hchacha20(key: bytes, nonce16: bytes) -> bytes:
    state = list(SIGMA) + list(struct.unpack("<8I", key)) + list(struct.unpack("<4I", nonce16))
    _twenty_rounds(state)
    return struct.pack("<8I", *(state[0:4] + state[12:16]))


def chacha20_xor(key: bytes, counter: int, nonce12: bytes, data: bytes) -> bytes:
    out = bytearray()
    for offset in range(0, len(data), 64):
        block = chacha20_block(key, counter + offset // 64, nonce12)
        out += bytes(a ^ b for a, b in zip(data[offset : offset + 64], block))
    return bytes(out)


def poly1305(key: bytes, message: bytes) -> bytes:
    r = int.from_bytes(key[:16], "little") & 0x0FFFFFFC0FFFFFFC0FFFFFFC0FFFFFFF
    s = int.from_bytes(key[16:], "little")
    accumulator, prime = 0, (1 << 130) - 5
    for offset in range(0, len(message), 16):
        chunk = int.from_bytes(message[offset : offset + 16] + b"\x01", "little")
        accumulator = (accumulator + chunk) * r % prime
    return ((accumulator + s) & ((1 << 128) - 1)).to_bytes(16, "little")


def _aead_tag(one_time_key: bytes, aad: bytes, ciphertext: bytes) -> bytes:
    def pad(data):
        return b"\x00" * (-len(data) % 16)

    return poly1305(one_time_key, aad + pad(aad) + ciphertext + pad(ciphertext) + struct.pack("<QQ", len(aad), len(ciphertext)))


def xchacha20poly1305_encrypt(key: bytes, nonce24: bytes, plaintext: bytes, aad: bytes) -> bytes:
    subkey, nonce12 = hchacha20(key, nonce24[:16]), b"\x00" * 4 + nonce24[16:]
    ciphertext = chacha20_xor(subkey, 1, nonce12, plaintext)
    return ciphertext + _aead_tag(chacha20_block(subkey, 0, nonce12)[:32], aad, ciphertext)


def xchacha20poly1305_decrypt(key: bytes, nonce24: bytes, sealed: bytes, aad: bytes) -> bytes:
    subkey, nonce12 = hchacha20(key, nonce24[:16]), b"\x00" * 4 + nonce24[16:]
    ciphertext, tag = sealed[:-16], sealed[-16:]
    if not hmac.compare_digest(tag, _aead_tag(chacha20_block(subkey, 0, nonce12)[:32], aad, ciphertext)):
        raise ValueError("authentication failed")
    return chacha20_xor(subkey, 1, nonce12, ciphertext)


def seal(secret: bytes, nonce24: bytes, plaintext: bytes) -> bytes:
    body = xchacha20poly1305_encrypt(seal_key(secret), nonce24, plaintext, lookup_bytes(secret))
    return bytes([SEAL_VERSION]) + nonce24 + body


def open_sealed(secret: bytes, sealed: bytes) -> bytes:
    if len(sealed) < 1 + 24 + 16 or len(sealed) > MAX_SEALED_BYTES or sealed[0] != SEAL_VERSION:
        raise ValueError("not a sealed proof")
    return xchacha20poly1305_decrypt(seal_key(secret), sealed[1:25], sealed[25:], lookup_bytes(secret))


# --- proof object ---------------------------------------------------------------

PRESENTATION_DOMAIN = b"civic-proof/v1/presentation\n"
PROOF_FIELDS = {"v", "canon", "claim", "issuer", "kid", "valid_from", "valid_until", "digest", "signed_on", "context", "nym", "proof"}
# Members bound by the proof itself rather than through the presentation header.
NOT_IN_HEADER = {"proof", "nym"}


def presentation_header(proof: dict) -> bytes:
    """Domain prefix followed by the RFC 8785 serialization of every field except
    `proof` and `nym`. All values are strings except the integer `v`, so sorted
    keys and minimal JSON string escaping give exactly the RFC 8785 form."""
    bound = {key: value for key, value in proof.items() if key not in NOT_IN_HEADER}
    return PRESENTATION_DOMAIN + json.dumps(bound, sort_keys=True, separators=(",", ":"), ensure_ascii=False).encode("utf-8")


# --- vector checks ---------------------------------------------------------------


def _load(name: str):
    return json.loads((HERE / name).read_text(encoding="utf-8"))


def self_test():
    # RFC 8439 section 2.5.2 (Poly1305) and draft-irtf-cfrg-xchacha-03 A.3.1.
    tag = poly1305(
        bytes.fromhex("85d6be7857556d337f4452fe42d506a80103808afb0db2fd4abff6af4149f51b"),
        b"Cryptographic Forum Research Group",
    )
    assert tag.hex() == "a8061dc1305136c6c22b8baf0c0127a9", "Poly1305 self-test"
    plaintext = (
        b"Ladies and Gentlemen of the class of '99: If I could offer you only one tip for the future, sunscreen would be it."
    )
    sealed = xchacha20poly1305_encrypt(
        bytes(range(0x80, 0xA0)), bytes(range(0x40, 0x58)), plaintext, bytes.fromhex("50515253c0c1c2c3c4c5c6c7")
    )
    assert sealed[:16].hex() == "bd6d179d3e83d43b9576579493c0e939", "XChaCha20 self-test"
    assert sealed[-16:].hex() == "c0875924c1c7987947deafd8780acf49", "XChaCha20-Poly1305 self-test"


def check_canonicalization(failures):
    vectors = _load("canonicalization.json")
    for case in vectors["cases"]:
        canonical = canonicalize(case["input"])
        if canonical != case["canonical"]:
            failures.append(f"canonicalization/{case['name']}: got {canonical!r}")
        if canonicalize(canonical) != canonical:
            failures.append(f"canonicalization/{case['name']}: not idempotent")
        if digest(case["input"]).hex() != case["digest_hex"] or b64u(digest(case["input"])) != case["digest"]:
            failures.append(f"canonicalization/{case['name']}: digest differs")
    for pair in vectors["distinct"]:
        if digest(pair["a"]) == digest(pair["b"]):
            failures.append(f"canonicalization/distinct/{pair['name']}: digests collide")
    return len(vectors["cases"]) + len(vectors["distinct"])


def check_markers(failures):
    vectors = _load("markers.json")
    for case in vectors["valid"]:
        try:
            hint, secret = parse_marker(case["marker"])
        except ValueError:
            failures.append(f"markers/valid/{case['marker']}: rejected")
            continue
        if hint != case["hint"] or secret.hex() != case["secret_hex"] or lookup_id(secret) != case["lookup_id"]:
            failures.append(f"markers/valid/{case['marker']}: fields differ")
    for case in vectors["invalid"]:
        try:
            parse_marker(case["marker"])
            failures.append(f"markers/invalid/{case['marker']!r}: accepted")
        except ValueError:
            pass
    for case in vectors["segmentation"]:
        segments, tail = signed_segments(case["text"])
        expected = [(segment["marker"], segment["content"]) for segment in case["segments"]]
        if segments != expected or tail != case["unsigned_tail"]:
            failures.append(f"markers/segmentation/{case['name']}: got {segments!r} + {tail!r}")
    return len(vectors["valid"]) + len(vectors["invalid"]) + len(vectors["segmentation"])


def check_sealing(failures):
    vectors = _load("sealing.json")
    for case in vectors["cases"]:
        _hint, secret = parse_marker(case["marker"])
        sealed = b64u_decode(case["sealed"])
        if lookup_id(secret) != case["lookup_id"] or seal_key(secret).hex() != case["seal_key_hex"]:
            failures.append(f"sealing/{case['name']}: derivation differs")
        try:
            if open_sealed(secret, sealed).decode("utf-8") != case["plaintext"]:
                failures.append(f"sealing/{case['name']}: plaintext differs")
        except ValueError as error:
            failures.append(f"sealing/{case['name']}: {error}")
        if seal(secret, bytes.fromhex(case["nonce_hex"]), case["plaintext"].encode("utf-8")) != sealed:
            failures.append(f"sealing/{case['name']}: sealing is not reproducible")
    for case in vectors["must_fail"]:
        _hint, secret = parse_marker(case["marker"])
        try:
            open_sealed(secret, b64u_decode(case["sealed"]))
            failures.append(f"sealing/must_fail/{case['name']}: opened")
        except ValueError:
            pass
    return len(vectors["cases"]) + len(vectors["must_fail"])


def check_proofs(failures):
    """Checks everything about the proof vectors that does not need BBS: each
    stored proof opens under its marker, is a well-formed proof object, and its
    digest matches the content whenever the vector says integrity holds."""
    vectors = _load("proofs.json")
    resolver = vectors["resolver"]
    checked = 0

    def proof_for(marker: str):
        _hint, secret = parse_marker(marker)
        entry = resolver.get(lookup_id(secret))
        if entry is None:
            return None
        try:
            return json.loads(open_sealed(secret, b64u_decode(entry)))
        except ValueError:
            return None

    def check(name, content, marker, expect):
        proof = proof_for(marker)
        if expect["integrity"]:
            if proof is None:
                failures.append(f"proofs/{name}: proof does not open")
                return
            if not set(proof) <= PROOF_FIELDS or proof["digest"] != b64u(digest(content)):
                failures.append(f"proofs/{name}: digest does not match the content")
            if len(b64u_decode(proof["proof"])) != 344 or len(b64u_decode(proof["nym"])) != 48:
                failures.append(f"proofs/{name}: unexpected proof or tag length")
            if proof["nym"] != expect["pseudonym"] or proof["signed_on"] != expect["signed_on"]:
                failures.append(f"proofs/{name}: tag or signing day differs from the expectation")
        elif expect["reason"] == "content_mismatch":
            if proof is None or proof["digest"] == b64u(digest(content)):
                failures.append(f"proofs/{name}: expected a digest mismatch")
        elif expect["reason"] in ("proof_not_found", "proof_unreadable"):
            if proof is not None and expect["reason"] == "proof_not_found":
                failures.append(f"proofs/{name}: expected no stored proof")

    for case in vectors["cases"]:
        if case.get("source", "resolver") == "resolver":
            check(case["name"], case["content"], case["marker"], case["expect"])
        checked += 1
    for document in vectors["documents"]:
        segments, tail = signed_segments(document["text"])
        if len(segments) != len(document["expect"]) or tail != document["unsigned_tail"]:
            failures.append(f"proofs/documents/{document['name']}: segmentation differs")
            continue
        for index, ((marker, content), expect) in enumerate(zip(segments, document["expect"])):
            check(f"documents/{document['name']}[{index}]", content, marker, expect)
        checked += 1
    for case in vectors["exported"]:
        if not case.get("expect_error") and case["expect"]["integrity"]:
            if case["proof"]["digest"] != b64u(digest(case["content"])):
                failures.append(f"proofs/exported/{case['name']}: digest does not match the content")
        if "presentation_header" in case:
            if presentation_header(case["proof"]) != case["presentation_header"].encode("utf-8"):
                failures.append(f"proofs/exported/{case['name']}: presentation header differs")
        checked += 1
    return checked


def main(argv):
    command = argv[1] if len(argv) > 1 else "check"
    if command == "canon":
        sys.stdout.write(canonicalize(sys.stdin.read()))
        return 0
    if command == "digest":
        print(b64u(digest(sys.stdin.read())))
        return 0
    if command != "check":
        print(__doc__)
        return 2
    self_test()
    failures, total = [], 0
    for check in (check_canonicalization, check_markers, check_sealing, check_proofs):
        total += check(failures)
    for failure in failures:
        print("FAIL", failure)
    print(f"{total} vectors checked, {len(failures)} failures")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
