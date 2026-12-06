# Threat model

**Draft 0.1, for the Stage 1 demonstrator.** This is the analysis the design was
built against, written down so that it can be attacked. It is not an audit. No one
outside the project has reviewed the protocol or the code.

It covers the protocol in [`protocol.md`](protocol.md) and the reference
implementation in this repository: core library, browser extension, command-line
client, issuer and resolver. Each threat is marked:

* **Addressed** — the design prevents it and a test demonstrates that.
* **Reduced** — there is a control, with a stated remainder.
* **Open** — known and not solved in this version.

## 1. What is being protected

1. **The meaning of "verified".** A reader who sees a verified result must be able
   to rely on two facts and no more: the text shown is the text that was
   authorized, and the authorizer held a credential for the stated claim from an
   issuer the reader's client trusts.
2. **The signer's pseudonymity.** Signing must not reveal the signer's legal
   identity, and must not make their messages linkable to each other or to their
   enrollment beyond the links the design states: one pseudonym's public messages
   of one day, and one pseudonym's messages for one platform that asked for a
   lasting identity.
3. **The standing of everyone else.** People who do not or cannot sign must not be
   made to look suspect. A failure of infrastructure must not look like forgery.
4. **The holder's control.** Nothing is signed without the holder's approval of
   the exact text.
5. **The record.** What verified once must keep verifying after the credential,
   the pseudonym and the wallet are gone, and must not start verifying after the
   fact for a proof that did not exist in time.

## 2. Who is trusted for what

| Party | Trusted to | Not trusted to |
|---|---|---|
| Identity broker and issuer | Enroll only eligible people; keep the signing key secret; apply the validity schedule; hold a person to one pseudonym at a time and the yearly limit | Stay ignorant of who enrolled or when a wallet renews (it knows); link enrollments to messages (it should not be able to) |
| Resolver | Stay available; state truthfully, in a signed receipt, the day a proof was first stored; keep its receipt key secret | Read proofs; learn who said what; decide validity |
| Platform | Nothing | Preserve text, markers or layout |
| The page a message appears on | Nothing | Leave the extension's interface alone or describe it honestly |
| Reader's client | Run the verification honestly and show its result faithfully | — |
| Signer's client | Protect the credential; show the text it signs | — |
| Network observer | Nothing | — |

The verifier's trust policy is the root of trust. Whoever controls the policy a
client uses controls what that client calls verified.

## 3. Forging or misattributing a verified result

