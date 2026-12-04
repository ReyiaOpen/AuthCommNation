# Prototype acceptance criteria

The concept paper proposes seven acceptance criteria for the prototype (section
12). This page lists the evidence for each, where to find it, and what the
evidence does not show.

Run everything with `scripts/test.sh`. The browser scenarios are in
[`e2e/demo.test.mjs`](../e2e/demo.test.mjs) and run in Chromium with the real
extension against the real issuer, resolver and demo platforms.

| # | Criterion | Met | Evidence |
|---|---|---|---|
| 1 | A test credential holder can authorize a message through a browser client | Yes | Browser scenarios *enrollment issues a demo credential…*, *a holder signs a message on Chirp…*, *signing in a rich-text editor…* |
| 2 | A second independent client verifies the original content and detects a meaningful alteration | Yes, with a caveat | Browser scenario *a second, independent client (the CLI)…*; the reverse direction in *a message signed with the CLI verifies in the browser* |
| 3 | Copying text and marker between at least two supported platforms preserves verification | Yes, on demo platforms | Browser scenario *text and marker copied to a second platform still verify* |
| 4 | A copied marker on different text does not validate | Yes | Browser scenario *a copied marker on different text does not validate*; vectors `altered-word`, `marker-moved-to-other-text`, `tampered-digest` |
| 5 | The verifier distinguishes valid, invalid, unavailable and unsigned content | Yes | Browser scenarios *unsigned posts get no badge*, *editing a signed post…*, *a marker without a stored proof is unavailable, not invalid*; 35 proof vectors covering every outcome |
| 6 | No legal identity or raw CPR number is present in public proofs | Yes | Browser scenario *the published proof is sealed and reveals no identity*; Rust test `proofs_disclose_nothing_identifying_and_are_unlinkable` |
| 7 | A threat model, canonicalization test vectors and a documented path to emergency integration are delivered | Yes | [`spec/threat-model.md`](../spec/threat-model.md), [`test-vectors/`](../test-vectors/), [`spec/emergency-integration.md`](../spec/emergency-integration.md) |

## What the evidence does not show

**Criterion 1.** The credential holder is a fictional person at a mock identity
broker. No real eID is involved.

**Criterion 2.** The browser extension and the command-line client are separate
programs with separate storage, user interfaces and network code, and they run
different builds of the core (WebAssembly and native). They share the core
library's source. A fully independent implementation exists for everything except
the BBS proofs: [`test-vectors/reference.py`](../test-vectors/reference.py) was
written from the specification and agrees with the core on canonicalization,
markers, sealing and the bytes a proof binds. Writing it found one real
divergence from the specification, which is now fixed and pinned by a vector. A
second implementation of the BBS layer would be the next step.

**Criterion 3.** The two platforms are fictional and live in this repository. One
is a plain-text microblog that stores what it is given; the other is a rich-text
forum that takes the text apart into paragraphs and renders it again. They were
built to differ the way real services differ, but they are not real services. No
test has been run against an existing social platform.

**Criterion 5.** The protocol also distinguishes *expired* and *revoked*. Those
are covered by the vectors and the Rust tests but not by a browser scenario.

**Criterion 6.** By construction as well as by test: the issuer receives only a
commitment to the holder's part of the pseudonym secret, a proof discloses the
claim, the issuer, the credential's validity period and a tag for the pseudonym's
day, and the resolver stores ciphertext. What can still
identify a signer is listed in the threat model, section 4.

## Not covered by any automated test

* The extension's *Turn on for this site* flow, which needs a browser permission
  prompt, and the keyboard shortcut for signing.
* Any real website.
* Firefox. The extension is written against Manifest V3 as implemented in Chromium.
