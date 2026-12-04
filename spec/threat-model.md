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
   identity, and must not make two of their messages linkable to each other or to
   their enrollment, beyond what the platform and the text already reveal.
3. **The standing of everyone else.** People who do not or cannot sign must not be
   made to look suspect. A failure of infrastructure must not look like forgery.
4. **The holder's control.** Nothing is signed without the holder's approval of
   the exact text.

## 2. Who is trusted for what

| Party | Trusted to | Not trusted to |
|---|---|---|
| Identity broker and issuer | Enroll only eligible people; keep the signing key secret; apply the validity schedule | Stay ignorant of who enrolled (it knows); link enrollments to messages (it should not be able to) |
| Resolver | Stay available; report the day a proof was first stored | Read proofs; learn who said what; decide validity |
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
| F14 | Have the resolver backdate a proof so an expired credential reads as historically valid | Open | Clients trust the resolvers named in their policy for the storage day. There is no independent timestamp. |
| F15 | Weakness in the cryptographic construction or its implementation | Open | BBS and blind BBS are Internet-Drafts. The library has not been audited for this use, and neither has this composition. |

## 4. Identifying or tracking the signer

Unlinkability here is a property of the proof values only. It is a design goal
that has been tested at that level, and nothing more. Since proofs carry a
pseudonym tag for their signing day, it also has one deliberate exception, P2.

| # | Threat | Status | Control and remainder |
|---|---|---|---|
| P1 | The proof reveals who signed | Addressed | A proof discloses the claim, issuer, key and the credential's validity dates. No name, CPR number, eID identifier or account. A test inspects published proofs for the test identity's data. |
| P2 | Two proofs from one credential are linked by their contents | By design within one day; addressed beyond it | Every proof carries a tag shared by all messages the same pseudonym signs that day, so that platforms can count them. Anyone can link those messages, on any platform. Tags of different days, of a person's different pseudonyms, and of different application contexts are unrelated, and each proof is otherwise freshly randomized. A person who needs two same-day activities kept apart has to use two pseudonyms. |
| P3 | The issuer links a proof to an enrollment | Reduced | Issuance is blind: the issuer never sees the holder secret or the final signature, and keeps neither commitments nor signatures. It is not contacted at signing or verification. It still knows who enrolled and when. |
| P4 | Small anonymity set | Open | The set is everyone who enrolled with the same issuer, claim and validity period. Early on, or for a rare claim, that is few people. One period per calendar year makes it as large as the schedule allows: everyone who enrolled that year. |
| P5 | The resolver learns who said what | Reduced | It stores ciphertext under an identifier derived one-way from the marker's secret, records only the storage day and keeps no access log. But anyone who sees a published marker can compute its identifier, and a resolver that chose to log could tie the network address that uploaded an entry to the public message. No proxy, batching or oblivious relay is implemented. |
| P6 | The resolver learns who reads what | Open | A lookup tells the resolver that some address is looking at a given marker. The extension caches results; that is all. |
| P7 | Guessing short messages from stored digests | Addressed | Digests are inside the sealed proof. Someone with only the resolver's data cannot test guesses. Someone with the marker has the message anyway. |
| P8 | Timing correlation between enrollment, upload and posting | Open | The proof carries a day, not a time. A network observer, or a resolver and platform comparing notes, can still correlate by time. |
| P9 | The platform account, writing style or the content itself identifies the signer | Out of scope | The protocol adds no identifier. It removes none either. |
| P10 | A lasting identifier that tracks a person | Addressed | There is none. The only shared value is the day tag, which changes every day and differs per pseudonym and per application context. The cost is that the protocol cannot show that two voices are two people (A2). |
| P11 | A public, permanent record of who authorized what | Reduced | Proofs are not published in a log. A signer can withdraw a proof with a token only they hold; the resolver then answers "withdrawn" and keeps nothing but the reservation. Copies already fetched cannot be recalled. |

## 5. Abuse of credentials

