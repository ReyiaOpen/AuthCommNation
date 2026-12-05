# Building it for another country

**First assessment, December 2026.** Only the Danish version exists, and only as
a prototype with a stand-in for MitID. This page describes what another country
would have to bring, what it could reuse, and where the design should make
anyone hesitate. The facts about other countries' systems come from general
knowledge and a web search. None of them has been confirmed with the bodies
named, and none is legal advice.

## In short

* The design is not Danish. **Three things are national: the login, the fact
  that is confirmed, and the body that issues credentials under that country's
  law.** Everything else is shared.
* A country needs a trusted digital login, a register it can answer "yes or no"
  from, a legal basis, and an issuer people have reason to trust.
* Each reader's checker keeps its own list of the countries it accepts. No
  country has to be trusted by anyone who does not choose to.

![Each country brings its own login and its own fact. Everything else is shared](images/other-countries.svg)

## What is national and what is shared

| National | Shared |
|---|---|
| The login. In Denmark, MitID | The code that travels with a message |
| The fact that is confirmed. In Denmark, having a CPR number | How a message is signed and how it is checked |
| The wording of the label a reader sees | The browser extension, the checker, the moderator bot |
| The issuer, its oversight, and the law it works under | One pseudonym at a time, tags, receipts, checking after ten years |
| How often people sign in, and how many pseudonyms a year | The rule that a proof never contains an identity |
| Who runs a shared record of public debate, and under which law | The method for comparing comments, so that records from different countries can be compared |

The national part is small in code and large in everything else. The same was
found for Denmark: replacing the stand-in with MitID is days of programming and
months of agreements ([MitID assessment](mitid-integration.md)).

## What a country has to bring

1. **A trusted login.** A national or bank-issued eID that most residents have,
   at a known level of assurance.
2. **A fact worth confirming.** Something a register can answer with yes or no:
   registered in the population register, resident, of age. The issuer should
   never need the underlying number or name, only the answer.
3. **Permission.** A legal basis for confirming that fact, and the eID
   provider's agreement that a login may be turned into a credential the person
   uses elsewhere without identifying themselves. For Denmark this question is
   still open.
4. **An issuer worth trusting.** A body that decides who gets a credential and
   keeps its signing key safe. It should be independent of anyone with a stake
   in public debate, and open to inspection.
5. **A label that does not overpromise.** "Registered in the population
   register" is not "citizen" and not "lives here". Each country has to word its
   own label and say what it does not mean.
6. **Choices that are political, not technical.** How many pseudonyms a year.
   How often people sign in. Who may run a proof store. Whether there is a
   credential for people outside the main register.

## What changes in this codebase

For a developer, adding a country is four changes. Nothing else moves.

| Change | Where |
|---|---|
| Define the claim: an identifier such as `SE_POPULATION_REGISTERED`, its country code, the label and what it does not establish | `crates/civic-proof-core/src/claims.rs` |
| Connect the issuer to that country's eID in place of the mock sign-in. The issuer needs three things from it: a stable identifier for the person, the assurance level, and the yes-or-no fact | `crates/civic-proof-issuer/src/mock_broker.rs` and the claim the issuer names, which is fixed to the Danish one today |
| List the issuer, its country and its keys in the trust policy that checkers use | `config/demo-trust-policy.json` |
| Translate the texts people see | The extension and the command-line tool are in English only |

The code on a message then begins `[cp1:SE:…]` instead of `[cp1:DK:…]`. The two
letters are a hint for people and are never trusted. What a reader is shown
always comes from the checked proof.

The list of claims is compiled into the software today. With several countries
it would need to be a published, governed registry instead.

## Starting points, country by country

A sketch of where one might begin. Each row would need the kind of assessment
that was done for MitID.

