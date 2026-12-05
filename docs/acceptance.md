# Prototype acceptance criteria

The concept paper proposes seven acceptance criteria for the prototype (section
12). This page lists the evidence for each, where to find it, and what the
evidence does not show.

Run everything with `scripts/test.sh`. The browser scenarios are in
[`e2e/demo.test.mjs`](../e2e/demo.test.mjs) and run in Chromium with the real
extension against the real issuer, resolver and demo platforms.

The demonstrator has since grown past the paper's seven criteria. The second
table lists what was added and the evidence for it.

| # | Criterion | Met | Evidence |
|---|---|---|---|
| 1 | A test credential holder can authorize a message through a browser client | Yes | Browser scenarios *enrollment issues a demo credential…*, *a holder signs a message on Chirp…*, *signing in a rich-text editor…* |
| 2 | A second independent client verifies the original content and detects a meaningful alteration | Yes, with a caveat | Browser scenario *a second, independent client (the CLI)…*; the reverse direction in *a message signed with the CLI verifies in the browser* |
| 3 | Copying text and marker between at least two supported platforms preserves verification | Yes, on demo platforms | Browser scenario *text and marker copied to a second platform still verify* |
| 4 | A copied marker on different text does not validate | Yes | Browser scenario *a copied marker on different text does not validate*; vectors `altered-word`, `marker-moved-to-other-text`, `tampered-digest` |
| 5 | The verifier distinguishes valid, invalid, unavailable and unsigned content | Yes | Browser scenarios *unsigned posts get no badge*, *editing a signed post…*, *a marker without a stored proof is unavailable, not invalid*; 58 proof vectors covering every outcome |
| 6 | No legal identity or raw CPR number is present in public proofs | Yes | Browser scenario *the published proof is sealed and reveals no identity*; Rust test `proofs_disclose_nothing_identifying_and_are_unlinkable` |
| 7 | A threat model, canonicalization test vectors and a documented path to emergency integration are delivered | Yes | [`spec/threat-model.md`](../spec/threat-model.md), [`test-vectors/`](../test-vectors/), [`spec/emergency-integration.md`](../spec/emergency-integration.md) |

## Added since: pseudonyms, renewal and the long term

| Property | Evidence |
|---|---|
| A credential lasts one calendar month and the wallet renews it without a sign-in | Issuer tests `one_credential_a_month_and_the_pseudonym_continues`, `a_wallet_left_unused_picks_up_in_the_current_month`; browser scenario *a wallet renews without a sign-in…*, which renews over HTTP against the running issuer |
| One pseudonym at a time; a change starts next month; three a year | Issuer tests `a_pseudonym_can_be_changed_from_the_next_month_three_a_year`, `a_change_at_the_turn_of_the_year_is_the_new_years_first`, `signing_in_again_starts_a_new_pseudonym_next_month_and_retires_the_old_wallet` |
| A wallet that changes pseudonym without asking is found out | Issuer test `a_wallet_that_changes_pseudonym_without_asking_is_found_out_at_the_next_renewal`; core test `the_issuer_sees_at_renewal_whether_the_pseudonym_is_still_the_same` |
| The yearly sign-in keeps the pseudonym | Issuer test `a_pseudonym_outlives_the_yearly_sign_in`; the same browser scenario |
| A platform can count one pseudonym's messages per day | Core tests on the day tag; vectors `pseudonym-same-day`, `pseudonym-next-day`, `tampered-pseudonym-other-day`; Reddit bot tests of the daily limit |
| A platform can ask for an identity that lasts there and nowhere else | Vectors `lasting-tag`, `lasting-tag-next-month`, `lasting-tag-other-context`, `tampered-scope-removed`; playground scenarios *a review is bound to its product…* and *a dating profile keeps one tag…* |
| The tag a wallet shows its issuer cannot be obtained by a platform | Core test of the reserved context at every signing entry point |
| What verified once verifies ten years later, offline | Core test `what_verified_once_still_verifies_ten_years_later`; browser scenario *ten years on, the archived bundle still verifies with no service running*; vectors `ten-years-later`, `stored-on-the-last-day-of-validity`, `stored-the-day-after-validity` |
| A receipt cannot be forged, redated or reused | 11 receipt vectors, checked by the Rust core, the WebAssembly build and the Python reference's own Ed25519 |
| Revoking an issuer key keeps the proofs stored before the revocation | Vectors `revoked-key-stored-before-revocation`, `revoked-key-stored-on-the-revocation-day` |

What this evidence does not show:

* Time is simulated. No test waits for a month to turn. The issuer's rules are
  tested with dates passed in, the playground has a page date that can be moved,
  and the browser scenario renews for the coming month, which the issuer allows at
  any time. The extension's own renewal when a new month begins has not been run
  across a real month boundary.
* The ten-year tests change the date the verifier is told. They show that the
  rules allow verification after ten years. They cannot show that the keys will
  be kept listed, that the bundle will be kept, or that the cryptography will
  still be sound (see [protocol, section 11](../spec/protocol.md)).
* Lasting tags are implemented in the core, the command-line client and the
  playground. The browser extension and the Reddit bots do not use them yet.