| # | Threat | Status | Control and remainder |
|---|---|---|---|
| A1 | Theft of the credential from the device | Open | The extension keeps the credential in extension storage without hardware protection or a passphrase. Malware with access to the browser profile can copy it and sign until it expires, which with yearly validity is up to fifteen months. This is the main cost of the long period. |
| A2 | One person appearing as many, or flooding a platform with verified messages | Reduced | A credential is one pseudonym and the issuer gives a person at most five a year. The day tag lets a platform count each pseudonym's signed messages and limit them, so one person is bounded at five times the platform's daily limit. Within that bound one person's pseudonyms are indistinguishable from several people's. |
| A12 | Dating a signature to another day to get a fresh tag and escape the count | Reduced | The tag is scoped to the date the signer states, so a platform counts a proof only if that date is the day it received the message. Anything else is shown with its date and not counted, and signed-only threads refuse it. A message first published on another platform that same day cannot be told apart from one posted only here, which is harmless: it counts here too. |
| A3 | Lending, selling or sharing a credential | Open | Nothing prevents it, and a shared credential lasts until it expires, up to fifteen months. |
| A4 | A credential outliving the holder's eligibility | Reduced | Credentials last at most fifteen months and there is no per-credential revocation. That is tolerable for civil registration, which almost never changes, and not for claims that do. |
| A5 | Issuer key compromise | Reduced | The policy can mark a key revoked, after which its proofs read `revoked`. Proofs made with a stolen key before that are indistinguishable from honest ones. |
| A6 | Signing without the holder's approval | Reduced | Every signature needs a click in a window the extension owns, which shows the exact text and enables its button after a short delay. The page's own scripts cannot click it, and a synthetic click on the in-page Sign control is ignored. A user who approves without reading is not protected. |
| A7 | A page gets a signature on text other than what the user sees in the compose field | Reduced | The approval window shows the text that will be signed, as text. If the draft changed while it was open, the marker is not inserted. If a page publishes other text with the marker anyway, it fails verification. |
| A8 | A malicious page drives the wallet through the content script | Reduced | From a content script the wallet accepts only requests to open an approval window, to canonicalize and to verify. Everything else is accepted only from the extension's own pages. Content scripts run only on the two demo platforms and on sites the user enabled. |
| A9 | A compromised extension or dependency | Open | It would hold the credential and could sign anything. Controls today are a small permission set, no remote code and a strict content security policy. Signed, reproducible releases and dependency review are not in place. |
| A10 | Flooding the resolver | Open | Uploads are unauthenticated and limited only by a size cap and a total entry cap. There is no rate limiting. |
| A11 | Squatting on a marker's storage slot | Addressed | The slot is derived from a 128-bit secret that is public only once the message is. Entries are write-once and withdrawn slots stay reserved. |

## 6. Harm to people who are not signing

| # | Threat | Status | Control and remainder |
|---|---|---|---|
| E1 | Unsigned text is treated as suspect | Reduced | Clients show nothing at all beside unsigned text. `unverified` and `unavailable` are distinct from `invalid` in the protocol and in every client here. How platforms and readers come to treat the absence of a marker is beyond the protocol. |
| E2 | An outage makes honest messages look forged | Addressed | Unreachable, missing, withdrawn and unreadable proofs are all `unavailable`. |
| E3 | "Verified" is read as "true", "Danish" or "a real person typed this" | Reduced | Labels are fixed by the claim registry, each with a statement of what it does not establish, shown in the details panel. The misunderstanding is still likely. |
| E4 | People without a CPR number or eID are excluded | Out of scope for the protocol | Signing is voluntary and the protocol adds nothing to unsigned speech. Whether that holds in practice is a policy question. |

## 7. Not done, and needed before any real deployment

* An independent review of the protocol, the cryptographic profile and the code.
* Integration with an authorized eID broker under its terms, replacing the mock.
* Protection of issuer keys, key ceremonies, and a governed, signed trust policy.
* Hardware-backed or passphrase-protected credential storage, user presence, recovery.
* Network privacy toward the resolver, and resolver operations: retention, abuse limits, deletion duties.
* A data-protection impact assessment and a rights-impact assessment.
* Accessibility review of the signing and verification interfaces.
* Signed, reproducible extension releases.
