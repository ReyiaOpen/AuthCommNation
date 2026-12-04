# Civic Proof protocol, version 1

**Draft 0.1 — research prototype.** This document describes what the code in this
repository implements. It has not been security reviewed, the cryptographic profile
has not been independently assessed, and the wire format may change without notice.
Do not rely on it for anything that matters.

Civic Proof lets a person attach, to one individual message, evidence that the
holder of a nationally issued credential authorized exactly that text. The evidence
travels with the text as a short marker and can be checked by anyone, on any
platform, without the platform's help and without revealing who the holder is.

```text
I think Denmark needs a broader discussion about digital sovereignty.

[cp1:DK:7kF9mX2pQ8vL4sT6zR2AQA]
```

Sections 2 to 8 are normative for implementations that want to interoperate with
this one. The test vectors in [`test-vectors/`](../test-vectors/) pin every rule in
them. Sections 9 and 10 describe the reference issuer and resolver.

## 1. What a proof says

A proof that verifies establishes two things:

1. **Integrity.** The text it covers is, after canonicalization, exactly the text
   that was authorized.
2. **Credential-holder authorization.** Whoever authorized it held a credential
   from an issuer in the verifier's trust policy, attesting one named claim, for
   example `DK_CPR_REGISTERED`.

It also carries one deliberate link:

3. **The pseudonym's day.** A credential is one *pseudonym*, and a person can hold
   only a few (five a year at the reference issuer). Every proof shows a tag that
   is the same for all messages that pseudonym signs on the same day. A platform
   can therefore count how many signed messages one pseudonym posts in a day, and
   limit them. Section 6 defines the tag.

It establishes nothing else. It does not say who the holder is, that the holder
typed the text, that a human wrote it, that the text is true, or who posted,
reposted or quoted it. Tags from different days are unrelated, and so are the tags
of a person's different pseudonyms: beyond one pseudonym's single day, proofs
cannot be linked to each other or to the enrollment by their contents.

### Roles

| Role | Does | Learns |
|---|---|---|
| Identity broker | Authenticates the person with the national eID | Who enrolled |
| Issuer | Checks eligibility, issues a credential | Who enrolled and when; nothing about later messages |
| Holder (wallet) | Keeps the credential, authorizes messages | Everything about its own messages |
| Resolver | Stores sealed proofs so markers can stay short | Ciphertext, an opaque identifier, the day of storage |
| Platform | Carries the text and marker like any other text | What it already knows about its user |
| Verifier | Checks a marker against the text beside it | The claim, the issuer, a coarse signing date |

The issuer is never contacted when a message is signed or verified.

## 2. Conventions

* Text is Unicode, encoded as UTF-8 wherever bytes are needed.
* **base64url** means the URL-safe alphabet of RFC 4648 section 5 without padding.
  Decoders must reject padding, characters outside the alphabet and encodings whose
  unused trailing bits are not zero.
* **Dates** are UTC calendar days written `YYYY-MM-DD`. The protocol carries no time
  of day anywhere.
* Every hash and key derivation is domain separated with an ASCII label that starts
  with `civic-proof/v1`.
* JSON objects defined here are closed: a receiver must reject an object that has a
  member this document does not define.

## 3. Canonicalization: `text-v1`

Platforms change text in ways readers do not notice: they convert line endings,
trim lines, collapse blank lines, turn spaces into no-break spaces and recompose
accented letters. `text-v1` removes exactly these differences and nothing else.

Given a Unicode string:

1. Convert it to Normalization Form C.
2. Treat each of these as a line break: CR LF as a pair, and CR, LF, U+000B, U+000C,
   U+0085, U+2028 and U+2029 on their own.
3. Replace every horizontal white-space character with U+0020. The horizontal
   white-space characters are the Unicode `White_Space` characters that are not in
   step 2: U+0009, U+0020, U+00A0, U+1680, U+2000 to U+200A, U+202F, U+205F and U+3000.
4. Within each line, collapse runs of U+0020 to one and remove them from the start
   and the end.
5. Drop lines that are now empty and join the rest with U+000A. The result has no
   leading or trailing line break.

The **message digest** is

