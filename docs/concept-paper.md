# Authenticated Pseudonymity
## An open national trust layer for digital communications

**Concept paper | 4 December 2026 | Discussion draft**  
**Initial jurisdiction:** Denmark  
**Initial demonstrator:** Social media message authentication  
**Extended application:** Reyia and resilient national emergency communications

---

## 1. Executive summary

The proposal is to develop an open-source, platform-independent authentication protocol that allows individuals to attach cryptographically verifiable evidence of nationally authenticated identity attributes to individual digital communications without publicly revealing their legal identity.

In Denmark, the initial identity assurance would be established through MitID and an appropriate civil-registration attribute. An individual could continue to use an existing social media account, including a pseudonymous account, while voluntarily authenticating specific statements through a browser extension or mobile keyboard.

The authentication evidence would travel with the message itself, initially through a compact textual verification marker appended to the content. Readers could independently verify that the precise statement was authorized by the holder of a valid credential issued under a recognized national trust framework.

This approach does not require social media companies to remove unverified users, introduce mandatory real-name policies, or operate their own national identity verification systems. It can be deployed independently of platform operators, with native platform integration becoming a subsequent adoption and interoperability objective.

The same cryptographic infrastructure could then be integrated into Reyia, supporting authenticated incident reports, emergency communications, push-to-talk sessions and secure coordination between civilians, organizations and authorized responders.

**The message is the security object. The platform is merely the transport layer.**

## 2. The problem

Digital communications platforms typically establish trust at the account level. A verification badge may attest to account ownership, a subscription, an organizational affiliation or an identity check, depending on the platform. It does not generally provide a portable cryptographic proof that a particular statement was authorized by the holder of a nationally verified credential.

This creates several problems:

- Account verification is usually confined to a particular service.
- Statements can be copied, modified or redistributed without preserving reliable provenance.
- Users may falsely claim to represent residents of a particular country.
- Real-name requirements create privacy and personal safety risks for legitimate participants.
- Mandatory identity verification creates adoption friction and may exclude users.
- Emergency communications need a reliable way to distinguish credentialed reports and authorized responders from impersonation, without treating unverified requests for help as invalid.

The goal is not to determine whether a statement is true or whether its author is politically loyal. It is to make specific claims about the source and integrity of the communication independently verifiable.

## 3. The central differentiator: authenticate content, not accounts

| Conventional platform verification | Proposed protocol |
|---|---|
| Trust attaches to an account. | Trust attaches to an individual communication. |
| Verification is normally platform-specific. | Evidence is portable across participating clients and platforms. |
| Identity assurance depends on platform policy. | Assurance derives from recognized credential issuers. |
| Real-name disclosure may be required. | Selective disclosure and pseudonymity are design objectives. |
| Platform operators must implement verification. | Independent clients can provide initial signing and verification. |
| Verification policies may affect account eligibility. | Signing is voluntary; existing accounts can remain in use. |
| Reposting may lose verification context. | Preserving the signed content and proof preserves evidence of the original authorization. |

A signed message can be reproduced on a different platform without requiring a new identity check, provided the signed representation and its proof remain intact. A valid proof on a quotation authenticates the original signed statement, not the person who reposted it.

Message hashing is not itself a new invention. The significant design choice is binding national identity assurance to the individual communication, instead of relying on the account or hosting service as the trust boundary.

## 4. User experience and compact verification marker

A person could publish a normal message using a pseudonymous account:

```text
I think Denmark needs a broader discussion about digital sovereignty.

[cp1:DK:7kF9mX2pQ8vL4sT6zR2AQA]
```

The marker above is illustrative, not a functional signature or finalized syntax. A compatible browser extension would detect it and display an independently calculated status, for example:

```text
✓ Danish civil registration credential verified
✓ Message integrity verified
  Legal identity not disclosed by this proof
```

The verifier must not trust the country prefix or a badge supplied by the platform. It must derive the result from the cryptographic evidence and an accepted issuer policy.

If a person copies the code onto altered content, verification fails. If the original message and code are copied intact, verification still establishes the original authorization; it does not establish that the current posting account belongs to the original signer.

The marker needs to be short enough to work in common social platforms and messaging services. A possible first implementation is a random 128-bit proof identifier encoded in 22 unpadded Base64URL characters, with a protocol version and optional jurisdiction hint. The identifier resolves to a signed proof object; it is not itself a signature.

