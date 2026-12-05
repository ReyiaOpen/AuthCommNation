# Test vectors

These files pin the protocol in [`spec/protocol.md`](../spec/protocol.md). An
implementation that agrees on all of them interoperates with this one.

| File | Contents | Authored by |
|---|---|---|
| `canonicalization.json` | 38 inputs with their `text-v1` canonical form and digest, and 11 pairs that must not share a digest | hand, in `make_vectors.py` |
| `markers.json` | Valid and invalid markers, and texts split into signed segments | hand, in `make_vectors.py` |
| `sealing.json` | A sealed proof made by the Python reference, and blobs that must not open | `make_vectors.py` |
| `proofs.json` | A trust policy, a stand-in resolver, 58 verification cases, 5 whole documents, 7 exported proofs and 11 storage receipts | `cargo run -p civic-proof-core --example make_proof_vectors` |

Three implementations read them:

* the Rust core, in `crates/civic-proof-core/tests/vectors.rs`,
* the WebAssembly build of the core, in `extension/test/vectors.test.mjs`,
* `reference.py`, an implementation written from the specification with only the
  Python standard library.

```sh
python3 test-vectors/reference.py check
```

`reference.py` covers everything except the BBS proofs: canonicalization, markers,
segmentation, key derivation, sealing, the form of a proof object, the
presentation header, storage receipts (with its own Ed25519 verification) and the
verdict that follows from a genuine proof, the dates and the trust policy. For the
proof vectors it therefore checks that every stored proof opens under its marker,
that digests match the content, that each receipt counts or does not as expected,
and that expiry, storage in time and dated revocation lead to the expected status.
It cannot tell a genuine proof from a forged one.

What the proof vectors cover beyond the basic outcomes:

* **Day tags.** The same pseudonym on the same day, on the next day, and another
  pseudonym; a borrowed tag and a tag moved to another day.
* **Lasting tags.** One pseudonym reviewing one product in December and again in
  January with the next month's credential, the same pseudonym on another
  product, another pseudonym on the same product, a review moved to another
  product or shown as a public post, and a proof relabelled from one kind of tag
  to the other.
* **Time.** A credential lasts one month in these vectors. Cases dated later
  verify only with a storage day, up to ten years on, and the boundary days are
  pinned on both sides.
* **Revocation.** A revoked issuer key with a stated day: proofs stored before it
  survive, proofs stored on or after it do not. A retired key verifies as before.
* **Receipts.** A genuine receipt with the exact bytes its signature covers;
  retired, revoked and unlisted keys; a changed day or key identifier; a receipt
  offered for other bytes or another identifier; malformed receipts.

## Adding a vector

For canonicalization, markers and segmentation, add a case to the tables at the
top of `make_vectors.py`. Write the expected result by hand from the
specification; do not paste the output of an implementation. Then run

```sh
python3 test-vectors/make_vectors.py
```

which fills in digests and identifiers, and refuses to write anything if the
reference implementation disagrees with what you wrote. The Rust and WebAssembly
tests pick the new case up on their next run.

Proof vectors contain randomized proofs, so regenerating `proofs.json` changes
every proof in it. Regenerate only when the protocol changes.

The validity dates in `proofs.json` follow the reference issuer's schedule of one
calendar month per credential. The schedule is issuer policy and not part of the
protocol.

The issuer and receipt keys in `proofs.json` are derived from seeds published in
the generator. They exist so the vectors can be reproduced and must never appear
in a real trust policy.