```text
SHA-256( "civic-proof/v1/text-v1\n" || UTF-8(canonical text) )
```

A canonical text must not be empty and must not exceed 65 536 bytes; such text
cannot be signed.

Everything not listed above is significant, including letter case, punctuation,
digits, the difference between a space and a line break, emoji and their joiners
and variation selectors, and every invisible or direction-changing character.
Canonicalization is NFC, not NFKC: ligatures, fullwidth letters and superscripts
are not folded. Look-alike characters from different scripts stay different.

Invisible and bidirectional control characters are deliberately kept. Removing
them could change the meaning of text in scripts that need them, and silently
repairing text is the one thing a canonicalization must not do. They cannot be
used to alter a signed message, because any change breaks the digest. They could
be used to trick a signer into authorizing text that renders differently
elsewhere, so a signing client should warn before approval when the text contains
bidirectional controls (U+061C, U+200E, U+200F, U+202A to U+202E, U+2066 to
U+2069), invisible characters (U+00AD, U+034F, U+180E, U+200B, U+2060 to U+2064,
U+FEFF), tag characters outside an emoji flag sequence, or other control
characters.

### What `text-v1` does not cover

Only text is authenticated. Images, video, link previews, the target of a link,
the account name, the time of posting and the platform are outside the proof. If a
platform rewrites text in a way `text-v1` does not absorb, for example by
shortening a URL, expanding a mention or truncating a long post, verification
fails with a content mismatch. That is the intended behaviour: a verifier reports
the mismatch and never guesses.

## 4. Marker

```abnf
marker = "[cp1:" [ hint ":" ] secret "]"
hint   = 2%x41-5A                        ; ISO 3166-1 alpha-2, upper case
secret = 22( ALPHA / DIGIT / "-" / "_" ) ; base64url of 16 bytes
```

`cp1` is the marker format version. The **reference secret** is 16 random bytes. It
is not a signature: it is the capability from which a verifier derives where the
proof is stored and how to open it (section 7).

The **hint** is optional and never trusted. It tells a reader which country's
scheme to expect before any check has run. The jurisdiction a client displays
always comes from the verified proof; a hint that disagrees with it produces a
warning.

A client that creates markers should draw secrets until the encoding contains only
letters and digits. `-` and `_` are valid in a marker and verifiers must accept
them, but some platforms treat them as formatting or word boundaries. This costs
about one bit of the secret's 128.

### What a marker covers

A marker authenticates the text between the previous well-formed marker, or the
start of the message, and itself. Text after the last marker is not authenticated.
Strings that look like a marker but do not match the grammar are ordinary text.

So a message can hold several signed statements, for example a quotation and a
reply, each checked on its own:

```text
<statement A> [cp1:DK:…A…]

<statement B> [cp1:DK:…B…]
<unsigned tail>
```

Anything placed before a signed statement inside the same message becomes part of
what its marker covers, and makes it fail. A client that verifies text on a web
page therefore has to decide where "the message" begins. The browser extension
here tries the marker's enclosing elements from the innermost outwards and reports
the first extent that verifies; a platform with native support would know its own
message boundaries.

A verifier must show which text a marker covered, not just a badge.

## 5. Credential

The credential is a BBS signature over the BLS12-381 curve with the SHA-256
ciphersuite. This implementation uses the `zkryptium` library, version 0.9, which
states that it follows `draft-irtf-cfrg-bbs-signatures-15` and, for blind
issuance, `draft-irtf-cfrg-bbs-blind-signatures-05`. Both are Internet-Drafts, not
standards.

The signed messages are:

| # | Message | Chosen by | In proofs |
|---|---|---|---|
| 0 | the schema string `civic-proof/credential/v1` | issuer | disclosed |
| 1 | the claim identifier | issuer | disclosed |
| 2 | `valid_from` | issuer | disclosed |
| 3 | `valid_until` | issuer | disclosed |
| 4 | the pseudonym secret | holder and issuer together, blind | hidden |

Each message is the UTF-8 or raw bytes shown, mapped to a scalar by the
ciphersuite's hash-to-scalar message mapping. The BBS header binds the issuer and
key:

```text
"civic-proof/v1/credential-header\n" || len32(issuer) || issuer || len32(kid) || kid
```

where `len32` is the byte length as a 4-byte big-endian integer.

**Blind issuance.** Issuance follows the pseudonym extension of blind BBS,
`draft-irtf-cfrg-bbs-per-verifier-linkability-05`, also an Internet-Draft. The
holder picks a random scalar, commits to it, and sends only the commitment with
its proof of correctness. A commitment to exactly one such scalar is 144 bytes; an
issuer must reject any other length before doing group operations. The issuer
picks its own random scalar, signs the commitment together with messages 0 to 3,
and returns the signature and its scalar. The **pseudonym secret** is the sum of
the two. The issuer never learns it, so the issuer's records are not enough to
present anyone's credential; and the holder cannot choose it, so nobody can aim
for a particular pseudonym. The holder must verify the returned signature against
the trust policy before using it.

**One credential is one pseudonym.** How many a person may hold is the issuer's
issuance limit. The reference issuer allows five per person and validity period.
A wallet that enrolls again receives a new, unrelated pseudonym.

**Anonymity set.** Messages 0 to 3 are the only credential data a proof discloses,
so they must be identical for as many holders as possible. An issuer must use a
fixed schedule of validity periods rather than per-person dates. The reference
issuer uses one period per calendar year: a credential is valid from 1 January of
the year it is issued in to 31 March of the following year, so everyone who
enrolls in the same year is indistinguishable. During the first quarter two
periods are current at once.

**Lifetime.** A credential is renewed by enrolling again, once a year: any time in
the first quarter, before the previous one lapses. Someone who first enrolls late
in a year renews in the following first quarter and yearly after that. The period
is the issuer's policy and may differ by claim; a year suits an attribute that
almost never changes, such as civil registration, and would be far too long for a
role. There is no per-credential revocation in version 1, so a credential that is
copied or shared stays usable until it expires, up to fifteen months (section 11).

## 6. Proof object

```json
{
  "v": 1,
  "canon": "text-v1",
  "claim": "DK_CPR_REGISTERED",
  "issuer": "demo-issuer.civic-proof.example",
  "kid": "demo-2026",
  "valid_from": "2026-01-01",
  "valid_until": "2027-03-31",
  "digest": "jFlTgy0AMRP03l4BnsTs0bcp54r4rcIx0kt-e19sD-Y",
  "signed_on": "2026-12-04",
  "nym": "<base64url, 48 bytes>",
  "proof": "<base64url, 344 bytes>"
}
```

| Member | Meaning |
|---|---|
| `v` | Protocol version, the integer 1 |
| `canon` | Canonicalization of the content, `text-v1` |
| `claim` | Claim identifier (credential message 1) |
| `issuer`, `kid` | Issuer and issuer key, as in the trust policy |
| `valid_from`, `valid_until` | The credential's validity (messages 2 and 3) |
| `digest` | Message digest of section 3, base64url |
| `signed_on` | The day of signing, as stated by the signer |
| `context` | Optional. An application context the proof is bound to; see below |
| `nym` | The pseudonym tag for the signing day, base64url; see below |
| `proof` | The BBS proof, base64url |

The proof is a zero-knowledge proof of knowledge of a credential signature, with
messages 0 to 3 disclosed and the pseudonym secret hidden, and of the fact that
`nym` was computed from that same secret. Its **presentation header** is

```text
"civic-proof/v1/presentation\n" || JCS(proof object without the members "proof" and "nym")
```

where JCS is the JSON Canonicalization Scheme of RFC 8785: members ordered by key,
no white space, minimal string escaping. For the example above:

```text
civic-proof/v1/presentation
{"canon":"text-v1","claim":"DK_CPR_REGISTERED","digest":"jFlT…D-Y","issuer":"demo-issuer.civic-proof.example","kid":"demo-2026","signed_on":"2026-12-04","v":1,"valid_from":"2026-01-01","valid_until":"2027-03-31"}
```