| # | Threat | Status | Control and remainder |
|---|---|---|---|
| F1 | Copy a genuine marker beneath different text | Addressed | The proof authorizes one digest. The result is `invalid`, and no issuer, claim or date is shown beside the text. |
| F2 | Edit a signed message after publication | Addressed | Same. Any change to a visible character changes the digest; changes that `text-v1` absorbs are exactly the listed white-space and normalization differences. |
| F3 | Add text before or inside a signed statement | Addressed | A marker covers everything back to the previous marker or the start, so the addition is part of the content and breaks it. |
| F4 | Add unsigned text after the marker and have it read as signed | Reduced | Text after the last marker is outside every proof. The extension underlines the covered text. A reader who looks only at the badge can still be misled by a sentence placed after it. |
| F5 | Change the claim, issuer, dates or context of a genuine proof | Addressed | Every member of the proof object is inside the proof's presentation header; unknown members are rejected. |
| F6 | Re-point a genuine proof to another digest | Addressed | The digest is in the presentation header. |
| F7 | Present a proof from an unknown or self-made issuer | Addressed | Issuer, key and claim must be in the trust policy; otherwise the result is `unavailable`, never `verified`. |
| F8 | Mint credentials under the demo issuer's public key | Accepted for the demo | The key is derived from a seed in the source so that the demo is reproducible. The policy marks the issuer `demo` and clients must label every such result. This issuer must never appear in a production policy. |
| F9 | Replay a statement made in one setting into another | Reduced | A proof bound to a context is rejected everywhere else, and an ordinary proof is rejected where a context is required. An ordinary public statement can be reposted anywhere and still verifies: that is portability, and the proof never says who posted it. Readers may still assume it does. |
| F10 | Quote part of a statement | Addressed | A partial quotation is different content and fails. |
| F11 | Make text look different from what is signed using invisible, bidirectional or look-alike characters | Reduced | The digest covers code points, so signer and reader are bound to the same ones. The signing client warns about invisible and bidirectional characters before approval. Look-alike letters from other scripts are not flagged. Fonts and rendering differ between devices. |
| F12 | Draw a fake "verified" badge on a page | Open | A page can imitate the extension's badge pixel for pixel; a closed shadow root keeps the page out of the real one but does not stop imitation. The toolbar popup, which a page cannot draw into, offers a paste-and-check. Trustworthy in-page indication needs browser or platform support. |
| F13 | Have the resolver return something else | Addressed | The lookup identifier is authenticated data of the seal, so another marker's proof does not open. Whatever a resolver returns, the result is `unavailable` at worst; a property test checks that arbitrary resolver data never yields `invalid` or `verified`. |
| F14 | Have the resolver backdate a proof so that an expired or stolen credential reads as historically valid | Open | A verifier relies on a storage day only from a receipt signed by a key in its policy, bound to the exact sealed bytes and lookup identifier. That stops everyone except the resolver itself and a thief of its key. There is no independent timestamp. |
| F15 | Weakness in the cryptographic construction or its implementation | Open | BBS, blind BBS and the pseudonym extension are Internet-Drafts. The library has not been audited for this use, and neither has this composition. |
| F16 | Forge, redate or reuse a receipt | Addressed | A receipt is an Ed25519 signature over its own fields. A changed day, a receipt offered for other bytes or another identifier, an unlisted key and a revoked key all yield no storage day, and the proof then reads `expired`. Vectors cover each. |
| F17 | Pass a bare storage date to a verifier | Addressed | A verifier whose policy lists receipt keys ignores the unsigned `X-Stored-On` header. |
| F18 | An old proof stops verifying because its issuer or resolver moved to new keys | Reduced | Keys that stop signing are listed as `retired` and keep verifying what they signed. A revoked issuer key with a stated day keeps the proofs stored before it. This depends on the policy's maintainers keeping old keys listed. |
| F19 | A proof becomes unverifiable because the resolver is gone or the signer withdrew it | Reduced | Anyone who holds the marker can keep the sealed proof and its receipt, and verify from that copy offline. Nobody is obliged to. A proof that only the resolver held is lost with it. |
| F20 | The cryptography is broken years later, and old proofs can be forged with old dates | Open | A forged proof would still need a receipt from the time. A forged receipt needs the resolver key or a break of Ed25519. Neither BBS nor Ed25519 resists a large quantum computer. |

## 4. Identifying or tracking the signer

Unlinkability here is a property of the proof values only. It is a design goal
that has been tested at that level, and nothing more. It rests on the decisional
Diffie-Hellman assumption in the group the tags live in. Proofs carry a pseudonym
tag, so it also has two deliberate exceptions, P2 and P10.

