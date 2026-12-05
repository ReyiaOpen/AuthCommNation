# Path to emergency communications (Reyia)

**Draft 0.1.** The social-media demonstrator and an emergency-communications
platform need the same three things: a credential established independently of the
platform, integrity of an individual message, and the ability to check both without
learning who the person is. This document says what in this repository already
serves the emergency case, what has to be built, in which order, and what must
never be claimed.

Nothing here is integrated with Reyia or with any emergency service. Where this
document names Reyia interfaces, they are proposals for discussion.

## 1. Ground rules

These come first because every design choice below depends on them.

* **A signature never gates help.** An unverified report is handled as a report.
  Verification is one signal for triage among many, shown to operators, and it
  never decides whether someone is answered.
* **A verified report is not a true report.** The proof says that a credential
  holder authorized the text. It says nothing about accuracy, location or urgency.
* **This is not 112.** Nothing here replaces the official emergency number, and it
  must not be presented that way without formal integration and authorization.
* **Witnesses stay pseudonymous.** A report discloses the claim and nothing else.
  Identifying a reporter is a separate, deliberate act outside this protocol.

## 2. What exists today

Each item below is implemented, tested and exercised by the test vectors.

### Proofs bound to one incident

A proof can carry a `context`. A verifier that expects a context accepts only
proofs bound to exactly that string, and a proof bound to a context is rejected
everywhere else, including as a public message. A report made for one incident
cannot be replayed into another, or lifted into public debate as if it had been
said there.

```console
$ echo "Smoke from the third floor at Havnegade 12. Two people at the window." \
    | civic-proof sign --context reyia:incident:2026-000123 > report.txt

$ civic-proof verify --context reyia:incident:2026-000123 < report.txt
[cp1:DK:tSQ2xeDV44fvbLruiwblBQ]
  VERIFIED: Danish civil registration verified [DEMO issuer – not a real credential]; message integrity verified; legal identity not disclosed by this proof

$ civic-proof verify --context reyia:incident:2026-000999 < report.txt
[cp1:DK:tSQ2xeDV44fvbLruiwblBQ]
  INVALID: the proof was made for a different context

$ civic-proof verify < report.txt
[cp1:DK:tSQ2xeDV44fvbLruiwblBQ]
  INVALID: the proof was made for a different context
```

Vectors: `context-bound`, `context-bound-other-incident`,
`context-bound-shown-in-public`, `public-message-in-context` and `tampered-context`
in [`test-vectors/proofs.json`](../test-vectors/proofs.json).

### Verification without connectivity

A proof object can be exported and carried with the message. Checking it needs the
message, the proof object and a trust policy; it needs no network and no resolver.

```console
$ civic-proof export "[cp1:DK:tSQ2xeDV44fvbLruiwblBQ]" > report.proof.json
$ civic-proof verify-exported --proof report.proof.json \
    --context reyia:incident:2026-000123 < report-text.txt
VERIFIED: Danish civil registration verified [DEMO issuer – not a real credential]; …
```

The core library performs no network I/O at all. Fetching and publishing proofs is
the client's job, so a client can substitute any transport, including a
store-and-forward one.

### One library for every client

The core is a Rust crate with a WebAssembly build. The browser extension, the
command-line client and the test suites call the same code, and a second,
independent implementation of everything except the BBS proofs checks the same vectors.
An operational platform would link the same crate rather than reimplement it.

### Outcomes an operator can act on

Verification always returns exactly one of `verified`, `invalid`, `expired`,
`revoked`, `unavailable`, `unverified`, with a machine-readable reason. A missing
or unreachable proof is `unavailable`, never `invalid`, which matters most when
networks are degraded.

## 3. What has to be built

In order. Each step is useful on its own and none depends on a later one.

### Step 1 — Verified civilian incident reports

*Uses only what exists, plus an intake interface.*

1. When a person opens a report, the platform hands the client a fresh context
   string for that report and remembers it with a short lifetime. The context is
   the nonce: it gives replay protection and freshness without a timestamp from
   the client.
2. The person writes the report. If they hold a credential and choose to, the
   client signs the text with that context.
3. The client submits the text and the **exported proof object** directly. No
   marker and no public resolver are involved, so nothing about the report is
   stored outside the platform.
4. The platform verifies with the expected context and records the outcome beside
   the report. Operators see the claim label, or that the report is unverified, in
   neutral wording.

To decide: the context format, how long a context stays open, and what operators
are shown. Proposed context: `reyia:<deployment>:report:<128-bit random, base64url>`.

Acceptance: a report signed for context A verifies at intake; the same submission
replayed under context B is rejected; an unsigned report is accepted and marked
unverified; the stored record contains no identity attribute.

### Step 2 — Operating through an outage

*Needs a freshness policy; no protocol change.*