Because the digest and every other member are inside the presentation header, and
`nym` is the pseudonym the proof is about, the proof is one statement: *the holder
of a credential with these attributes, whose tag for this day is `nym`, authorizes
this digest*. It is not a credential proof placed next to a separately signed
hash, and no member can be changed, added or removed afterwards.

### The pseudonym tag

`nym` is a pseudonym in the sense of the per-verifier-linkability draft: a point
of the curve computed from the credential's pseudonym secret and a *scope*, 48
bytes in compressed form. The scope is

```text
"civic-proof/v1/pseudonym\n" || signed_on                       ; ordinary message
"civic-proof/v1/pseudonym\n" || signed_on || "\n" || context    ; proof bound to a context
```

It follows that:

* proofs made with the same credential on the same day carry the same tag;
* proofs from different days, or from different credentials, carry unrelated tags,
  and nothing short of the pseudonym secret links them;
* a proof bound to a context is tagged inside that context, so an incident report
  cannot be linked to the same pseudonym's public messages, nor to its reports in
  another incident;
* a tag cannot be borrowed from another pseudonym, forged, or moved to another
  day: any of these makes the proof fail.

**Counting.** A platform that wants to know how many signed messages a pseudonym
posts in a day counts the messages it receives per tag. It must count a proof only
if `signed_on` is the day the platform received the message, because the scope is
the date the signer states: a signer could otherwise date a message to another
day and obtain a fresh tag. A message whose signing day is not its posting day,
such as an older statement quoted later, is still verified; it just is not one of
that day's. With at most five pseudonyms per person, a platform that allows *n*
signed messages per pseudonym a day bounds one person at *5n*.

**What this costs.** Before this tag existed no two proofs could be linked. Now
all of a pseudonym's public messages of one day can be, on whatever platform they
appear. A person who wants to keep two activities apart on the same day uses two
pseudonyms.

The serialized proof is the blind-proof encoding of the blind signatures draft: an
8-byte length, then three G1 points and six scalars. It is always 344 bytes; a
verifier must reject any other length before parsing.

Each proof is freshly randomized. `signed_on` is a day, not a timestamp, so that
it does not help correlate a proof with network activity.

### Context

A proof with a `context` member is bound to one application context, for example
an incident or a session, and must only be accepted by a verifier that expects
exactly that string. A proof without `context` is an ordinary public message and
must be rejected where a context is expected. This prevents a statement made in
one setting from being replayed into another. A context is 1 to 256 bytes and
contains no control characters. See
[`emergency-integration.md`](emergency-integration.md).

## 7. Sealed proofs

A proof is too long to put in a message, so it is stored at a **resolver** and the
marker carries a reference. The resolver must not become a registry of who said
what, so the proof is sealed under the marker's secret before it is stored.

With HKDF-SHA-256, salt `civic-proof/v1` and the 16-byte reference secret as input
keying material:

```text
lookup = HKDF(info = "lookup", length 16)
key    = HKDF(info = "seal",   length 32)
```

The **lookup identifier** is `base64url(lookup)`. The **sealed proof** is

```text
0x01 || nonce (24 random bytes) || XChaCha20-Poly1305(key, nonce, proof object JSON, aad = lookup)
```

and must not exceed 4096 bytes.

Whoever can read a marker can fetch and open its proof, which is the audience the
proof is meant for. Whoever has only the resolver's data learns neither the
issuer, the claim, the dates nor the digest, and so cannot test guesses of short
messages against stored digests. Because the lookup identifier is authenticated
as associated data, a resolver cannot answer one marker with another marker's
proof.

A proof object can also be handed over in the clear alongside the message
(*exported*), for use without a resolver.

### Resolver interface

| Request | Result |
|---|---|
| `PUT /v1/proofs/{lookup}` with the sealed proof as body | `201`; `409` if the identifier is taken |
| `GET /v1/proofs/{lookup}` | `200` with the sealed proof; `404` unknown; `410` withdrawn |
| `DELETE /v1/proofs/{lookup}` with `X-Delete-Token` | `204` |

* Entries are write-once. A stored proof cannot be replaced.
* On upload the client may send `X-Delete-Token-Hash`, the base64url SHA-256 of a
  token it keeps. Presenting the token later withdraws the proof. The identifier
  stays reserved so that nothing else can ever be attached to the old marker.
