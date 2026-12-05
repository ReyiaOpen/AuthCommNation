#!/usr/bin/env python3
"""Independent reference implementation of the non-BBS parts of Civic Proof v1.

Written from the specification in spec/protocol.md, deliberately not as a port of
the Rust core, and using only the Python standard library. It covers:

  * the text-v1 canonicalization and message digest,
  * marker parsing and the split of a text into signed segments,
  * derivation of the resolver lookup identifier and sealing key,
  * opening and creating sealed proofs (XChaCha20-Poly1305),
  * the form of a proof object and the presentation header bound into a proof,
  * storage receipts (Ed25519), which date a proof,
  * what a verifier concludes from a genuine proof and the dates around it:
    current, expired, verifiable from a storage record, or under a revoked key.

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
PROOF_REQUIRED = {"v", "canon", "claim", "issuer", "kid", "valid_from", "valid_until", "digest", "signed_on", "nym", "proof"}
PROOF_FIELDS = PROOF_REQUIRED | {"context", "scope"}
# Members bound by the proof itself rather than through the presentation header.
NOT_IN_HEADER = {"proof", "nym"}


def presentation_header(proof: dict) -> bytes:
    """Domain prefix followed by the RFC 8785 serialization of every field except
    `proof` and `nym`. All values are strings except the integer `v`, so sorted
    keys and minimal JSON string escaping give exactly the RFC 8785 form."""
    bound = {key: value for key, value in proof.items() if key not in NOT_IN_HEADER}
    return PRESENTATION_DOMAIN + json.dumps(bound, sort_keys=True, separators=(",", ":"), ensure_ascii=False).encode("utf-8")


def proof_object_problem(proof: dict):
    """Why a JSON object is not a proof object, or None if it is one."""
    if not PROOF_REQUIRED <= set(proof):
        return "a required member is missing"
    if not set(proof) <= PROOF_FIELDS:
        return "a member outside the specification"
    if "scope" in proof and proof["scope"] != "context":
        return "`scope` is \"context\" or absent"
    return None


def judge(proof: dict, policy: dict, today: str, stored_on, expected_context):
    """What a verifier reports for a proof whose BBS part is genuine and whose digest
    matches the content: (status, reason). `stored_on` is the day the verifier has
    established the proof was stored, or None. ISO dates compare as strings."""
    issuer = next((i for i in policy["issuers"] if i["id"] == proof["issuer"]), None)
    key = issuer and next((k for k in issuer["keys"] if k["kid"] == proof["kid"]), None)
    if key is None:
        return ("unavailable", "unknown_issuer")
    if proof.get("context") != expected_context:
        return ("invalid", "context_mismatch")
    if not proof["valid_from"] <= proof["signed_on"] <= proof["valid_until"]:
        return ("invalid", "signed_outside_validity")
    revoked = key.get("status") == "revoked"
    # A revoked key voids its proofs, except those stored before a dated revocation.
    if revoked and not (key.get("revoked_on") and stored_on and stored_on < key["revoked_on"]):
        return ("revoked", "key_revoked")
    if today > proof["valid_until"] or revoked:
        # The signer's own date proves nothing about time. A storage record does.
        if stored_on and stored_on <= proof["valid_until"]:
            return ("verified", "ok_historical")
        return ("expired", "credential_expired")
    return ("verified", "ok")


# --- Ed25519 verification (RFC 8032) ----------------------------------------------

_P = 2**255 - 19
_L = 2**252 + 27742317777372353535851937790883648493
_D = -121665 * pow(121666, -1, _P) % _P
_SQRT_M1 = pow(2, (_P - 1) // 4, _P)


def _recover_x(y: int, sign: int):
    if y >= _P:
        return None
    x2 = (y * y - 1) * pow(_D * y * y + 1, -1, _P) % _P
    if x2 == 0:
        return None if sign else 0
    x = pow(x2, (_P + 3) // 8, _P)
    if (x * x - x2) % _P:
        x = x * _SQRT_M1 % _P
    if (x * x - x2) % _P:
        return None
    return _P - x if (x & 1) != sign else x


def _point_decode(data: bytes):
    y = int.from_bytes(data, "little")
    x = _recover_x(y & ((1 << 255) - 1), y >> 255)
    y &= (1 << 255) - 1
    return None if x is None else (x, y, 1, x * y % _P)


def _point_add(p, q):
    a = (p[1] - p[0]) * (q[1] - q[0]) % _P
    b = (p[1] + p[0]) * (q[1] + q[0]) % _P
    c = 2 * p[3] * q[3] * _D % _P
    d = 2 * p[2] * q[2] % _P
    e, f, g, h = b - a, d - c, d + c, b + a
    return (e * f % _P, g * h % _P, f * g % _P, e * h % _P)


def _point_mul(scalar: int, point):
    result = _IDENTITY
    while scalar:
        if scalar & 1:
            result = _point_add(result, point)
        point = _point_add(point, point)
        scalar >>= 1
    return result


def _point_equal(p, q) -> bool:
    return (p[0] * q[2] - q[0] * p[2]) % _P == 0 and (p[1] * q[2] - q[1] * p[2]) % _P == 0


_IDENTITY = (0, 1, 1, 0)
_BASE = _point_decode((4 * pow(5, -1, _P) % _P).to_bytes(32, "little"))


def ed25519_verify(public: bytes, message: bytes, signature: bytes) -> bool:
    """Strict verification: canonical point encodings, S below the group order, no
    small-order public key or R, and [S]B = R + [k]A without a cofactor."""
    if len(public) != 32 or len(signature) != 64:
        return False
    a, r = _point_decode(public), _point_decode(signature[:32])
    s = int.from_bytes(signature[32:], "little")
    if a is None or r is None or s >= _L:
        return False
    if _point_equal(_point_mul(8, a), _IDENTITY) or _point_equal(_point_mul(8, r), _IDENTITY):
        return False
    k = int.from_bytes(hashlib.sha512(signature[:32] + public + message).digest(), "little") % _L
    return _point_equal(_point_mul(s, _BASE), _point_add(r, _point_mul(k, a)))


# --- storage receipts -------------------------------------------------------------

RECEIPT_DOMAIN = b"civic-proof/v1/receipt\n"
RECEIPT_FIELDS = {"v", "lookup", "sealed_sha256", "stored_on", "kid", "sig"}


def receipt_signed_bytes(receipt: dict) -> bytes:
    """Domain prefix followed by the RFC 8785 serialization of every member except `sig`."""
    bound = {key: value for key, value in receipt.items() if key != "sig"}
    return RECEIPT_DOMAIN + json.dumps(bound, sort_keys=True, separators=(",", ":"), ensure_ascii=False).encode("utf-8")


def receipt_date(receipt: dict, lookup: str, sealed: bytes, policy: dict):
    """The day a receipt shows a sealed proof to have been stored, or None when the
    receipt counts for nothing. Raises ValueError for an object that is not a receipt."""
    if set(receipt) != RECEIPT_FIELDS:
        raise ValueError("not a receipt")
    if receipt["v"] != 1 or receipt["lookup"] != lookup or receipt["sealed_sha256"] != b64u(hashlib.sha256(sealed).digest()):
        return None
    key = next((k for k in policy.get("receipt_keys", []) if k["kid"] == receipt["kid"]), None)
    # Receipts under a retired key keep counting; under a revoked key they do not.
    if key is None or key["alg"] != "Ed25519" or key.get("status", "active") == "revoked":
        return None
    try:
        public, signature = b64u_decode(key["public_key"]), b64u_decode(receipt["sig"])
    except ValueError:
        return None
    return receipt["stored_on"] if ed25519_verify(public, receipt_signed_bytes(receipt), signature) else None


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
    # RFC 8032 section 7.1, test 2.
    public = bytes.fromhex("3d4017c3e843895a92b70aa74d1b7ebc9c982ccf2ec4968cc0cd55f12af4660c")
    signature = bytes.fromhex(
        "92a009a9f0d4cab8720e820b5f642540a2b27b5416503f8fb3762223ebdb69da"
        "085ac1e43e15996e458f3613d0f11d8c387b2eaeb4302aeeb00d291612bb0c00"
    )
    assert ed25519_verify(public, b"\x72", signature), "Ed25519 self-test"
    assert not ed25519_verify(public, b"\x73", signature), "Ed25519 self-test, other message"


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
    stored proof opens under its marker, is a well-formed proof object, its digest
    matches the content whenever the vector says integrity holds, and the verdict
    that follows from the dates and the trust policy is the expected one."""
    vectors = _load("proofs.json")
    resolver = vectors["resolver"]
    policy = vectors["policy"]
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

    def check_genuine(name, content, proof, case, expect):
        """A proof the vector says is genuine and covers the content."""
        if proof_object_problem(proof) or proof["digest"] != b64u(digest(content)):
            failures.append(f"proofs/{name}: digest does not match the content")
        if len(b64u_decode(proof["proof"])) != 344 or len(b64u_decode(proof["nym"])) != 48:
            failures.append(f"proofs/{name}: unexpected proof or tag length")
        if proof["nym"] != expect["pseudonym"] or proof["signed_on"] != expect["signed_on"]:
            failures.append(f"proofs/{name}: tag or signing day differs from the expectation")
        if proof.get("scope", "day") != expect["pseudonym_scope"]:
            failures.append(f"proofs/{name}: tag scope differs from the expectation")
        verdict = judge(proof, policy, case["today"], case.get("stored_on"), case.get("expected_context"))
        if verdict != (expect["status"], expect["reason"]):
            failures.append(f"proofs/{name}: verdict {verdict}, expected {expect['status']}/{expect['reason']}")

    def check(name, content, marker, case, expect):
        proof = proof_for(marker)
        if expect["integrity"]:
            if proof is None:
                failures.append(f"proofs/{name}: proof does not open")
                return
            check_genuine(name, content, proof, case, expect)
        elif expect["reason"] == "content_mismatch":
            if proof is None or proof["digest"] == b64u(digest(content)):
                failures.append(f"proofs/{name}: expected a digest mismatch")
        elif expect["reason"] == "context_mismatch":
            # A genuine proof offered where another context, or none, is expected.
            verdict = None if proof is None else judge(proof, policy, case["today"], case.get("stored_on"), case.get("expected_context"))
            if verdict != ("invalid", "context_mismatch"):
                failures.append(f"proofs/{name}: verdict {verdict}, expected a context mismatch")
        elif expect["reason"] in ("proof_not_found", "proof_unreadable"):
            if proof is not None and expect["reason"] == "proof_not_found":
                failures.append(f"proofs/{name}: expected no stored proof")
            if proof is not None and expect["reason"] == "proof_unreadable" and proof_object_problem(proof) is None:
                failures.append(f"proofs/{name}: expected an unreadable proof")

    for case in vectors["cases"]:
        if case.get("source", "resolver") == "resolver":
            check(case["name"], case["content"], case["marker"], case, case["expect"])
        checked += 1
    for document in vectors["documents"]:
        segments, tail = signed_segments(document["text"])
        if len(segments) != len(document["expect"]) or tail != document["unsigned_tail"]:
            failures.append(f"proofs/documents/{document['name']}: segmentation differs")
            continue
        for index, ((marker, content), expect) in enumerate(zip(segments, document["expect"])):
            check(f"documents/{document['name']}[{index}]", content, marker, document, expect)
        checked += 1
    for case in vectors["exported"]:
        if bool(case.get("expect_error")) != (proof_object_problem(case["proof"]) is not None):
            failures.append(f"proofs/exported/{case['name']}: well-formedness differs from the expectation")
        if not case.get("expect_error") and case["expect"]["integrity"]:
            check_genuine(f"exported/{case['name']}", case["content"], case["proof"], case, case["expect"])
        if "presentation_header" in case:
            if presentation_header(case["proof"]) != case["presentation_header"].encode("utf-8"):
                failures.append(f"proofs/exported/{case['name']}: presentation header differs")
        checked += 1
    return checked


def check_receipts(failures):
    """Storage receipts: the signed bytes, and which receipts a verifier may rely on."""
    vectors = _load("proofs.json")
    checked = 0
    for case in vectors["receipts"]:
        name = f"receipts/{case['name']}"
        try:
            got = receipt_date(case["receipt"], case["lookup_id"], b64u_decode(case["sealed"]), vectors["policy"])
        except ValueError:
            got = ValueError
        expected = ValueError if case.get("expect_error") else case["expect_stored_on"]
        if got != expected:
            failures.append(f"{name}: got {got}, expected {expected}")
        if "signed_bytes" in case and receipt_signed_bytes(case["receipt"]) != case["signed_bytes"].encode("utf-8"):
            failures.append(f"{name}: signed bytes differ")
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
    for check in (check_canonicalization, check_markers, check_sealing, check_proofs, check_receipts):
        total += check(failures)
    for failure in failures:
        print("FAIL", failure)
    print(f"{total} vectors checked, {len(failures)} failures")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