| # | Threat | Status | Control and remainder |
|---|---|---|---|
| P1 | The proof reveals who signed | Addressed | A proof discloses the claim, issuer, key and the credential's validity dates. No name, CPR number, eID identifier or account. A test inspects published proofs for the test identity's data. |
| P2 | Two proofs from one pseudonym are linked by their contents | By design within one day; addressed beyond it | Every public proof carries a tag shared by all messages the same pseudonym signs that day, so that platforms can count them. Anyone can link those messages, on any platform. Tags of different days and of different application contexts are unrelated, and each proof is otherwise freshly randomized. A person has one pseudonym at a time, so two same-day public activities cannot be kept apart. |
| P3 | The issuer links a proof to an enrollment | Reduced | Issuance is blind: the issuer never sees the holder's part of the pseudonym secret or the final signature. It is not contacted at signing or verification. It knows who enrolled, sees each wallet once a month, and at each renewal sees a tag that is scoped to the issuer and matches no tag shown anywhere else. |
| P4 | Small anonymity set | Open | The set is everyone who holds a credential from the same issuer for the same claim and month. Early on, or for a rare claim, that is few people. One period per calendar month for everybody makes it as large as the schedule allows. |
| P5 | The resolver learns who said what | Reduced | It stores ciphertext under an identifier derived one-way from the marker's secret, records only the storage day and keeps no access log. But anyone who sees a published marker can compute its identifier, and a resolver that chose to log could tie the network address that uploaded an entry to the public message. No proxy, batching or oblivious relay is implemented. |
| P6 | The resolver learns who reads what | Open | A lookup tells the resolver that some address is looking at a given marker. The extension caches results; that is all. |
| P7 | Guessing short messages from stored digests | Addressed | Digests are inside the sealed proof. Someone with only the resolver's data cannot test guesses. Someone with the marker has the message anyway. |
| P8 | Timing correlation between enrollment, upload and posting | Open | The proof carries a day, not a time. A network observer, or a resolver and platform comparing notes, can still correlate by time. |
| P9 | The platform account, writing style or the content itself identifies the signer | Out of scope | The protocol adds no identifier. It removes none either. |
| P10 | A lasting identifier that tracks a person | By design on one platform; addressed across platforms | A platform that asks for it sees one tag per pseudonym for as long as the pseudonym lasts. That is what one profile per person, one review per product and a ban that holds require. The tag is scoped to that platform's context: two platforms, or two products, see unrelated tags and cannot join them. The person ends the link by changing pseudonym. The signing client must show the context before approval. |
| P11 | A public, permanent record of who authorized what | Reduced | Proofs are not published in a log. A signer can withdraw a proof with a token only they hold; the resolver then answers "withdrawn" and keeps nothing but the reservation. Copies already fetched cannot be recalled, and a kept copy still verifies. Long-term verifiability and withdrawal pull in opposite directions; this design lets the signer empty the resolver and no more. |
| P12 | A platform obtains the tag a wallet shows its issuer, and the two compare notes | Addressed | Renewal proofs use a context reserved for the protocol. A wallet refuses to sign under any context beginning `civic-proof/` when asked by a platform or a user. A test covers every signing entry point. |
| P13 | Two platforms choose the same context string and join their users | Open | Nothing ties a context to the platform that uses it. A context should start with a domain the platform controls; no client enforces that yet. |
| P14 | The issuer learns usage patterns from renewals | Reduced | It sees that a wallet renewed and when, once a month. It does not see whether, where or how much the wallet signs. Renewals are not proxied or batched. |
| P15 | A platform asks for a lasting tag where a day tag would do | Open | The signing client shows the binding in the approval window. Nothing stops a platform from making signing conditional on it. |

## 5. Abuse of credentials