| Approach | Advantages | Trade-offs |
|---|---|---|
| Short proof reference | Small footprint, easy to copy, compatible with character limits | Requires proof retrieval; resolver availability and lookup privacy matter |
| Self-contained proof | Can be verified without a live resolver if trust material is available | Signatures and anonymous proofs can be too large for short posts |
| Hybrid | Compact default with exportable full proof for archival or offline use | More protocol and client complexity |

The short-reference approach is a practical candidate for the initial demonstrator. A self-contained proof mode should be considered for emergency use and long-term verification.

## 5. MitID and national identity assurance

The initial implementation would establish eligibility through an authorized MitID broker. Signicat documents a `mitidHasCpr` attribute that indicates whether a MitID user has a registered CPR number [1]. This suggests a route to verifying CPR registration without requiring the project to collect the CPR number itself, subject to broker configuration, contractual terms and legal review.

The semantics must be precise:

| Attestation | Meaning |
|---|---|
| DK identity authenticated | A recognized Danish eID authentication succeeded at a stated assurance level. |
| DK CPR registration verified | An authorized identity source attested that the person has a CPR number. |
| DK current residency verified | An appropriate authoritative source confirmed current residency. This requires a separate check. |
| DK citizenship verified | An appropriate authoritative source confirmed citizenship. This requires a separate check. |
| Responder role verified | A recognized organization confirmed a specific professional or operational role. |

MitID authentication and CPR registration are not equivalent to Danish citizenship or current residence. The initial proposed public badge should therefore say **Danish civil registration verified**, not **Danish citizen**.

A national eID would be used at enrollment and renewal, not necessarily every time someone signs a post. The project would issue a separate, privacy-preserving credential to the user's wallet or signing client. MitID does not automatically provide anonymous credentials or message signing merely because a broker login is available.

Denmark's AltID identity wallet and the wider European Digital Identity Wallet ecosystem offer possible future integration paths [2]. The required credential types and cryptographic capabilities must be validated rather than assumed to be available today.

## 6. Proposed technical architecture

```mermaid
flowchart TD
    A[National eID / civil registration] --> B[Authorized identity broker]
    B --> C[Privacy-preserving credential issuer]
    C --> D[User-controlled credential wallet]
    D --> E[Shared signing and verification SDK]
    E --> F[Browser extension]
    E --> G[Mobile keyboard / composer]
    E --> H[Reyia integration]
    F --> I[Existing social platforms]
    G --> I
    E --> J[Proof storage / distribution]
    I --> K[Independent verifier]
    J --> K
    L[Public issuer trust material] --> K
    H --> M[Emergency communications]
```

The identity authority authenticates eligibility. The credential issuer issues the evidence needed for later presentations. The individual controls the signing operation. The social media provider transports the content. A verifier checks the evidence using public trust material, without requiring the hosting platform to identify the individual.

### 6.1 Enrollment

1. The individual authenticates through a recognized eID broker.
2. The issuer validates the required assurance level and civil-registration attribute.
3. The client generates a holder secret or signing key and securely stores it.
4. The issuer issues an anonymous or selectively disclosable credential bound to the holder.
5. The credential receives a defined validity period and renewal policy.
6. Identity-derived records needed for issuance controls are separated from proof distribution and minimized.

Blind issuance, anonymous holder binding and scoped pseudonyms should be evaluated to prevent routine linkage between enrollment and subsequent public communications. The W3C BBS cryptosuite work includes related capabilities [3], but the production cryptographic profile must be selected and independently reviewed. A normal selectively disclosed credential does not automatically guarantee unlinkability.

### 6.2 Message authorization

1. The client obtains and displays the exact final content for user approval.
2. It creates a deterministic canonical representation under a versioned protocol.
3. It computes a cryptographic digest, such as SHA-256, with appropriate domain separation.
4. It generates a credential-bound proof that authorizes the digest and relevant metadata.
5. The proof is published or embedded without transmitting the legal identity or unnecessary personal attributes.
6. The client inserts the compact marker into the message.
7. The user publishes the message normally.