* The issuer's ledger lives in memory. Restarting the demo issuer forgets every
  enrollment, and wallets then start a new pseudonym at their next sign-in.

## Added since: similar comments and records for research

| Property | Evidence |
|---|---|
| The same text gives the same vector and fingerprint everywhere | `analysis` test *the same text gives the same vector and fingerprint everywhere*, with pinned values |
| Reworded copies are grouped, other subjects are not, in English and Danish | `analysis` tests *reworded copies are alike…* and *similar comments are grouped…* |
| The people behind a group are counted, and a copied signed post counts once | `analysis` test *similar comments are grouped, and the signed people behind each group are counted* |
| Grouping works as comments arrive, counts a comment once, and forgets after the window | `analysis` tests in `live.test.mjs` |
| What is kept for grouping holds no text and no author | `analysis` test *what is remembered holds no text and no author*; Reddit bot test *what the bot keeps for this holds no text and no author* |
| A research record holds no text, name, account, marker or tag, and relates nothing across days or databases | `analysis` tests in `research.test.mjs` |
| The bot tells moderators about many similar comments, says nothing in public, and names nobody | Reddit bot tests in `similar.test.mjs` |

What this evidence does not show: every comment in these tests is made up. The
method has not been tried on real debate, where people write more variously
than a test does. The built-in vector compares words, and a test states that it
misses a true paraphrase. No database exists, and no one has assessed whether
the records are anonymous in the legal sense.

## Added since: the phone apps

| Property | Evidence |
|---|---|
| The vector method in the shared core gives the same values as the JavaScript one | Core tests in `similar.rs`, with the same pinned values as the `analysis` tests |
| A wallet works with nothing but the phone: a demo credential, a signature, a check, and a refusal of an altered text | Wallet test `the_built_in_demo_signs_and_checks_with_nothing_but_the_phone` |
| It survives a restart, renews by itself in a new month, and what it signed last month still verifies | Wallet test `a_demo_wallet_survives_a_restart_and_renews_by_itself` |
| A demo message sent together with its proof is checked on another phone, and only that message: an altered text, another message's proof, a damaged proof or none at all do not pass | Wallet test `a_demo_message_sent_with_its_proof_is_checked_on_another_phone`; the same from Kotlin and Swift; Android screen test *a message from another phone is checked when its proof came with it* |
| A damaged wallet is never silently replaced by an empty one | Wallet test `withdrawing_starting_over_and_a_damaged_wallet`; the same in the tests of both apps' models |
| A connected wallet signs in through the issuer's page and back to the app's address, stores its proof, and is checked by the command-line client, and the other way round | Wallet test `a_connected_wallet_works_with_the_real_issuer_proof_store_and_other_clients`, against the running issuer and proof store |
| A code never exists without its stored proof | The same test: with the proof store gone, signing fails and nothing is recorded |
| The issuer sends a phone back only to the app's own address | Issuer test `redirect_uri_allowlist` |
| The same wallet works when driven from Kotlin and from Swift, with the storage written in that language | 6 Kotlin tests in `mobile/kotlin` and 6 Swift tests in `mobile/swift`, run by `scripts/test-mobile-bindings.sh` against a running issuer and proof store |
| Each app's model, which is the app without its screens, signs, checks, reopens and recovers | 4 tests in `mobile/android`, 4 in `mobile/swift` (`CivicProofKitTests`) |
| The Android app's screens do what they should: nothing is signed before the exact text is approved, a signed message checks as verified and is marked as a demo, an altered one is refused | 3 tests in `mobile/android` (`ScreensTest`) that draw and tap the real screens on a computer |
| The Android app builds, with the core for three kinds of phone processor inside | `scripts/build-android.sh`: lint without findings and an installable file |
| The Android app runs on Android: the core loads, the wallet is kept under the Keystore across a restart, and the ways in from other apps work | One run by hand on an emulated Android 14 phone, driven through `adb`, before proofs could be sent along. Not an automated test |
| The iPhone app builds, with the core for phones and the simulator inside | The GitHub workflow *Phone apps*, on a Mac: `scripts/build-ios.sh` builds the app for the simulator |
| All of the above also holds on machines other than the one it was written on | The same workflow runs the Kotlin and Swift tests on Linux and on a Mac |

What this evidence does not show: **neither app has been on a real phone, and
the iPhone app has never been started.** The tests of the apps' models and of
the Android screens run on a computer, with the phone's secure storage replaced
by memory. The one run on an emulated Android phone was done by hand, on a very
slow emulator. The iPhone app's screens and its Keychain storage have been
compiled and have never run. The sign-in has been tested without a browser.
Nothing asks for a fingerprint or a face before signing. The TestFlight workflow
has never been run.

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
claim, the issuer, the credential's validity period and a pseudonym tag for the
day or for one platform, and the resolver stores ciphertext. What can still
identify a signer is listed in the threat model, section 4.

## Not covered by any automated test

* The extension's *Turn on for this site* flow, which needs a browser permission
  prompt, and the keyboard shortcut for signing.
* Any real website.
* Anything on a phone.
* Firefox. The extension is written against Manifest V3 as implemented in Chromium.
