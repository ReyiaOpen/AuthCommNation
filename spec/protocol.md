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

3. **One pseudonym.** A person holds one *pseudonym* at a time and can replace it
   only a few times (at the reference issuer three a year, each from the start of
   a month). Every proof shows a tag derived from the pseudonym. By default the
   tag is the same for all messages the pseudonym signs on the same day, so a
   platform can count them and limit them. A signer can instead bind a message to
   one platform. Its tag is then the same for everything the pseudonym signs for
   that platform, for as long as the pseudonym lasts, and means nothing anywhere
   else. Section 6 defines both.

It establishes nothing else. It does not say who the holder is, that the holder
typed the text, that a human wrote it, that the text is true, or who posted,
reposted or quoted it. Day tags from different days are unrelated. A lasting tag
is unrelated to every day tag and to the lasting tags of other platforms. A new
pseudonym's tags are unrelated to the old one's. Beyond these deliberate links,
proofs cannot be linked to each other or to the enrollment by their contents.

### Roles

| Role | Does | Learns |
|---|---|---|
| Identity broker | Authenticates the person with the national eID | Who enrolled |
| Issuer | Checks eligibility, issues a credential each month | Who enrolled, when each wallet renews, how often a person changed pseudonym; nothing about messages |
| Holder (wallet) | Keeps the credential, authorizes messages | Everything about its own messages |
| Resolver | Stores sealed proofs so markers can stay short, and signs a receipt for the day | Ciphertext, an opaque identifier, the day of storage |
| Platform | Carries the text and marker like any other text | What it already knows about its user |
| Verifier | Checks a marker against the text beside it | The claim, the issuer, a coarse signing date |

The issuer is never contacted when a message is signed or verified. A wallet
contacts it once a month, to renew.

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

The issuer returns its scalar as `nym_entropy` and keeps it, so that it can issue
the same pseudonym a later credential (see Renewal).

**One pseudonym at a time.** A credential carries one pseudonym. An issuer must
not issue a person two credentials that are valid on the same day, and must limit
how often a person can start a new pseudonym. The reference issuer allows three
new pseudonyms per person and calendar year. A change takes effect with the next
month's credential, never inside a month.

**Anonymity set.** Messages 0 to 3 are the only credential data a proof discloses,
so they must be identical for as many holders as possible. An issuer must use a
fixed schedule of validity periods rather than per-person dates. The reference
issuer uses calendar months: every credential is valid from the first to the last
day of one month, so all proofs made in a month disclose the same dates.

**Lifetime.** A credential is valid for one calendar month. There is no
per-credential revocation in version 1, and the short validity is what stands in
for it: a credential that is copied or shared stops working when its month ends
(section 11). A proof made with it does not stop verifying then; section 8 says
what carries it.

### Renewal

A person signs in with the identity provider once per **enrollment period**. The
period is the issuer's policy. The reference issuer's runs to 31 March of the
year after the sign-in, so one sign-in a year is enough. Within it the wallet
fetches each month's credential on its own.

At enrollment the issuer hands the wallet a **renewal token**: 32 random bytes,
base64url. The token identifies the wallet to the issuer and is a secret between
the two. To renew, the wallet:

1. asks for a challenge, a fresh random string, by presenting the token;
2. makes a **renewal proof**: a proof object as in section 6, made with its
   latest credential, in which `digest` is the `text-v1` digest of the challenge,
   `signed_on` is that credential's `valid_from`, `context` is
   `"civic-proof/v1/renewal:" || issuer` and `scope` is `"context"`;
3. makes a blind commitment for the next credential: to the same scalar as before
   if the pseudonym is to continue, to a new random one if it is to change;
4. sends the token, the challenge, the proof, the commitment and whether it asks
   for a new pseudonym.

The issuer checks that the token is current, that the challenge is the one it
just handed out and is unused, that the proof verifies under its own key, and
that the proof was made with a credential for the month it last issued to this
wallet. The latest credential may have expired, which is the normal case for a wallet that
was not opened for a while. It then issues the credential for the current month
if the wallet has none for it, otherwise for the next month, and never further
ahead. To continue a pseudonym it signs with the `nym_entropy` it kept. For a new
one it picks a fresh scalar.