The proof must bind the message to the credential holder. Attaching an unrelated valid credential proof to a separately signed hash is not sufficient. A possible design is a message-bound anonymous credential presentation; another is a proof binding a context-specific signing key to a valid credential, followed by a signature under that key. The latter must avoid persistent public identifiers where unlinkability is required.

### 6.3 Verification

The verifier extracts the marker and signed content, obtains the proof, validates issuer trust and proof structure, independently canonicalizes and hashes the content, verifies holder authorization, and evaluates expiry and revocation according to the applicable trust policy.

Verification should produce distinct results:

- **Verified:** Integrity and the stated credential claim validate under the selected policy.
- **Invalid:** The proof or content binding fails.
- **Expired or revoked:** The credential does not meet the applicable validity policy.
- **Unavailable or indeterminate:** Required proof or trust material could not be obtained.
- **Unverified:** No supported proof is attached.

Unverified or unavailable must not be presented as fraudulent. The interface must distinguish historical signature validity from current credential status.

### 6.4 Illustrative proof object

```json
{
  "version": 1,
  "canonicalization": "text-v1",
  "claim": "DK_CPR_REGISTERED",
  "issuer": "example-issuer",
  "message_digest": "<base64url-sha256>",
  "issued_at": "2026-12-04T12:00:00Z",
  "validity_policy": "<policy-id>",
  "nonce": "<random-value>",
  "credential_proof": "<message-bound-cryptographic-proof>"
}
```

This is a conceptual representation, not a wire format or security-reviewed specification. All security-relevant fields must be bound to the proof. A client-supplied timestamp is not trusted proof of time; high-assurance use may require an independent timestamp or authenticated service receipt. Public timestamps should be minimized or coarsened where they create correlation risk.

### 6.5 Canonicalization and portability

The difficult practical problem is ensuring that different clients and platforms derive the same digest from the same statement without accepting meaningful alterations.

The protocol must explicitly define handling of Unicode, line endings, whitespace, emoji, text extraction, URLs, markup, quote boundaries, multiple markers, attachments and truncation. RFC 8785 can help serialize JSON envelopes deterministically [4], but it does not define how to extract or normalize social media text.

Signing must occur after autocorrect and other editing transformations. If a platform changes signed content after publication, the client must report a mismatch or use an explicitly defined, security-reviewed representation. It must not silently normalize arbitrary differences. The verifier should show exactly which content was authenticated; attachments and linked external content remain outside the proof unless expressly included.

## 7. Browser extensions and mobile keyboards

### Browser extension

The initial browser extension would offer a signing action in compatible compose fields, append markers, detect markers on published content, retrieve proofs, perform verification locally and render accessible verification results. Site adapters would be needed where DOM structures, rich text editors or content transformations differ.

The protocol itself would not require platform APIs or cooperation. Individual adapters could nevertheless break when a site changes, removes markers, restricts extensions or modifies submitted text.

### Mobile keyboard

Third-party keyboards provide a path into existing mobile apps without requiring a native integration in each app. The user could type normally, then press a dedicated **Sign message** button to authorize the final text and append its marker.

On iOS, custom keyboards use Apple's `UIInputViewController` and `UITextDocumentProxy` APIs [5]. Access to surrounding text is limited, secure fields may switch to the system keyboard, apps can restrict third-party keyboards, and network operations require open access. On Android, the relevant framework is `InputMethodService` and `InputConnection` [6], with behavior dependent on the host editor.

Neither platform guarantees access to the complete draft or the ability to intercept every host application's send action. A controlled composition buffer or standalone composer with explicit approval is therefore a reliable fallback. The keyboard should not automatically attest that it has read an entire message when it has only seen a fragment. Recipients on mobile may need a share-sheet or standalone verifier until their app implements native verification.

### Reuse existing open-source keyboards

There is no need to build all keyboard functionality from scratch. Existing candidates include:

| Project | Platform | Relevant characteristics |
|---|---|---|
| [FlorisBoard](https://github.com/florisboard/florisboard) | Android | Privacy-oriented open-source keyboard; evaluate beta maturity. |
| [AnySoftKeyboard](https://github.com/AnySoftKeyboard/AnySoftKeyboard) | Android | Multilingual keyboard with an offline-oriented design. |
| [HeliBoard](https://github.com/HeliBorg/HeliBoard) | Android | Privacy-focused keyboard derived from AOSP. |
| [GiellaKbd](https://github.com/divvun/giellakbd-ios) | iOS | Open-source localized keyboard foundation, particularly relevant to Nordic language support. |

A common signing SDK could be contributed upstream, avoiding permanent maintenance of multiple forks. Each candidate needs dependency, licensing, telemetry, build and usability reviews. A keyboard handles exceptionally sensitive input: no keystroke logging, no default transmission of draft text, explicit signing and minimal privileges should be baseline requirements.

## 8. Open-source national infrastructure

The proposed protocol should be a public digital utility rather than a proprietary identity silo. Denmark's public-sector open-source community OS2 is a potential governance or collaboration partner [7]. Other potential stakeholders include Digitaliseringsstyrelsen, identity brokers, universities, civil society, public safety organizations and existing open-source projects. None is presumed to have agreed to participate.

Possible open components (working names only):

| Component | Purpose |
|---|---|
| `civic-proof-spec` | Protocol, claim semantics and security profiles |
| `civic-proof-core` | Shared cryptographic and canonicalization library |
| `civic-proof-browser` | Signing and verification extensions |
| `civic-proof-mobile` | Keyboard integration and mobile verifier |
| `civic-proof-issuer` | Reference anonymous credential issuance service |
| `civic-proof-mitid` | Authorized Danish identity integration adapter |
| `civic-proof-resolver` | Proof publication and retrieval interfaces |
| `civic-proof-test` | Test vectors, fuzzing and interoperability harness |

A shared Rust core could be exposed through WebAssembly, Swift and Kotlin interfaces, and reused in Reyia. Apache 2.0 is a possible software licence for original code, subject to compatibility with upstream components and project agreements. The specification should be freely implementable, with documented intellectual-property terms.

Governance should include a public trust framework, issuer accreditation criteria, key rotation, independent security review, vulnerability disclosure, reproducible builds, transparent change control and a sustainable maintenance model. Open-source code alone does not establish trust in issuer keys or eliminate operational costs.

## 9. Privacy, security and abuse resistance

The project must preserve voluntary participation and the right to speak pseudonymously. A nationally verified individual need not have their legal name, CPR number, address or nationality publicly disclosed.

| Threat or limitation | Proposed control or research requirement |
|---|---|
| Copying a marker onto altered text | Cryptographic binding to the canonical message digest |
| Misleading quotation or repost | Show original authorization and quote boundaries; do not authenticate the reposter by implication |
| Credential theft or sharing | Secure key storage, user-presence controls, renewal and recovery; acknowledge remaining sharing risk |
| Multiple accounts and identity farming | Issuance controls and optional context-scoped uniqueness; no globally tracking identifier |
| Issuer surveillance | Blind or unlinkable credential presentations, separation of services and audit of timing/metadata leakage |
| Resolver surveillance | Privacy-preserving lookup, caching, batching or proxy approaches; minimize logs and retention |
| Message discovery from stored hashes | Treat digests and associated metadata as potentially sensitive; avoid public indexing; assess guessing attacks on short messages and use commitments where appropriate |
| Revocation and correlation | Privacy-preserving status mechanisms; define offline freshness and historical validity |
| Unicode or formatting manipulation | Explicit canonicalization, adversarial test vectors and faithful display of signed content |
| Compromised keyboard or extension | Minimal privileges, signed releases, dependency controls, audits and local signing |
| False confidence in a verified statement | Explain that authorization, identity attributes and truthfulness are different things |
| Exclusion of vulnerable or unregistered people | Keep ordinary communication and emergency access available without credentials |

The state should not approve the content of messages or operate a registry mapping public pseudonyms to political statements. Public proofs should not contain raw eID identifiers. Unlinkability is a design and research objective, not a guaranteed consequence of hashing or open source; account names, timing, IP addresses, resolver logs and the content itself may identify people.

A valid credential does not prove that the human personally typed the text, that AI was not involved, that a message is accurate, or that its author is acting in good faith. At most, the selected assurance profile establishes credential-holder authorization, potentially with a user-presence check.

Data protection, eID broker authorization, accessibility, credential recovery and rights-impact assessment must be addressed before public deployment. The immutable-proof design must also account for retention and deletion obligations; a permanent public transparency log should not be assumed necessary.

## 10. Adoption strategy and platform integration

The central adoption advantage is that verification can be introduced as an optional property of individual communications, not a prerequisite for holding an account.

A social media company could support the open protocol without forcing every existing user through national eID verification. It could initially recognize the marker and show verification results beside eligible messages, while leaving its account model unchanged.

### Deployment stages

1. **Independent demonstrator:** Browser extension, mobile composer or keyboard, open verification library and a prototype credential issuer.
2. **National ecosystem:** Authorized Danish eID integration, open governance, research validation and use in selected operational applications.
3. **Native platform support:** Platforms integrate the SDK, recognize legacy markers, present verified attributes directly and optionally store full proofs as native metadata.
4. **International interoperability:** Additional jurisdictions and issuers adopt the common protocol and publish compatible trust policies.

The first stage provides utility without waiting for platform cooperation. Native integration improves reach and convenience rather than being a prerequisite for the security model.

| Mandatory platform identity checks | Voluntary content authentication |
|---|---|
| Broad onboarding and potential user attrition | No need to exclude existing unverified accounts |
| Platform handles sensitive identity information | External issuers establish attributes; minimal public disclosure |
| Large identity-policy changes | Incremental verification feature |
| Provider-specific systems | Shared open protocol |
| Trust confined to the platform | Evidence portable with the original statement |

Platforms still face integration, moderation, accessibility, legal and operational costs. Their willingness to adopt the protocol is a hypothesis, not a commitment. The design should avoid making unverified speakers second-class participants or equating nationality with credibility.

## 11. Reyia and national emergency communications

The social media project is the initial demonstrator for a general-purpose digital communication authentication capability. The larger application is Reyia, a secure communications and operational coordination product. Both depend on independently established credentials, message integrity and appropriate authorization.

```mermaid
flowchart TD
    A[National identity and authorized role issuers] --> B[Open-source credential and communication authentication protocol]
    B --> C[Public digital communications]
    B --> D[Reyia operational platform]
    C --> E[Browser and keyboard signing]
    C --> F[Native social platform verification]
    D --> G[Authenticated civilian incident reports]
    D --> H[Credential-bound calls and PTT sessions]
    D --> I[Role-based responder coordination]
    D --> J[Resilient and offline communication workflows]
```

| Shared capability | Emergency application |
|---|---|
| National identity assurance | Verified civil-registration status when voluntarily reporting an incident |
| Message integrity | Tamper-evident incident reports and operational instructions |
| Scoped credentials | Verified organizational membership or responder roles |
| Credential-bound session authentication | Authenticated voice and push-to-talk establishment |
| Nonces and session context | Replay protection for time-sensitive communications |
| Exportable proofs and cached trust material | Verification during connectivity disruption, subject to freshness policy |
| Selective disclosure | Protecting witnesses and vulnerable individuals |
| Independent trust framework | Interoperability between organizations and jurisdictions |

Voice calls require a different binding from static text: authenticate session establishment, bind the authenticated identity or role to the secure media channel and protect the session against replay and impersonation. This does not require recording all calls. Existing reviewed secure media and group communication protocols should be used rather than inventing custom transport cryptography.

Emergency communications also require availability, confidentiality, operational authorization, secure routing, incident triage and clear escalation pathways. A signature does not establish the accuracy, location or urgency of an incident. Unverified people must retain the ability to request help. Reyia must not be represented as a replacement for Denmark's official 112 service without formal integration and authorization.

### Public and commercial separation

The protocol, verification libraries, claim definitions and reference implementations can be open source. Reyia can provide commercial value through incident management, PTT, secure group communications, operational workflows, integrations, administration, deployment and support. Other organizations should be able to use the open protocol without purchasing Reyia.

This separation creates a path to public infrastructure adoption while retaining a viable operational product. Grant-funded foreground IP, existing Reyia background IP and commercial integration work must be explicitly distinguished in project agreements.

## 12. NextGen Cybersecurity Challenge funding strategy

The NextGen Cybersecurity Challenge is a potential fit because it supports collaborative cybersecurity prototype development and subsequent technology maturation. DIREC's announcement dated 20 November 2026 describes a DKK 15,000 initial grant for two months of prototype work, followed by up to EUR 100,000 for selected teams to mature their technology over twelve months. Teams must include at least one private company and one research or knowledge institution. The announced application deadline is 31 January 2027 [8].

The proposed umbrella project should be defined from the beginning as **open-source, privacy-preserving authentication infrastructure for trusted digital communications**, with public social media and emergency communications identified as related applications. This avoids presenting the later Reyia integration as an unrelated pivot.

| Stage 1: Narrow demonstrator | Stage 2: Technology maturation |
|---|---|
| Define a versioned claim and signed message envelope | Review and mature the protocol and trust framework |
| Test issuer or authorized MitID sandbox, if available | Authorized national credential integration and renewal |
| Sign and verify text with a compact reference | Privacy-preserving proof distribution and offline profiles |
| One browser extension and limited site adapters | Mobile keyboard, SDK and cross-platform interoperability |
| Demonstrate edited text rejection and proof portability | Security testing, independent review and conformance suite |
| Document emergency integration requirements | Integrate the same trust layer into Reyia incident reporting and session authentication |

The initial grant is small. A credible prototype should not promise a full production anonymous credential ecosystem, several keyboards and a national emergency system in two months. If access to production MitID attributes is not yet available, use an explicitly labeled mock issuer or permitted sandbox and establish a path to real integration.

The second-stage case should demonstrate that the emergency application matures and tests the same funded technology. It should not depend on the assumption that all development of the existing commercial product is eligible for reimbursement.

### Questions to resolve with the programme

- Can an openly licensed public infrastructure project with a commercial application qualify under the maturation criteria?
- Can the second stage fund integration of the first-stage protocol into an existing product when that application is disclosed in the initial proposal?
- What scope changes, cost categories, co-financing and research-partner requirements apply?
- How are background IP, foreground IP, open-source licences and commercialization rights handled?
- Can broker fees, independent cryptographic review and pilot deployment costs be eligible?

DIREC announced an online information meeting for 9 December 2026, 14:00–15:00 Danish time [8]. The complete official funding conditions could not be retrieved during preparation of this concept paper. The amounts above come from the public announcement; detailed grant rules, second-stage scope flexibility and funding eligibility remain unconfirmed. No funding or national adoption is presumed.

### Suggested research questions

1. How can national identity assurance be bound to arbitrary digital communications without publishing the holder's identity or enabling cross-platform tracking?
2. How can proof references remain compact, portable and independently verifiable across untrusted platforms?
3. How can issuance, expiry, uniqueness and revocation controls operate without creating a registry of public speech?
4. How can the same trust model be applied to text, incident reports and authenticated voice sessions under degraded connectivity?
5. How can an open SDK achieve practical adoption without requiring mandatory identity checks or platform migration?

### Prototype acceptance criteria (proposed)

- A test credential holder can authorize a message through a browser client.
- A second independent client verifies the original content and detects a meaningful alteration.
- Copying the original text and marker between at least two supported platforms preserves verification where the content is retained intact.
- A copied marker on different text does not validate.
- The verifier distinguishes valid, invalid, unavailable and unsigned content.
- The demonstration exposes no legal identity or raw CPR number in public proofs.
- A threat model, canonicalization test vectors and a documented path to emergency integration are delivered.

## 13. Prior art and differentiation

The project should not claim to have invented digital signatures, zero-knowledge proofs, pseudonymous credentials or content-level authentication.

- **SecurePost (2018):** Academic work demonstrated anonymous group-authorized social media posts with browser-based verification and content integrity checks [9].
- **not.bot:** A commercial offering describes passport-backed identity and portable content signatures. This is substantial overlapping prior art; its documentation is a vendor claim, not an independent security audit [10].
- **Meningspunktet:** A Danish social platform introduced MitID account verification but emphasized named rather than anonymous participation [11].
- **AltID:** Denmark's national digital identity wallet provides relevant infrastructure for selective sharing of identity attributes, not evidence that the proposed cross-platform message-signing protocol already exists [2].
- **PGP/OpenPGP, Nostr and C2PA:** Established approaches to signed messages, portable signed events and content provenance provide useful precedents, but do not inherently establish the proposed Danish civil-registration assurance profile.

The potential differentiator is the combination of national civil-registration assurance, anonymous credential presentations, compact text markers, browser and keyboard distribution, open national governance, voluntary platform adoption and reuse in emergency communications.

No identical Danish public implementation has been established from the sources reviewed here. This is not an exhaustive Danish market, academic, patent or unpublished-project search. The strongest defensible claim is a proposed distinctive Danish implementation and adoption model, not proven worldwide novelty or an unconditional claim to be Denmark's first.

## 14. European expansion

The protocol should avoid hard-coding MitID or Danish identity semantics into its cryptographic core. National adapters should translate verified attributes into explicit, versioned claim types and assurance policies. An international trust framework must specify which issuers may attest to which claims and how equivalent assurance levels are recognized.

Denmark could be the initial jurisdiction, with later Nordic and EU interoperability evaluated against the evolving EUDI Wallet ecosystem. Country prefixes are routing or presentation hints only; a trusted proof must substantiate the jurisdiction and exact claim.

## 15. Proposed public description

> Authenticated Pseudonymity is an open-source digital trust infrastructure designed to allow individuals to cryptographically authorize digital communications using nationally verified identity credentials, without publicly disclosing their legal identity. Its initial application enables portable verification of individual social media statements through browser extensions and mobile input tools. The same technology is designed for integration into resilient emergency communications, authenticated incident reporting and secure operational coordination. The framework enables voluntary adoption by existing platforms without requiring mandatory identity verification or exclusion of unverified users.

**Authenticate the message, preserve the individual's privacy, and make trust independent of the platform.**

---

## References and starting points

Sources checked 4 December 2026 unless otherwise noted. References support factual context, not the security or funding approval of the proposed system.

1. Signicat, [MitID attributes reference](https://developer.signicat.com/identity-methods/mitid/attributes-reference/) and [Authentication REST API integration](https://developer.signicat.com/identity-methods/mitid/integration-guide/auth-api-mitid/).
2. Danish Agency for Digital Government, [AltID](https://digst.dk/altid); official [AltID information in English](https://lifeindenmark.borger.dk/apps-and-digital-services/altid).
3. W3C, [Data Integrity BBS Cryptosuites v1.0, September 2026 Candidate Recommendation Draft](https://www.w3.org/TR/2026/CRD-vc-di-bbs-20260910/).
4. IETF, [RFC 8785: JSON Canonicalization Scheme](https://www.rfc-editor.org/rfc/rfc8785).
5. Apple, [Creating a custom keyboard](https://developer.apple.com/documentation/uikit/creating-a-custom-keyboard), [Handling text interactions](https://developer.apple.com/documentation/uikit/handling-text-interactions-in-custom-keyboards), and [Configuring open access](https://developer.apple.com/documentation/uikit/configuring-open-access-for-a-custom-keyboard).
6. Android Developers, [Create an input method](https://developer.android.com/develop/ui/views/touch-and-input/creating-input-method) and [InputConnection](https://developer.android.com/reference/android/view/inputmethod/InputConnection).
7. OS2, [Public Digitalization Network — English introduction](https://www.os2.eu/in-english).
8. DIREC, [New NextGen Cybersecurity Challenge calls for radical ideas](https://direc.dk/new-nextgen-cybersecurity-challenge-calls-for-radical-ideas/), 20 November 2026; [competition website](https://nextgencyber.dk/public/direc/ngc/competition).
9. Nekrasov et al., [A user-driven free speech application for anonymous and verified online, public group discourse](https://link.springer.com/article/10.1186/s13174-018-0093-4), 2018.
10. not.bot, [Product overview](https://not.bot/learn/overview/) and [Content provenance and digital signatures](https://not.bot/learn/content-provenance/).
11. DKCERT, [Meningspunktet opens — a new Danish social medium launches](https://www.cert.dk/news/2025-08-27/Meningspunktet-aabner-et-nyt-dansk-socialt-medie-lanceret), 27 August 2025.
12. Additional technical starting points: [OpenPGP RFC 9580](https://www.rfc-editor.org/rfc/rfc9580), [Nostr protocol](https://github.com/nostr-protocol/nips), [C2PA](https://c2pa.org/), and [Messaging Layer Security RFC 9420](https://www.rfc-editor.org/rfc/rfc9420).

**Document status:** Proposed architecture, not a finalized protocol, implemented system, legal assessment or approved grant application. The marker syntax, architecture, component names, credential policy, licensing and milestones are illustrative design decisions for discussion. Security claims require implementation, testing and independent review.