Offline verification is only as current as the trust policy it runs against. A
device that has been cut off cannot learn that an issuer key was revoked. The
platform has to state:

* how a trust policy is distributed, signed and cached on devices,
* how old a cached policy may be before results are shown as "verified against
  policy of *date*" instead of plain "verified",
* what happens to reports received while offline once connectivity returns
  (re-verify against the current policy and record both results).

The protocol already separates "verified" from "verified, credential since
expired", which is the same distinction at the credential level.

Two consequences of month-long credentials belong here.

* **Signing across a month boundary.** A wallet needs a credential for the
  current month, and gets it from the issuer. The reference clients fetch the
  next month's in the last week of a month, so an outage that begins before that
  and outlasts the month leaves wallets unable to sign until they reach the
  issuer again. For claims that must work in a crisis, the issuer should hand out
  credentials further ahead than the reference issuer's single month.
* **Proving when a report was made.** A report older than a month was signed
  with a credential that has since expired. On the public path a resolver's
  receipt shows it existed in time ([protocol, section 7](protocol.md)). At
  intake there is no resolver: the platform's own record of when it received the
  report takes the receipt's place, and should be kept with the same care.

### Step 3 — Responder and organizational roles

*Needs new claims, new issuers and a credential with more attributes.*

A responder's instruction should carry "verified member of organization X in role
Y". That is a different claim from civil registration and comes from a different
issuer: the organization, or an authority that accredits it.

* New claim definitions in the registry, each with its label and what it does not
  establish.
* A credential schema with additional signed attributes (organization, role,
  perhaps region), of which a proof discloses only those the situation needs. BBS
  supports this; version 1's fixed schema of four messages does not use it. This is
  a `civic-proof/credential/v2` schema and a matching proof object.
* **Faster revocation.** Credentials now last a month and renew automatically,
  but the reference issuer checks eligibility only at the yearly sign-in. That is
  acceptable for "has a CPR number" and not for "is an active duty officer". The
  monthly renewal is the natural place to check a role: an issuer that is told a
  role has ended stops renewing, and the role lapses with the month. Whether a
  month is short enough, or a role needs a weekly schedule or a
  privacy-preserving status check, is the largest open design question on this
  path.

### Step 4 — Calls and push-to-talk

*Needs a different binding. Do not sign audio.*

Text has a stable form that can be hashed. A call does not, and recording calls in
order to sign them is neither necessary nor wanted. What needs authenticating is
the **session**: that the party at the other end of this secure channel holds the
stated credential.

* Media and group security come from existing, reviewed protocols, for example
  MLS (RFC 9420) for group key agreement and SRTP for media. Civic Proof adds no
  transport cryptography.
* When joining, a participant makes one credential proof whose content is that
  participant's public key in the session, and whose context is the session's
  identifier. The other participants verify it once. From then on the session's
  own cryptography ties everything from that key to the verified claim.
* This is the second design the concept paper names: bind a context-specific key
  to a credential, then use that key. Linkability within one session is what a
  call needs, and because the key is fresh for each session it creates no lasting
  identifier.
* It needs a second canonicalization identifier for binary content, for example
  `bytes-v1` for "these exact bytes", since `text-v1` is for prose.
* Replay protection comes from the session identifier in the context, exactly as
  in Step 1.

### Step 5 — Mobile

The same core has to run in the mobile clients: the keyboard or composer for
public messages, and the operational app. Rust compiles to both platforms; what
is missing are the bindings, credential storage in the platform's secure hardware,
and a user-presence check before each signature. The last two are also the
largest open items of the threat model ([A1, A6](threat-model.md)).

## 4. Summary

| Emergency capability (concept paper, section 11) | Status here |
|---|---|
| Verified civil-registration status when reporting | Protocol and library ready; intake interface to build (Step 1) |
| Tamper-evident reports and instructions | Ready for text |
| Nonces and session context, replay protection | Ready: context-bound proofs |
| Exportable proofs, cached trust material, offline verification | Proof export and offline verification ready; freshness policy to define (Step 2) |
| Selective disclosure, protecting witnesses | Ready for the single claim, and a report's pseudonym tag is scoped to its incident, so it cannot be linked to the witness's public messages or other incidents; multi-attribute credentials to build (Step 3) |
| Verified organizational membership and responder roles | To build: claims, issuers, schema v2, revocation (Step 3) |
| Credential-bound calls and push-to-talk sessions | Design sketched; nothing built (Step 4) |
| Interoperability between organizations and jurisdictions | The trust policy lists several issuers and jurisdictions; governance undefined |

## 5. Separation of open and commercial parts

Everything in this repository is the open part: protocol, claim definitions, core
library, reference clients and test vectors. Nothing here depends on Reyia, and
another organization could build Steps 1 to 5 against it without Reyia. Incident
management, routing, push-to-talk, administration and deployment are product work
and are deliberately absent.