**Counting what it cannot see.** Issuance is blind, so the issuer cannot see
whether a wallet committed to the same scalar again. It can see the renewal
proof's tag. That tag is the pseudonym's lasting tag toward the issuer (section
6): it is the same at every renewal for as long as the pseudonym is, and different
once the pseudonym changed. The issuer keeps the tag from the last renewal and
compares. A wallet that changes pseudonym without asking is found out at its next
renewal. The change is then counted like any other, or, past the limit, the
renewal is refused. Such a wallet gains at most one month of a pseudonym it was
not entitled to.

**Signing in again.** When the enrollment period ends the issuer stops renewing
and the person signs in again. If the wallet still holds its pseudonym, it sends
its renewal token with the sign-in. The issuer then only starts a new enrollment
period and issues nothing, and the pseudonym continues. A sign-in without the
token of that person's current wallet, such as a first enrollment or a new device
after a loss, starts a new pseudonym and counts as one. If a credential for the
current month was already issued to that person, the new pseudonym starts with
the next month, so that the person never holds two valid ones. The earlier
wallet's token stops working at once.

**Reserved contexts.** Contexts that begin with `civic-proof/` belong to the
protocol. A wallet must refuse to sign under one at the request of a platform or
a user: the tag it would show under the renewal context is the one its issuer
sees every month, and the issuer knows whose it is.

## 6. Proof object

```json
{
  "v": 1,
  "canon": "text-v1",
  "claim": "DK_CPR_REGISTERED",
  "issuer": "demo-issuer.civic-proof.example",
  "kid": "demo-2026",
  "valid_from": "2026-12-01",
  "valid_until": "2026-12-31",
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
| `scope` | Optional. Either absent or the string `context`: what `nym` is scoped to; see below |
| `nym` | The pseudonym tag, base64url; see below |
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
{"canon":"text-v1","claim":"DK_CPR_REGISTERED","digest":"jFlT…D-Y","issuer":"demo-issuer.civic-proof.example","kid":"demo-2026","signed_on":"2026-12-04","v":1,"valid_from":"2026-12-01","valid_until":"2026-12-31"}
```

Because the digest and every other member are inside the presentation header, and
`nym` is the pseudonym the proof is about, the proof is one statement: *the holder
of a credential with these attributes, whose tag in the stated scope is `nym`,
authorizes this digest*. It is not a credential proof placed next to a separately signed
hash, and no member can be changed, added or removed afterwards.

### The pseudonym tag

`nym` is a pseudonym in the sense of the per-verifier-linkability draft: a point
of the curve computed from the credential's pseudonym secret and a *scope*, 48
bytes in compressed form. There are two kinds.

**The day tag** is the default. Its scope is

```text
"civic-proof/v1/pseudonym\n" || signed_on                       ; ordinary message
"civic-proof/v1/pseudonym\n" || signed_on || "\n" || context    ; proof bound to a context
```

**The lasting tag** is used when the proof has a `context` and its `scope` member
is `context`. Its scope is the context alone:

```text
"civic-proof/v1/pseudonym-lasting\n" || context
```

A proof object with `scope` but without `context` is not valid. `scope` is never
written for the default: a proof object whose `scope` is anything but `context`
is malformed.

It follows that:

* day-tagged proofs of the same pseudonym on the same day carry the same tag, and
  those of different days carry unrelated ones;
* lasting-tagged proofs of the same pseudonym for the same context carry the same
  tag on any day and in any month, because every month's credential carries the
  same pseudonym secret until the person changes it;
* tags in different contexts are unrelated, so a review of one product cannot be
  linked to a review of another, a profile on one platform cannot be linked to a
  profile on another, and none of them to the pseudonym's public messages;
* a new pseudonym's tags are unrelated to the old one's everywhere;
* nothing short of the pseudonym secret links unrelated tags;
* a tag cannot be borrowed from another pseudonym, forged, moved to another day
  or context, or relabelled from one kind to the other: any of these makes the
  proof fail.

**Counting.** A platform that wants to know how many signed messages a pseudonym
posts in a day counts the messages it receives per day tag. It must count a proof
only if `signed_on` is the day the platform received the message, because the
scope is the date the signer states: a signer could otherwise date a message to
another day and obtain a fresh tag. A message whose signing day is not its posting
day, such as an older statement quoted later, is still verified; it just is not
one of that day's. A person has one valid pseudonym on any day, so a platform that
allows *n* signed messages per pseudonym a day bounds one person at *n*.

