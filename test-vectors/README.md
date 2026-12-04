# Test vectors

These files pin the protocol in [`spec/protocol.md`](../spec/protocol.md). An
implementation that agrees on all of them interoperates with this one.

| File | Contents | Authored by |
|---|---|---|
| `canonicalization.json` | 38 inputs with their `text-v1` canonical form and digest, and 11 pairs that must not share a digest | hand, in `make_vectors.py` |
| `markers.json` | Valid and invalid markers, and texts split into signed segments | hand, in `make_vectors.py` |
| `sealing.json` | A sealed proof made by the Python reference, and blobs that must not open | `make_vectors.py` |
| `proofs.json` | A trust policy, a stand-in resolver and 35 verification cases, 5 whole documents and 4 exported proofs | `cargo run -p civic-proof-core --example make_proof_vectors` |

Three implementations read them:

* the Rust core, in `crates/civic-proof-core/tests/vectors.rs`,
* the WebAssembly build of the core, in `extension/test/vectors.test.mjs`,
* `reference.py`, an implementation written from the specification with only the
  Python standard library.

```sh
python3 test-vectors/reference.py check
```

`reference.py` covers everything except the BBS proofs: canonicalization, markers,
segmentation, key derivation, sealing and the presentation header. For the proof
vectors it therefore checks that every stored proof opens under its marker and
that digests match the content, but it cannot tell a genuine proof from a forged
one.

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

The validity dates in `proofs.json` are test data chosen to exercise expiry. They
do not follow the reference issuer's yearly schedule, which is issuer policy and
not part of the protocol.

The issuer keys in `proofs.json` are derived from seeds published in the
generator. They exist so the vectors can be reproduced and must never appear in a
real trust policy.