| Country | A login that could play MitID's part | Worth knowing |
|---|---|---|
| Denmark | MitID, with the CPR register | The prototype. Denmark's identity wallet, AltID, launched in June 2026 and still relies on MitID to set up |
| Sweden | BankID, with the personal identity number | Issued by banks, used by almost all adults |
| Norway | BankID and MinID, with the national identity number | Public services are reached through a common login portal |
| Finland | Bank identifiers and the mobile certificate, under the Finnish Trust Network | Personal identity code |
| Estonia | ID card, Mobile-ID and Smart-ID | A long-established national eID |
| Germany | The online function of the national identity card | It already gives each service its own pseudonym for a person. That is close in spirit to this design, though the pseudonym changes with a new card |
| Netherlands | DigiD | Private use of the citizen service number is tightly restricted, so a yes-or-no answer matters even more |
| Any EU country | The European Digital Identity Wallet | See the next section |
| United Kingdom | GOV.UK One Login | No population register. Plans for a national digital ID changed more than once during 2026, so check the current position |
| United States | No national eID. State-issued mobile driving licences are spreading | A credential would have to start at state level |
| India | Aadhaar | Very large and based on biometrics. Its use by private parties is limited by law |
| Singapore | Singpass | Used by nearly all residents |

## The European route

Under the revised eIDAS regulation, Regulation (EU) 2024/1183, every member
state has to offer its residents a digital identity wallet. The deadline is 24
December 2026. Reporting in September 2026 expected most member states to miss
it, and several to launch a first version that does less than the regulation
asks.

Two points in the regulation matter here. Wallets have to let people create
pseudonyms and keep them on their own device. And a service may not refuse a
pseudonym where the law does not require it to know who the person is. Civic
Proof is one way to make pseudonyms of that kind useful in public: stable enough
to count, and not linkable from one place to another.

The realistic first step is the same in every member state: use the wallet, or
the national eID behind it, as the login, exactly as MitID is used here. Issuing
this kind of credential *from* the wallet itself depends on how the wallet's
technical specifications develop, and that is unsettled.

## Across borders

A reader's checker decides which issuers it trusts. A Danish forum could accept
Danish and Swedish signatures side by side. Each would be shown under its own
label, and the forum could treat them alike or differently.

Three consequences:

* **A person with two countries' eIDs has two pseudonyms,** one from each. "One
  person, one voice" holds within a country, not across them.
* **Nobody has to trust a foreign issuer.** A checker that does not list an
  issuer shows its signatures as "unknown issuer", never as verified.
* **Old signatures stay checkable** only while the issuer's old keys stay on the
  lists that checkers use. Across borders, someone has to keep those lists.

## Where to hesitate

The mathematics keeps an issuer from seeing what people sign. It does not make
an issuer honest.

* An issuer **can refuse credentials** to people it dislikes.
* An issuer **can hand out false ones**, and so create signed voices that belong
  to nobody.
* A government **can make signing compulsory**, or let platforms do so.
* Where a large share of people have no eID, the system **adds to their
  exclusion**.

So the design fits countries where the eID is widespread, the issuer can be
independent and inspected, and the law protects the choice not to sign. Where
that is not the case, the same software would work, and would not deserve the
trust the label asks for. Readers elsewhere can then leave that country off
their list.

## Sources

Found by web search in December 2026 and read as summaries. Not checked against
the primary pages line by line.

* Regulation (EU) 2024/1183, overview: <https://en.wikipedia.org/wiki/Regulation_(EU)_2024/1183>
* European Data Protection Supervisor, formal comments citing the pseudonym
  provisions: <https://www.edps.europa.eu/system/files/2024-12/2024-0718_d3046_formal_comments_en.pdf>
* Euronews on the wallet deadline (September 2026):
  <https://www.euronews.com/2026/09/16/eu-digital-wallet-24-of-27-members-will-miss-the-deadline>
* Danish Agency for Digital Government on eIDAS2 and the wallet:
  <https://en.digst.dk/systems/eid-and-single-digital-gateway/eidas2-and-the-digital-identity-wallet/>
* Biometric Update on the launch of AltID (June 2026):
  <https://www.biometricupdate.com/202606/denmark-launches-altid-digital-wallet-for-proof-of-age-identity>
* German identity card, the pseudonym function:
  <https://personalausweisportal.de/Webs/PA/EN/business/technology/pseudonym/pseudonym-node.html>
* UK government, digital ID scheme explainer (March 2026):
  <https://www.gov.uk/government/publications/digital-id-scheme-explainer/digital-id-scheme-explainer>
* Overview of national digital identity systems:
  <https://en.wikipedia.org/wiki/National_digital_identity_systems>