**Repeats.** A marker belongs to one act of signing. Copies of a signed message
therefore carry the same marker wherever they are posted, and a platform can
recognise them by it, count the message once, or limit how often one marker may
appear. This matters because a signed message verifies wherever it is copied:
without it, one genuine message could be multiplied by accounts that sign
nothing. Signing the same text again produces a new marker. If the same
pseudonym does so on the same day, the two proofs share both their digest and
their tag.

**Lasting identity.** A platform that wants one account per person, one review
per person and product, or a ban that holds, names itself or the thing in
question as a context and asks for lasting-tagged proofs. It then sees one tag
per pseudonym. A person can start over with a new pseudonym, at most as often as
the issuer allows a change. That is the trade this design makes: a fresh start
stays possible, and it is rationed.

**What this costs.** A pseudonym's public messages of one day can be linked to
each other on whatever platform they appear. A pseudonym's messages for one
platform can be linked to each other for as long as the pseudonym lasts, which is
their purpose. A person who wants to end such a link changes pseudonym. Version 1
gives a person no second pseudonym to keep two activities apart on the same day.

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
contains no control characters. Contexts that begin with `civic-proof/` are
reserved (section 5). A context should name its platform in a way no other
platform would choose, for example by starting with a domain name the platform
controls. See [`emergency-integration.md`](emergency-integration.md) for incident
reports.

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
| `PUT /v1/proofs/{lookup}` with the sealed proof as body | `201` with `{ "stored_on", "receipt" }`; `409` if the identifier is taken |
| `GET /v1/proofs/{lookup}` | `200` with the sealed proof; `404` unknown; `410` withdrawn |
| `DELETE /v1/proofs/{lookup}` with `X-Delete-Token` | `204` |

* Entries are write-once. A stored proof cannot be replaced.
* On upload the client may send `X-Delete-Token-Hash`, the base64url SHA-256 of a
  token it keeps. Presenting the token later withdraws the proof. The identifier
  stays reserved so that nothing else can ever be attached to the old marker.
* A `GET` response carries `X-Stored-On`, the UTC day the entry was first stored,
  and `X-Receipt`, the receipt for it as base64url of its JSON.
* A resolver records nothing finer than the day, keeps no access log and does not
  record client addresses.

### Storage receipts

A credential lasts a month, so almost every proof anyone looks at was made with a
credential that has since expired. Such a proof still counts if it can be shown
to have existed while the credential was valid. The signer's own date cannot show
that. A **receipt** can: the resolver's signed statement of the day it first
stored a sealed proof.

```json
{
  "v": 1,
  "lookup": "BzbJ2yGwPqb1gFBCRUYCdw",
  "sealed_sha256": "<base64url SHA-256 of the sealed proof>",
  "stored_on": "2026-12-04",
  "kid": "demo-resolver-2026",
  "sig": "<base64url, 64 bytes>"
}
```

`sig` is an Ed25519 signature (RFC 8032) over

```text
"civic-proof/v1/receipt\n" || JCS(receipt without the member "sig")
```

A verifier relies on a receipt's `stored_on` only if all of the following hold.
Otherwise it proceeds as if it had no storage day at all.

* `v` is 1, `lookup` is the lookup identifier derived from the marker, and
  `sealed_sha256` is the hash of the sealed proof it is verifying;
* `kid` names a receipt key in the trust policy whose status is `active` or
  `retired`. Receipts under a retired key keep counting: that is what lets old
  proofs be verified. Receipts under a revoked key count for nothing;
* the signature verifies strictly: canonical encodings, the scalar below the
  group order, no small-order public key or nonce point, and no cofactor in the
  equation.

A verifier whose trust policy lists receipt keys must take the storage day from a
receipt and ignore a bare `X-Stored-On` header, which anyone on the path could
have set. A receipt is the resolver's word and not an independent timestamp
(section 11).

### Keeping a proof

Everything needed to verify a message without the resolver fits in one small
**bundle** that anyone holding the marker can assemble and keep:

```json
{ "marker": "[cp1:DK:…]", "sealed": "<base64url>", "receipt": { … }, "proof": { … } }
```