* A `GET` response carries `X-Stored-On`, the UTC day the entry was first stored.
  A resolver records nothing finer than the day, keeps no access log and does not
  record client addresses.

## 8. Verification

Verification is a total function: every input produces exactly one status.

| Status | Meaning |
|---|---|
| `verified` | Integrity and the claim validate under the verifier's policy |
| `invalid` | The proof or its binding to the content fails |
| `expired` | The proof is genuine and covers the content, but the credential is no longer current and nothing shows the proof existed in time |
| `revoked` | The proof is genuine, but the issuer key is revoked |
| `unavailable` | The proof, or the trust material to check it, could not be obtained or read |
| `unverified` | The content carries no marker |

`unavailable` and `unverified` say nothing against the content and must never be
presented as fraud.

Given the content, a marker, what the resolver returned, a trust policy, today's
date and, optionally, the resolver's `stored_on` date and an expected context:

1. Resolver answered *not found*, *withdrawn* or could not be reached:
   `unavailable` (`proof_not_found`, `proof_withdrawn`, `resolver_unreachable`).
2. The sealed proof does not open under the marker, or what opens is not a proof
   object: `unavailable` (`proof_unreadable`). This is not `invalid`: a faulty or
   malicious resolver must not be able to make an honest message look forged.
3. `v`, `canon` or `claim` is not supported: `unavailable` (`unsupported`).
4. The issuer or key is not in the trust policy: `unavailable` (`unknown_issuer`).
5. The issuer is not accredited for the claim: `invalid` (`claim_not_accredited`).
6. The BBS proof does not verify: `invalid` (`bad_proof`).
7. The digest of the content differs from `digest`: `invalid` (`content_mismatch`).
8. `context` differs from the expected context, in either direction: `invalid`
   (`context_mismatch`).
9. `signed_on` lies outside `valid_from` to `valid_until`: `invalid`
   (`signed_outside_validity`).
10. The issuer key is revoked: `revoked` (`key_revoked`).
11. Today is after `valid_until`: if the resolver's `stored_on` is on or before
    `valid_until`, `verified` (`ok_historical`); otherwise `expired`
    (`credential_expired`).
12. Otherwise `verified` (`ok`).

**Attributes follow integrity.** The claim, issuer, jurisdiction, dates and
pseudonym tag are reported only if steps 1 to 9 passed. A genuine marker copied beneath other text
yields `content_mismatch` and nothing more, so that it cannot lend that text an
issuer's name.

**Time.** `signed_on` is the signer's statement and proves nothing about time. The
only evidence that a proof predates the end of its credential is the resolver's
storage day, which is why step 11 uses it. A client must show the difference
between "verified" and "verified, credential since expired".

### What a client must show

* The claim's registered label, unchanged (section 9), and what it does not imply.
* Which text the marker covered.
* A clear demo label for results from an issuer the policy marks as `demo`.
* For anything but `verified`, the reason, in terms that do not accuse.

A signing client must show the exact text to be authorized, obtain an explicit
approval for each signature, and sign exactly what it showed. If the draft changed
in the meantime, it must not attach the marker.

## 9. Trust policy and claims

A verifier accepts only issuers, keys and claims listed in its trust policy:

```json
{
  "version": 1,
  "issuers": [{
    "id": "demo-issuer.civic-proof.example",
    "name": "Civic Proof demo issuer (mock identities)",
    "jurisdiction": "DK",
    "demo": true,
    "claims": ["DK_CPR_REGISTERED"],
    "keys": [{ "kid": "demo-2026", "alg": "BBS-BLS12-381-SHA-256", "public_key": "<base64url, 96 bytes>", "status": "active" }]
  }],
  "resolvers": ["http://localhost:8788"]
}
```

A key's `status` is `active`, `retired` (no longer issues; its proofs remain
acceptable) or `revoked`. How a policy is published, signed, updated and governed
is outside version 1; the prototype bundles one file.

A claim identifier names exactly one attestation. Clients must use the registered
label and must not paraphrase it into something stronger.

