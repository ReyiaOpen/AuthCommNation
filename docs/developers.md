# For developers

How to build, run and test the Civic Proof demonstrator, and what is in the
repository. For what Civic Proof is and why, start with the
[README](../README.md). Paths below are from the repository root.

> **Research prototype.** Nothing here is connected to MitID, CPR or any real
> identity system. The issuer uses a mock identity broker with fictional people
> and a signing key that is published in the source code, so every credential it
> issues is a demo credential and is labelled as such. The protocol and the code
> have not been security reviewed. Do not use it for anything real.

## What is here


| | |
|---|---|
| [`spec/protocol.md`](../spec/protocol.md) | The protocol: canonicalization, marker, proof, sealing, verification |
| [`spec/threat-model.md`](../spec/threat-model.md) | What is defended, what is not, and what is still open |
| [`spec/emergency-integration.md`](../spec/emergency-integration.md) | The path from this demonstrator to emergency communications (Reyia) |
| [`docs/acceptance.md`](acceptance.md) | The paper's prototype acceptance criteria and the evidence for each |
| [`docs/society.md`](society.md) | What it could and could not do for public debate, and the risks it brings |
| [`docs/research-database.md`](research-database.md) | A shared, anonymous record of public debate for government and researchers: the design and its limits |
| [`docs/mobile-apps.md`](mobile-apps.md) | The Android and iPhone apps: what they do, how they are built, and what has and has not been checked |
| [`docs/other-countries.md`](other-countries.md) | What another country would bring, what it could reuse, and where to hesitate |
| [`docs/mitid-integration.md`](mitid-integration.md) | What connecting to MitID would take, what sign-ins cost, and why one sign-in a year is enough |
| [`test-vectors/`](../test-vectors/) | Vectors and an independent Python reference implementation |
| `crates/civic-proof-core` | The protocol in Rust; no network I/O |
| `crates/civic-proof-wasm` | The same code as WebAssembly |
| `crates/civic-proof-mobile` | The same code for the phone apps, and the whole wallet they drive. Swift and Kotlin that call it are generated from it |
| `mobile/android` | The Android app, in Kotlin: screens and storage on top of the shared wallet ([phone apps](mobile-apps.md)) |
| `mobile/ios` | The iPhone app, in Swift: screens and storage. Its Xcode project is made from `project.yml` |
| `mobile/swift` | A Swift package: the generated Swift, the iPhone app's model, and their tests |
| `mobile/kotlin` | A Gradle project that runs the generated Kotlin against the core on the JVM |
| `crates/civic-proof-cli` | `civic-proof`: sign, verify, renew, keep a proof, withdraw, from a terminal |
| `crates/civic-proof-issuer` | Credential issuer with a **mock** identity broker; renews credentials monthly |
| `crates/civic-proof-resolver` | Stores sealed proofs so markers can stay short, and signs a receipt for the day |
| `crates/civic-proof-demo` | Two fictional platforms to post on: a microblog and a forum |
| `extension/` | Browser extension: wallet, signing and in-page verification |
| `playground/` | A single page that runs the whole flow in the browser, with an in-page mock issuer |
| [`reddit-bot/`](../reddit-bot/) | Moderator bot that checks markers in a subreddit and replies with the result |
| [`analysis/`](../analysis/) | Groups similar comments, counts the signed people behind each group, and makes anonymous records for research |
| [`reddit-devvit/`](../reddit-devvit/) | The same bot as an app for Devvit, Reddit's own app platform |
| `e2e/` | End-to-end test in a real browser |

## How it works, in more detail


A person signs in with the identity provider once a year. The issuer checks their
eligibility and signs a credential over a secret it never sees. A credential
lasts one calendar month, and the wallet fetches the next one from the issuer by
itself, without another sign-in.