`sealed` and `receipt` are what the resolver returned. `proof` is a readable copy
of the opened proof object, for people. A verifier uses `sealed` and must not
trust the copy. A bundle stays verifiable after the resolver has gone, and after
the signer withdrew the proof there: a withdrawal removes the resolver's copy and
cannot reach copies that readers already made.

A bundle can also travel with its message as text. The phone apps' built-in demo,
which has no resolver, does this ([phone apps](../docs/mobile-apps.md)): after the
message and its marker comes one line,

```text
[cp1-proof:<base64url of the sealed proof>.<base64url of the receipt JSON>]
```

It is not a marker and is not part of what is signed. A client that understands
it uses the sealed proof it holds exactly as it would use one from a resolver.
A client that does not sees ordinary text after the marker.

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
date and, optionally, a storage day established as in section 7 and an expected
context:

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
10. The issuer key is revoked: `revoked` (`key_revoked`), unless the policy gives
    the key a `revoked_on` day and the storage day is before it. In that case
    continue with step 11 as if today were after `valid_until`.
11. Today is after `valid_until`: if the storage day is on or before
    `valid_until`, `verified` (`ok_historical`); otherwise `expired`
    (`credential_expired`).
12. Otherwise `verified` (`ok`).

**Attributes follow integrity.** The claim, issuer, jurisdiction, dates and
pseudonym tag are reported only if steps 1 to 9 passed. A genuine marker copied beneath other text
yields `content_mismatch` and nothing more, so that it cannot lend that text an
issuer's name.

**Time.** `signed_on` is the signer's statement and proves nothing about time. The
only evidence that a proof predates the end of its credential, or the revocation
of its issuer's key, is the storage day, which is why steps 10 and 11 use it. A
client must show the difference between "verified" and "verified, credential since
expired".

### Verifying years later

What verified once keeps verifying, for as long as three things are kept.

1. **The sealed proof and its receipt.** Either the resolver still serves them, or
   someone kept a bundle (section 7). The marker alone is not enough: it is a key
   to the proof and does not contain it.
2. **The issuer key in the trust policy.** A key that no longer issues is listed
   as `retired`, not removed. If a key has to be revoked, the policy states the
   day, and proofs stored before that day stay verifiable.
3. **The receipt key in the trust policy,** likewise as `retired` once the
   resolver has moved on to a new one.

None of this involves the issuer, the wallet or the person. The credential, the
pseudonym and the wallet can all be long gone. What remains checkable is exactly
what was checkable on the day: this text was authorized by a holder of this claim,
under this tag.

How long the BBS proof and the Ed25519 receipt remain *sound* is a separate
matter. Neither resists a large quantum computer, and section 11 lists that as
open.

### What a client must show

* The claim's registered label, unchanged (section 9), and what it does not imply.
* Which text the marker covered.
* A clear demo label for results from an issuer the policy marks as `demo`.
* For anything but `verified`, the reason, in terms that do not accuse.

