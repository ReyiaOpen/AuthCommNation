# Connecting to MitID: effort, cost and renewal

**First assessment, December 2026.** The demonstrator uses a mock identity broker.
This page records what replacing it with MitID would take, what the sign-ins would
cost, and why a person signs in once a year although a credential lasts a month.

The prices and broker facts below come from public pages found by web search. They
were not checked against the primary pages directly, and none of this is legal
advice. Confirm every figure before relying on it.

## In short

* **The code is the small part.** One module is replaced by a standard OpenID
  Connect client. Nothing in the protocol, the clients or the verifier changes.
* **The paperwork is moderate.** A contract with a certified broker, onboarding
  measured in days to weeks, and the obligations that come with it.
* **One question could block it.** Nothing found so far says whether a service
  provider may use a MitID sign-in to issue a credential that the person then
  uses elsewhere, anonymously. That needs an answer before further investment.
* **The sign-ins are cheap.** One sign-in per person per year. The monthly
  renewals in between go to the issuer alone and involve no MitID sign-in. At the
  wholesale rate that is under DKK 0.20 per person per year.

## What changes in the code

The issuer was written in the shape of a real broker integration. Its mock broker
(`crates/civic-proof-issuer/src/mock_broker.rs`) hands the issuer exactly three
facts, and the issuer needs nothing else:

| Fact | From a MitID broker |
|---|---|
| A stable, pseudonymous identifier for the person | The MitID UUID |
| The assurance level of the sign-in | The level-of-assurance claim |
| Whether the person has a CPR number | A yes/no claim: Signicat documents `mitid_has_cpr`, Signaturgruppen `mitid.has_cpr` |

Because brokers expose the last one as a yes/no, **the issuer never needs the CPR
number itself**. That avoids the separate CPR-matching step, in which the person
types their number, and the question of a legal basis for handling CPR numbers.
What exactly the yes/no claim guarantees should be confirmed with the broker.

The work:

1. Replace the mock broker with an OpenID Connect client against the chosen
   broker: redirect to the broker, handle the callback, validate the ID token,
   map its claims to the three facts above.
2. Test against the broker's test environment with MitID test identities.
3. Make the issuer production-grade. This is where most of the effort goes:
   a signing key held in protected hardware instead of the public demo seed,
   HTTPS hosting, a ledger of enrollments and renewals that survives a restart
   and is protected like the personal data it is, and a trust policy entry that
   is no longer flagged as demo.

A rough estimate is a few days for steps 1 and 2 and one to two weeks in total
for something fit for a pilot.

## What it takes outside the code

* **A certified broker is required.** Service providers cannot connect to MitID
  directly.
* **Onboarding takes days to weeks.** One broker's documentation describes about
  a week for approval of test access and another week or so for production,
  including an acceptance test. Another says a company registered in Denmark can
  go to production almost immediately.
* **Obligations flow down.** Brokers pass MitID's terms on to service providers in
  their contracts, including compliance with data-protection law and MitID's
  rules for user experience and branding.
* **A government operator would use NemLog-in.** It is the public sector's broker.

## The open question: is this use permitted?

A MitID sign-in normally authenticates a person to one service for one session.
Here it would be used to issue a credential that the person keeps and presents
elsewhere without identifying themselves. Whether MitID's terms and a broker's
contract allow that is not answered by anything public that was found. The
concept paper already lists broker authorization as an open matter.

The monthly renewal sharpens the question. One sign-in now stands behind up to
fifteen months of credentials, issued one month at a time without the person
authenticating again. A broker or the agency may see that differently from a
credential issued once.

Put the question to a broker, and to the Agency for Digital Government, early.

## What the sign-ins cost

MitID charges brokers per sign-in. The published wholesale price list, effective
1 January 2026 and excluding VAT:

| Component | DKK per sign-in |
|---|---|
| Authentication request | 0.078 |
| Supplement for the package model | 0.00996 |
| Development contribution | 0.100 |
| **All three** | **0.188** |

Whether all three apply to every sign-in was not confirmed; the totals below
assume they do. A commercial broker's list price is higher: one publishes DKK 0.28
per sign-in plus a subscription.

For public authorities the law funds MitID usage jointly across the public sector,
so an agency running the issuer would probably not be invoiced per sign-in. The
underlying cost would still be close to the wholesale rate. For scale: NemLog-in
handled 28 to 30 million sign-ins a month in December 2024.