To sign a message, the wallet reduces the text to a canonical form, hashes it,
and makes a zero-knowledge proof that it holds a valid credential, with the hash
bound into that proof. The proof reveals the claim ("Danish civil registration
verified"), the issuer and the month, and nothing about the holder. The proof is
encrypted under a random secret and stored at a resolver, and the secret becomes
the marker. A verifier reads the marker, fetches and opens the proof, recomputes
the hash from the text beside it, and checks the proof against the issuers it
trusts.

**One pseudonym at a time.** A credential carries a pseudonym, and a person has
exactly one. They can replace it from the start of the next month, three times a
year. Every proof shows a tag derived from it:

* On a public post the tag is the same for everything the pseudonym signs that
  day, and unrelated the next day. A platform can count a person's signed
  messages per day and limit them, and learns nothing more.
* A message can instead be bound to one platform. Its tag then stays the same
  there for as long as the pseudonym does, and means nothing anywhere else. That
  is what a dating profile, one review per product, or a ban that holds needs.

**Checkable for years.** A proof is made with a credential that expires within
the month. The resolver signs a receipt for the day it stored the proof, and that
receipt is what lets the proof verify afterwards. Anyone can keep the sealed
proof and its receipt in one small file and verify from it offline, ten years on,
with no service running.

## Run the demo


You need Rust 1.88 or newer with the `wasm32-unknown-unknown` target, Node.js 22
or newer, and Chrome or Chromium.

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130 --locked
scripts/dev.sh
```

`scripts/dev.sh` builds everything and starts the mock issuer, the resolver and
the two demo platforms. Then:

1. Open `chrome://extensions`, turn on *Developer mode*, choose *Load unpacked*
   and select `extension/dist`.
2. Click the extension's icon and choose **Get a demo credential**. Sign in as one
   of the fictional people. Two of them are refused on purpose: one has no CPR
   number, one authenticated at too low an assurance level.
3. Open the microblog at <http://localhost:8801>, write something and press
   **Sign** in the corner of the text field. A window owned by the extension shows
   exactly the text that will be signed. Approve it, then post.
4. The post shows a badge. Click it to see what was verified and what was not.
5. Use *Copy* and paste the post into the forum at <http://localhost:8802>. It
   verifies there too, although the forum stores and renders text differently.
6. Change a word, or put the marker under different text. The badge turns to
   *Does not match signed text* and shows no issuer or claim.

![The approval window](images/approve.png)

![A marker copied beneath other text does not validate](images/copied-marker.png)

The same things from a terminal, as a second client:

```console
$ civic-proof enroll --issuer http://localhost:8787 --identity anna
$ echo "Open standards are public infrastructure." | civic-proof sign > post.txt
$ civic-proof verify < post.txt
[cp1:DK:…]
  VERIFIED: Danish civil registration verified [DEMO issuer – not a real credential]; message integrity verified; legal identity not disclosed by this proof
$ sed 's/public/private/' post.txt | civic-proof verify
[cp1:DK:…]
  INVALID: the text does not match what was signed (it was altered, or the marker was copied onto other text)
```

`civic-proof` is at `target/debug/civic-proof` after a build. Exit status is 0
for verified, 1 for invalid, expired or revoked, 2 for unavailable or unsigned.

The wallet renews by itself when it is used. To look at it, or to ask for a new
pseudonym from next month:

```console
$ civic-proof status
credential: 2026-12-01 to 2026-12-31
pseudonym: 1 of the 3 allowed per calendar year
renews by itself each month until 2027-03-31; after that, sign in again
$ civic-proof renew --change-pseudonym
Credential for 2027-01-01 to 2027-01-31 stored.
It starts a new pseudonym. Until 2027-01-01 the current one stays in use.
```

A review bound to one product, with a tag that lasts there:

```console
$ echo "Good coffee, slow service." | civic-proof sign --lasting --context reviews.example/cafe-norden > review.txt
$ civic-proof verify --context reviews.example/cafe-norden < review.txt
```

Keeping a proof, and checking it years later without the resolver:

```console
$ civic-proof export "[cp1:DK:…]" > bundle.json
$ civic-proof verify-exported --bundle bundle.json --today 2036-12-05 < post.txt
VERIFIED: Danish civil registration verified [DEMO issuer – not a real credential]; message integrity verified; the proof was recorded on 2026-12-05, while its credential (valid until 2026-12-31) was current
```

## Playground


`scripts/build-playground.sh` builds a self-contained page into `playground/dist/`
that runs the whole flow in one browser tab: enrollment, signing, checking, and
what each party ends up holding. Its date can be moved forward a month at a time
to watch the credential renew and a pseudonym change, a message can be bound to
a dating site or a review page, and a reader can keep a copy and check it ten
years later. The cryptography is the same core compiled to WebAssembly; the
issuer and the proof store are simulated in the page. Serve the three files from
any static web server.

## Tests


```sh
scripts/test.sh            # everything
scripts/test.sh --no-e2e   # without the browser test
```

| Suite | What it shows |
|---|---|
| `cargo test --workspace` | 80 tests: protocol behaviour, the published vectors, property tests, the issuer's rules on pseudonyms and renewal, resolver rules, the vector method, and the wallet the phone apps drive, one of them against a running issuer and proof store |
| `python3 test-vectors/reference.py check` | An implementation written from the specification agrees on all 170 vectors |
| `npm test` in `extension/` | The WebAssembly build agrees on the same vectors |
| `e2e/demo.test.mjs` | 18 scenarios in Chromium with the real extension, issuer and resolver |
| `e2e/playground.test.mjs` | 9 scenarios driving the playground page |
| `npm test` in `reddit-bot/` | 48 tests of the Reddit bot, against a local stand-in for Reddit's API |
| `npm test` in `analysis/` | 21 tests of the similar-comment analysis and the research records |
| `npm test` in `reddit-devvit/` | 11 tests of the Devvit app, against stand-ins for Devvit's clients |
| `scripts/test-mobile-bindings.sh` | Drives the shared wallet from Kotlin (6 tests, on the JVM) and from Swift (10 tests, 4 of them of the iPhone app's model), against a stand-in issuer and against a running issuer and proof store. Needs Gradle, and a Swift toolchain for the Swift part |
| `scripts/build-android.sh` | 6 tests of the Android app: 4 of its model and 2 that draw and tap its screens on this computer. Then Android's lint, and the app built into an installable file. Needs the Android SDK and NDK |
| `scripts/build-ios.sh` | Builds the iPhone app for the simulator. Needs a Mac |

The browser tests need Playwright (`npm install` in `e2e/`, then
`npx playwright install chromium`).

## Known limits


The full list is in the [threat model](../spec/threat-model.md). The ones that
matter most:

* No real identity provider, and a public demo issuer key.
* No independent review of the protocol, the cryptographic library or the code.
* A page can imitate the extension's badge. The extension's own popup has a
  paste-and-check that a page cannot draw into.
* The credential is kept in extension storage without hardware protection. A
  copied credential works until the end of its month.
* The issuer hears from every wallet once a month, and keeps its ledger in
  memory: restarting the demo issuer forgets every enrollment.
* A proof verifies years later only if someone kept it, and the day in its
  receipt is the resolver's word. Neither the proofs nor the receipts would
  survive a large quantum computer.
* A person banned on a platform can come back under a new pseudonym, three times
  a year.
* Messages bound to one platform work in the core, the command-line client and
  the playground. The browser extension and the Reddit bots only make and read
  public posts so far.
* Time is simulated in every test. Nothing has been run across a real month
  boundary.
* A resolver that chose to log could tie the network address that uploaded a
  proof to the public message. No proxying is implemented.
* Tested only against the two demo platforms here, not against real services.
  Platforms that rewrite text, for example by shortening links, will break
  verification by design.
* Only text is covered: no images, attachments or link targets.
* The phone apps have never been run on a phone. The Android app is built; the
  iPhone app's screens have never been compiled. Neither asks for a fingerprint
  or a face before signing.