| Identifier | Label | Attests | Does not establish |
|---|---|---|---|
| `DK_CPR_REGISTERED` | Danish civil registration verified | An authorized identity source attested that the holder has a Danish CPR number | Citizenship, current residence, or who the holder is |
| `DK_EID_AUTHENTICATED` | Danish eID authenticated | The holder authenticated with a recognized Danish eID at the issuer's stated assurance level | Civil registration, citizenship, residence, or who the holder is |

## 10. Reference issuer

The reference issuer exists to make the rest demonstrable. Its identity broker is a
**mock** with fictional test people; it is not connected to MitID, and its signing
key is derived from a seed published in the source code. Its trust policy entry is
therefore marked `demo`.

It follows the shape of an OpenID Connect authorization-code flow with PKCE, as an
authorized MitID broker would be used:

1. The wallet opens `GET /authorize` with `redirect_uri`, `state` and a
   `code_challenge`. Only extension pages are accepted as redirect targets.
2. The person signs in with the broker.
3. The issuer redirects back with a one-time `code`.
4. The wallet posts `{ code, code_verifier, request }` to `POST /credential`,
   where `request` is the blind commitment, and receives the signature.

The issuer refuses an assurance level below *substantial* and identities without
the attested attribute. To cap the number of pseudonyms per person it keeps, per
validity period, a counter under a salted hash of the broker's subject identifier,
and nothing else: no commitments, no signatures. The default cap is five.

## 11. Open questions

These are known gaps, not oversights to be discovered later.

* **Review.** The construction, its composition with sealing, and the library
  underneath have not been reviewed. The BBS documents are drafts.
* **Credential revocation.** Version 1 can revoke an issuer key but not one
  person's credential. With yearly validity a copied credential stays usable for
  up to fifteen months. Hardware-bound storage or a privacy-preserving status
  mechanism is needed before that is acceptable in production.
* **Trusted time.** A resolver's storage day is the only time evidence, and a
  verifier has to trust the resolver for it.
* **Same-day linkage across platforms.** The tag's scope is the day, not the
  day and the platform, so one pseudonym's messages on two platforms on the same
  day share a tag. Scoping it to a platform as well would remove that, and needs
  an agreed way to name platforms.
* **Counting needs an honest date.** A platform can enforce the signing day only
  against the time it received a message. A statement first published elsewhere
  cannot be told from one dated to dodge a count, which is why such messages are
  shown with their date and not counted.
* **Distinct people.** Two tags may belong to one person's two pseudonyms. The
  protocol bounds how many voices a person has; it cannot show that two voices
  are two people.
* **Lost or shared credentials.** A credential is a bearer secret in the wallet.
  Version 1 has no hardware binding, no user-presence proof and no recovery other
  than enrolling again.
* **Text extraction.** Which text of a web page belongs to a message is a
  heuristic outside native platform support.
* **Rewritten text.** Shortened links, expanded mentions and truncation break
  verification by design; an explicitly specified, reviewed representation for
  such cases does not exist yet.
* **Trust policy distribution** and the governance behind it.
* **Resolver operation:** retention, deletion obligations, abuse limits and
  network-level privacy toward the resolver.

## Appendix: relation to the concept paper's illustrative proof object

| Concept paper | Version 1 | Why |
|---|---|---|
| `version` | `v` | — |
| `canonicalization` | `canon` | — |
| `claim`, `issuer` | `claim`, `issuer`, `kid` | The key has to be named for rotation |
| `message_digest` | `digest` | — |
| `issued_at` (to the second) | `signed_on` (a day) | A precise public timestamp helps correlation and is not trustworthy anyway |
| `validity_policy` | `valid_from`, `valid_until` | The disclosed credential attributes are the policy input |
| `nonce` | none | Every BBS proof is randomized, and replay into another setting is prevented by `context` |
| `credential_proof` | `proof` | A message-bound anonymous credential presentation, the first of the two designs the paper names |
| — | `context` | For the emergency-communications path |

The paper leaves open how a short marker leads to a proof. Version 1 makes the
marker's random value a secret from which both the storage location and the
sealing key are derived, rather than a plain identifier, so that the resolver
holds nothing readable.