| # | Threat | Status | Control and remainder |
|---|---|---|---|
| A1 | Theft of the credential from the device | Reduced | The extension keeps the wallet in extension storage without hardware protection or a passphrase. Malware with access to the browser profile can copy it. A copied credential signs until the end of its month. A copied wallet can also renew, in competition with the real one: only one of them gets each month's credential, and the other's renewal is refused. The person ends it by signing in again, which retires the old token. Nothing alerts them, and until then the thief speaks under the person's pseudonym. |
| A2 | One person appearing as many, or flooding a platform with verified messages | Reduced | A person holds one valid pseudonym on any day. The day tag lets a platform count its signed messages and limit them, so one person is bounded at the platform's daily limit. Over a year a person can appear under at most three pseudonyms on one platform, one after another. |
| A12 | Dating a signature to another day to get a fresh tag and escape the count | Reduced | The tag is scoped to the date the signer states, so a platform counts a proof only if that date is the day it received the message. Anything else is shown with its date and not counted, and signed-only threads refuse it. A message first published on another platform that same day cannot be told apart from one posted only here, which is harmless: it counts here too. |
| A3 | Lending, selling or sharing a credential | Reduced | Nothing prevents it. A shared credential lasts until its month ends, and whoever shares a wallet shares the one pseudonym, the daily limit and every lasting identity with it. |
| A4 | A credential outliving the holder's eligibility | Reduced | A credential lasts a month, but eligibility is checked only at sign-in, once per enrollment period of up to fifteen months, and there is no per-credential revocation. That is tolerable for civil registration, which almost never changes, and not for claims that do. An issuer told of a change could stop renewing; the reference issuer has no such input. |
| A5 | Issuer key compromise | Reduced | The policy can mark a key revoked, after which its proofs read `revoked`, except those a receipt shows were stored before the stated day of revocation. Proofs made with a stolen key before that day and stored in time are indistinguishable from honest ones. |
| A6 | Signing without the holder's approval | Reduced | Every signature needs a click in a window the extension owns, which shows the exact text and enables its button after a short delay. The page's own scripts cannot click it, and a synthetic click on the in-page Sign control is ignored. A user who approves without reading is not protected. |
| A7 | A page gets a signature on text other than what the user sees in the compose field | Reduced | The approval window shows the text that will be signed, as text. If the draft changed while it was open, the marker is not inserted. If a page publishes other text with the marker anyway, it fails verification. |
| A8 | A malicious page drives the wallet through the content script | Reduced | From a content script the wallet accepts only requests to open an approval window, to canonicalize and to verify. Everything else is accepted only from the extension's own pages. Content scripts run only on the two demo platforms and on sites the user enabled. |
| A9 | A compromised extension or dependency | Open | It would hold the credential and could sign anything. Controls today are a small permission set, no remote code and a strict content security policy. Signed, reproducible releases and dependency review are not in place. |
| A10 | Flooding the resolver | Open | Uploads are unauthenticated and limited only by a size cap and a total entry cap. There is no rate limiting. |
| A13 | A wallet changes pseudonym without asking, to get more than its share | Reduced | The issuer cannot see a change when it happens, because issuance is blind. It sees it at the wallet's next renewal, when the tag the wallet shows no longer matches. The change is then counted, or the renewal refused. The gain is at most one month of one extra pseudonym, after which the wallet is cut off until the person signs in again. |
| A14 | Evading a ban by changing pseudonym | Reduced | A lasting tag holds until the person changes pseudonym, which is possible from the next month and three times a year. A platform that needs more than that needs something this protocol does not give. |
| A15 | Theft or guessing of a renewal token | Reduced | A token is 32 random bytes and is sent only to the issuer. Without the wallet's latest credential it renews nothing: every renewal needs a proof made with that credential over a fresh challenge. |
| A16 | A malicious issuer hands one person several pseudonyms, or tracks one | Open | The issuer is trusted for the limits it enforces. It can issue more than the rules allow. It cannot compute a holder's tags, because it never learns the holder's part of the secret. |
| A11 | Squatting on a marker's storage slot | Addressed | The slot is derived from a 128-bit secret that is public only once the message is. Entries are write-once and withdrawn slots stay reserved. |

## 6. Harm to people who are not signing

| # | Threat | Status | Control and remainder |
|---|---|---|---|
| E1 | Unsigned text is treated as suspect | Reduced | Clients show nothing at all beside unsigned text. `unverified` and `unavailable` are distinct from `invalid` in the protocol and in every client here. How platforms and readers come to treat the absence of a marker is beyond the protocol. |
| E2 | An outage makes honest messages look forged | Addressed | Unreachable, missing, withdrawn and unreadable proofs are all `unavailable`. |
| E3 | "Verified" is read as "true", "Danish" or "a real person typed this" | Reduced | Labels are fixed by the claim registry, each with a statement of what it does not establish, shown in the details panel. The misunderstanding is still likely. |
| E4 | People without a CPR number or eID are excluded | Out of scope for the protocol | Signing is voluntary and the protocol adds nothing to unsigned speech. Whether that holds in practice is a policy question. |