### Per year, at one sign-in per person

A sign-in opens an enrollment period of about a year. Renewing the credential
each month and changing pseudonym need no sign-in. A second sign-in in a year
happens only when someone moves to a new device without the old wallet.

| People enrolled | Sign-ins a year | Wholesale (0.188) | Broker list price (0.28) |
|---|---|---|---|
| 500,000 | 0.5 million | DKK 94,000 | DKK 140,000 |
| 1.5 million | 1.5 million | DKK 282,000 | DKK 420,000 |
| 5 million | 5 million | DKK 940,000 | DKK 1.4 million |

Under the first schedule this project used, a credential lasted two months and
each renewal was a sign-in: 9 million sign-ins a year for 1.5 million people, or
DKK 1.7 to 2.5 million.

## Why one sign-in a year, with credentials that last a month

A MitID sign-in costs money and the person's attention. A credential that lasts
long is dangerous if it is copied. The two pull in opposite directions only if
every new credential needs a sign-in. Here it does not.

A sign-in opens an **enrollment period** that runs to 31 March of the following
year. Within it the wallet fetches a new credential every calendar month, directly
from the issuer, by showing a token and a proof made with the credential it
already has ([protocol, section 5](../spec/protocol.md)). MitID is not involved
and is not charged.

| | Two-month credential, sign-in each time (first) | Yearly credential (second) | Monthly credential, yearly sign-in (now) |
|---|---|---|---|
| Sign-ins per person per year | 6 | 1 | 1 |
| Who shares the dates a proof shows | Everyone enrolled in those two months | Everyone who enrolled that year | Everyone holding a credential that month |
| How long a copied credential keeps working | Up to 2 months | Up to 15 months | To the end of the month |
| How stale the claim can be | 2 months | 15 months | 15 months |
| What the issuer sees of a person | A sign-in every two months | A sign-in a year | A sign-in a year, and one renewal a month from the wallet |

The last column buys the short credential life of the first design at the sign-in
cost of the second. It has two prices.

The issuer hears from every wallet once a month. It learns that the wallet is in
use, not what it signs. And it has to keep a ledger: per person, a token, the
month last issued, and how many pseudonyms the person has started this year. That
ledger is personal data and needs the protection the mock does not give it.

Staleness is unchanged, because eligibility is still checked only at sign-in. That
matters little for civil registration, which almost never changes. It would
matter for a role such as "active-duty responder", which should use a short
enrollment period. Different claims can use different periods.

A copied *wallet*, as opposed to a copied credential, can renew. Then two wallets
compete for each month's credential, and the person ends it by signing in again
([threat model, A1](../spec/threat-model.md)). Hardware-protected storage is still
the priority before production.

The overlap into the first quarter lets the yearly sign-ins spread out. Someone
who first enrolls late in a year signs in again in the following first quarter,
so their first year can take two sign-ins.

## Next steps

1. Open a test account with one broker and wire the issuer to its test
   environment.
2. In parallel, ask that broker whether issuing a reusable anonymous credential
   from a MitID sign-in is permitted, and raise it with the Agency for Digital
   Government.
3. Confirm the price components and the meaning of the has-CPR claim.

## Sources

* MitID, broker prices: <https://www.mitid.dk/en-gb/broker/prices/>
* MitID, the broker role: <https://mitid.dk/en-gb/broker/broker-role>
* Signicat, MitID attributes reference: <https://developer.signicat.com/identity-methods/mitid/attributes-reference/>
* Signicat, CPR matching: <https://developer.signicat.com/identity-methods/mitid/add-on-services/cpr-matching/>
* Signicat, MitID requirements: <https://developer.signicat.com/identity-methods/mitid/requirements/>
* Signaturgruppen broker, MitID: <https://signaturgruppen-a-s.github.io/signaturgruppen-broker-documentation/idps/mitid.html>
* ZignSec, MitID onboarding process: <https://docs.zignsec.com/?p=10944>
* Criipto, pricing: <https://criipto.com/pricing>
* Agency for Digital Government, NemLog-in information meeting, March 2025: <https://digst.dk/media/fwmdsdpr/praesentation-informationsmoede-viderefoerelse-af-nemlog-in-4-marts-2025.pdf>
* Act on MitID and NemLog-in, no. 783 of 2021: <https://www.retsinformation.dk/eli/lta/2021/783/pdf>