A signing client must show the exact text to be authorized, obtain an explicit
approval for each signature, and sign exactly what it showed. If the draft changed
in the meantime, it must not attach the marker. For a proof bound to a context it
must also show the context, and say when the tag will last there.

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
    "keys": [
      { "kid": "demo-2026", "alg": "BBS-BLS12-381-SHA-256", "public_key": "<base64url, 96 bytes>", "status": "active" },
      { "kid": "demo-2025", "alg": "BBS-BLS12-381-SHA-256", "public_key": "<base64url, 96 bytes>", "status": "revoked", "revoked_on": "2026-03-14" }
    ]
  }],
  "resolvers": ["http://localhost:8788"],
  "receipt_keys": [{ "kid": "demo-resolver-2026", "alg": "Ed25519", "public_key": "<base64url, 32 bytes>", "status": "active" }]
}
```

A key's `status` is `active`, `retired` (no longer issues; what it signed remains
acceptable) or `revoked`. A revoked issuer key may carry `revoked_on`, the day from
which its proofs are no longer trusted (section 8, step 10). Without it, nothing
under the key is accepted. `receipt_keys` lists the resolver keys whose receipts
the verifier relies on (section 7). A policy without any accepts no receipts. How a policy is published, signed, updated and governed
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
   where `request` is the blind commitment, and receives the signature, a renewal
   token, how many pseudonyms the person has started this year, and the last day
   of the enrollment period. A wallet that already holds this person's pseudonym
   adds `renewal_token`. The answer is then `{ "extended": true, … }` and nothing
   is issued.
5. Each month the wallet posts its token to `POST /renewal/challenge` and
6. posts `{ token, challenge, proof, request, change_pseudonym }` to
   `POST /renewal` (section 5).

The issuer refuses an assurance level below *substantial* and identities without
the attested attribute. A renewal is refused with a stable code: `unknown_token`,
`bad_challenge`, `bad_proof`, `pseudonym_limit`, `sign_in_again` or `up_to_date`.
A wallet whose request for a new pseudonym meets `pseudonym_limit` renews with the
pseudonym it has.

Per person, under a salted hash of the broker's subject identifier, the issuer
keeps: the calendar year and how many pseudonyms it has seen, its own part of the
current pseudonym's secret, the current pseudonym's tag toward the issuer, a hash
of the renewal token, the end of the enrollment period, and the month it last
issued for together with that answer, so that a wallet whose connection dropped
can ask again. It keeps no commitments beyond that last one, and nothing that
relates to a tag shown anywhere else. All of it is in memory in this prototype.

## 11. Open questions

These are known gaps, not oversights to be discovered later.

* **Review.** The construction, its composition with sealing, and the library
  underneath have not been reviewed. The BBS documents are drafts.
* **Credential revocation.** Version 1 can revoke an issuer key but not one
  person's credential. A copied credential stays usable until the end of its
  month, and a copied wallet can renew. Two wallets that renew with one token
  collide, which the person can notice and end by signing in again, but nothing
  detects it for them. Hardware-bound storage or a privacy-preserving status
  mechanism is needed before that is acceptable in production.
* **Trusted time.** A resolver's receipt is the only time evidence, and a verifier
  has to trust the resolver for it. A resolver that lied, or whose key was stolen,
  could backdate a proof made with a stolen, expired credential. Anchoring
  receipts in a public transparency log or with independent timestamp authorities
  would remove that single point of trust.
* **Long-term soundness.** BBS proofs and Ed25519 receipts are not secure against
  a large quantum computer. "Verifiable in ten years" holds for the mechanism, and
  for the cryptography only as long as these assumptions do. Re-timestamping
  archived bundles under newer algorithms is the usual remedy and is not designed
  here.
* **The issuer hears from every wallet monthly.** It learns that a wallet is in
  use and when it renews, though nothing about what is signed. Renewing at a
  random moment, and through a proxy, would reduce even that.
* **A fresh start is rationed, not prevented.** A person banned on a platform can
  return under a new pseudonym, three times a year at the reference issuer.
  Whether that number is right is a policy question this prototype does not
  answer.
* **Same-day linkage across platforms.** A day tag's scope is the day, not the
  day and the platform, so one pseudonym's public messages on two platforms on the
  same day share a tag. Lasting tags are scoped to a platform, and binding public
  messages to a platform as well would need an agreed way to name platforms.
* **Naming contexts.** Nothing stops two platforms from choosing the same context
  string, and they would then see the same lasting tags. A registry, or a rule
  that ties a context to a domain name, is needed.
* **Counting needs an honest date.** A platform can enforce the signing day only
  against the time it received a message. A statement first published elsewhere
  cannot be told from one dated to dodge a count, which is why such messages are
  shown with their date and not counted.
* **Distinct people.** Two tags from different months may belong to one person
  who changed pseudonym in between. Within a month and a context, two tags are two
  credentials, and so two people unless a credential was shared.
* **Lost or shared credentials.** A credential is a bearer secret in the wallet.
  Version 1 has no hardware binding, no user-presence proof and no recovery other
  than signing in again, which starts a new pseudonym from the next month.
* **Text extraction.** Which text of a web page belongs to a message is a
  heuristic outside native platform support.
* **Rewritten text.** Shortened links, expanded mentions and truncation break
  verification by design; an explicitly specified, reviewed representation for
  such cases does not exist yet.
* **Trust policy distribution** and the governance behind it.
* **Resolver operation:** retention, deletion obligations, abuse limits and
  network-level privacy toward the resolver. Verifying after many years depends
  on someone keeping the sealed proof: the resolver, an archive, or the reader.

## 12. Analysis beside the protocol

This section is informative. Nothing in it changes what a proof is or how one is
verified.

A proof says who stands behind a text. It does not say which other texts
resemble it. That comparison is made beside the protocol, by whoever sees the
texts: a platform, a moderator's tool, an authority running a consultation, a
researcher, or the writer's own device. There are two implementations that give
the same values: one in JavaScript in [`analysis/`](../analysis/), and one in
the shared core (`crates/civic-proof-core/src/similar.rs`), which phone apps and
browsers can call.

**Three levels of "the same".**

| Level | Recognised by |
|---|---|
| The same signed message, copied | Its marker (section 6, Repeats) |
| Nearly the same text | A 64-bit fingerprint of the words |
| Similar wording | A vector of the words, compared by the angle between vectors |

**The vector is not part of a proof,** and must not be added to one. A vector
supplied by the signer could be chosen to evade comparison, so a verifier would
have to recompute it, and then it need not be supplied. Anyone who has the text
can compute it. And a proof has to verify for years, while methods of comparison
change.

**The method** `civic-proof/lexical-256/v1` is fixed so that independent parties
obtain the same numbers. The words of a text are its maximal runs of letters and
digits after removing markers, applying Unicode NFKC and lower-casing. Each word,
each pair of neighbouring words and each four-character piece of each word
(padded with `^` and `$`) is hashed with 32-bit FNV-1a over its UTF-8 bytes,
prefixed `w:`, `b:` and `c:`. The hash modulo 256 selects a position, and bit 16
of the hash selects the sign (set means positive). Words and pairs add 1 and pieces add 0.5. Each
position is then replaced by the signed square root of its sum, and the vector
is scaled to unit length. Stored, each component is multiplied by 127, rounded
and kept as one signed byte. The implementation pins test values.

This method compares words. It finds reworded copies and misses a true
paraphrase or a translation. A language model can be used in its place where
meaning matters. That choice belongs to whoever runs the comparison.

**Counting people.** Within a group of similar comments, the number of different
people among the signed ones is the number of different day tags, counted per
signing day. Across days the same person appears under unrelated tags, so a count
over several days is an upper bound.

**As comments arrive.** The comparison can run on the side, one comment at a
time: each new comment joins the group it most resembles or starts a new one.
Doing so needs a vector per group and, per comment, whether it was signed and
under which tag. It needs neither the text nor the author, and a conforming
tool keeps neither.

**On the device.** The method needs no model and no service, so the device a
text is written on can compute its vector: a browser, or a phone through the
shared core ([phone apps](../docs/mobile-apps.md)). Four rules follow.

1. A wallet computes a vector only for a text its holder has chosen to sign and
   post. It does not compute vectors for drafts, for private messages or for
   anything else typed on the device. A tool that examined everything a person
   writes would be a scanner, whatever it was built for.
2. A vector leaves the device only if its holder has chosen that, and never to a
   proof store. A proof store that received vectors could group the sealed proofs
   it holds by subject, which it must not be able to do (section 7).
3. A vector supplied by a device is that device's word. For a public post anyone
   can recompute it from the text. Where the text is not shared, nobody can check
   it, and a record built on it has to say that it came from the writer.
4. A record a device contributes can carry the proof for the same message. The
   proof shows that a registered person signed some text that day, without the
   text, so false vectors cannot be used to appear as more than one person.

**Records for research.** A record made for a shared database
([design](../docs/research-database.md)) holds the day, the place, whether the
comment was signed, the vector and the fingerprint. For a signed comment it also
holds the tag and the marker, each replaced by a keyed hash under a secret that
only the database holds, the tag hashed together with the day. Such a record
cannot be matched to a proof outside the database, and nothing in it relates
two days. This matters most for lasting tags (section 6), which would otherwise
follow a person for months.

**What analysis must not do.** Comparing what comments say is one thing.
Comparing how people write, in order to link one person's comments across days,
defeats the day tag (threat model, R2). A tool built on this protocol must not
offer it.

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
| — | `context` | For the emergency-communications path, and for platforms that need a lasting identity |
| — | `nym`, `scope` | The pseudonym tag: countable per day, or lasting on one platform |
| — | storage receipt | Evidence of when a proof existed, so that it outlives its credential |

The paper leaves open how a short marker leads to a proof. Version 1 makes the
marker's random value a secret from which both the storage location and the
sealing key are derived, rather than a plain identifier, so that the resolver
holds nothing readable.