## 7. Analysis and research data

Comparing comments for similarity, and collecting records of them for research,
happens beside the protocol ([protocol, section 12](protocol.md),
[database design](../docs/research-database.md)). It adds threats of its own.

| # | Threat | Status | Control and remainder |
|---|---|---|---|
| R1 | A signer supplies a false vector to escape comparison | Addressed | The vector is not part of a proof. Whoever compares computes it from the text. |
| R2 | One person's comments are linked across days by how they write | Open | The day tag stops linking by proof. It cannot stop linking by style, and the texts are public. The built-in vector follows subject matter, and the tools here offer no comparison of authors. A language model can do it, with or without this project. |
| R3 | The text is recovered from a stored vector | Reduced | Tools and records keep vectors without text. A vector of a short text can confirm a guess at what it said. Vectors are to be treated like the comments they come from. |
| R4 | A research record is matched to a public proof, or to another database | Addressed | Tags and markers enter a record only as keyed hashes under the database's secret. A test checks that two databases produce unrelated values. |
| R5 | A lasting tag lets a database follow a person for months | Addressed | The tag is hashed together with the day, so a record relates nothing across days, whichever kind of tag it came from. |
| R6 | A small group in a published total points to a known person | Open | Leaving out groups below a fixed size is part of the design and is not built. |
| R7 | The database is used to find and watch dissent | Open | It holds no text, no identity and nothing past a day, which limits what can be done with it. Who operates it and who may query it is a political decision that no design settles. |
| R8 | "Similar" is read as "coordinated", and honest people are treated as a campaign | Reduced | The bot's alert names a pattern and nobody, goes to moderators only, and removes nothing. Its wording is tested. People agree with each other, and a tool cannot tell agreement from organisation among real people. |
| R9 | An attacker floods a community with unsigned comments to bury or fake a group | Reduced | Signed and unsigned comments are always counted apart, and people are counted only among signed ones. Any total that mixes them can be distorted. |
| R10 | The moderator alert becomes a way to act against a view | Open | It is off by default and reports only. What moderators do with a report is theirs to decide. |
| R11 | The platform that supplies records links them to accounts | Out of scope | A platform already knows which account posted what. The records add nothing to that, and the database receives no accounts. |
| R12 | Records without names are still personal data | Open | Comments on politics reveal opinions, and European law protects those specially for as long as a record can be linked to a person. No assessment has been made. |
| R13 | A device sends a false vector for its own message, to hide it from a group or to push it into one | Reduced | Addressed for public posts, where anyone can recompute the vector from the text. Where the text is not shared, nobody can check. A record from a device can carry the proof for the message, so one person still counts as one person, whatever vectors they send. Marking such records as coming from the writer is designed and not built. |
| R14 | Contributing a record from a phone shows the receiver the phone's network address, close to the time of posting | Open | Contribution is the holder's choice and off by default. Sending later, and through a relay, is designed and not built. No phone app exists yet. |
| R15 | Computing vectors on the device grows into examining everything a person writes | Addressed in the rules, open in practice | A wallet computes a vector only for a text its holder chose to sign and post, and sends one nowhere without the holder's choice ([protocol, section 12](protocol.md)). Nothing technical stops a different app from doing more. That is a matter for law and for review of the apps. |
| R16 | A proof store that receives vectors groups the sealed proofs it holds by subject | Addressed | A vector is never sent to a proof store. The store sees sealed data and a lookup id, as before. |

## 8. Phone apps

The Android and iPhone apps ([phone apps](../docs/mobile-apps.md)) are a third
kind of wallet beside the browser extension and the command-line client. They
share the core, so sections 3 to 6 apply to them. This is what differs.

| # | Threat | Status | Control and remainder |
|---|---|---|---|
| P1 | Theft of the wallet from the phone | Reduced | The wallet is encrypted on the device: under an Android Keystore key, or in the iPhone Keychain, readable only while the phone is unlocked. It is left out of backups and transfers. Code running as the app can still use it, and a copied credential signs until the end of its month (A1). |
| P2 | Someone with the unlocked phone signs as its owner | Open | The approval screen is the only step. Neither app asks for a fingerprint, a face or the passcode before signing. |
| P3 | Another app takes the answer to a sign-in | Addressed | A phone lets any app claim the address the issuer redirects to. The one-time code that arrives there is useless without the code verifier, which only the wallet that started the sign-in holds. The wallet also forgets a sign-in as soon as any answer to it arrives. |
| P4 | Another app drives the wallet through the text menu or the share button | Reduced | Text that arrives that way is only shown. Nothing is signed without the approval screen, which shows the exact text. An app that draws over the screen could mislead the tap. No protection against overlays is set. |
| P5 | The built-in demo is mistaken for the real thing | Reduced | Its issuer key is published, so anyone can make its credentials, and anyone can make a "verified" demo message. Every result from it is marked as a demo, and its issuer is in no other client's trust policy. A demo proof leaves the phone only when its owner sends it along with a message, and only another wallet in the built-in demo uses it. The marking is the only thing a screenshot of the app carries. |
| P10 | A proof sent along with a message is swapped, altered or forged | Addressed | A proof is opened only by the code of its own message, and is then verified like one from a resolver: against the text and against the issuer's key. One that does not open is ignored, and the message shows as not checkable. The day in the receipt that comes with it is signed with the demo store's published key, so in the demo it proves nothing, like the rest of the demo. A connected wallet does not use proofs that come along. |
| P6 | A connected wallet is pointed at a hostile issuer or proof store | Reduced | The addresses are typed by the person. The wallet accepts a credential only if it verifies under the trust policy shipped with the app, so a hostile issuer cannot issue one. A hostile proof store can refuse, withhold or log, as any resolver can (section 4). |
| P7 | Interception of a connected wallet's connections | Reduced | Connections are verified against a list of certificate authorities carried in the core, not the phone's own. An address beginning `http://` is accepted, for trying the apps against servers on one's own network, and is not protected at all. A real deployment has to refuse it. |
| P8 | The list of signed messages on the phone is read | Open | The wallet keeps the first words of each signed message so that a proof can be withdrawn. Anyone who opens the unlocked app sees them. |
| P9 | The apps themselves are altered or wrong | Open | Neither app has been reviewed, and neither has been run on a real phone. Releases are not signed or reproducible. |

## 9. Not done, and needed before any real deployment

* An independent review of the protocol, the cryptographic profile and the code.
* Integration with an authorized eID broker under its terms, replacing the mock.
* Protection of issuer keys, key ceremonies, and a governed, signed trust policy.
* Hardware-backed or passphrase-protected credential storage, user presence, recovery.
* For the phone apps: a run on real phones, a fingerprint, face or passcode check before signing, refusing unprotected addresses, and a review of both apps.
* Network privacy toward the resolver, and resolver operations: retention, abuse limits, deletion duties.
* Independent evidence of time for receipts, such as a transparency log, and a plan for keeping old proofs sound as algorithms age.
* A rule for naming contexts, so that a lasting identity belongs to one platform.
* Durable, protected storage for the issuer's ledger, which this prototype keeps in memory.
* For any shared research database: an independent operator, published access rules, a rule for leaving out small groups, and a data-protection assessment.
* A data-protection impact assessment and a rights-impact assessment.
* Accessibility review of the signing and verification interfaces.
* Signed, reproducible extension releases.
