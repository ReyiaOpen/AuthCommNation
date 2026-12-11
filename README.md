# Civic Proof

**English** · [Dansk](README.da.md)

**Show that a message comes from a real, registered person, without saying who.**

Online, nobody can tell whether a message was written by a real person, by a
machine, or by one person pretending to be a thousand. The usual answer is to
make everyone identify themselves. That ends anonymity.

Civic Proof is a third way. A person adds a short code to a message. The code
shows that someone with a Danish CPR number approved exactly that text. It does
not show who.

```text
I think Denmark needs a broader discussion about digital sovereignty.

[cp1:DK:7kF9mX2pQ8vL4sT6zR2AQA]
```

![A signed post, and what a reader sees when checking it](docs/images/verified.png)

> **This is a research prototype.** It is not connected to MitID or CPR. The
> sign-in is a stand-in with made-up people, and nobody outside the project has
> reviewed the security. It shows that the idea works. It is not ready for use.

## What it could help with

![Today one person can look like a crowd. With signed messages each registered person counts once](docs/images/problems.svg)

Civic Proof helps where the trouble is not knowing whether a voice is a real
person, or how many people are really speaking.

| Problem today | What changes | What it does not fix |
|---|---|---|
| **Fake crowds.** One person, company or state runs thousands of accounts, and AI can now write for all of them. In 2017, nearly 18 of the 22 million comments sent to one US regulator were fake. | A signed message comes from a registered person, and each person has one pseudonym. A crowd of signed voices is a crowd of people. | Fake accounts can still post without a signature. |
| **Foreign influence campaigns.** States and paid operators pose as ordinary locals, to split a debate and wear it out. Romania's 2024 presidential election was annulled after reports of one. For Denmark the question is when, not whether: the intelligence services rate it highly likely that the country is a priority target. | A signed voice needs a real, registered person behind it. A campaign can no longer make a thousand local voices out of nothing. | Unsigned accounts remain. A campaign can still try to rent real people, one voice each. |
| **Altered quotes.** Words are changed and passed on. | Change one word and the check fails. | Pictures, sound and video. |
| **Fake reviews.** Banned in the EU and the US, and still common. | A site can hold everyone to one review per product. | A real person can still write a dishonest review. |
| **People leaving the debate.** Danish studies find that many hold back because of the tone, young people and women most. | Those who run a debate can give signed voices room, slow the accounts that do not sign, and make a ban hold. | It makes nobody kinder. |
| **Flooded consultations.** Public hearings and inboxes filled with messages from no one. | An authority can count people instead of messages, without collecting names. | It shows only that the person has a CPR number. Never the number itself, and not citizenship or an address. |

It never decides what is true. A registered person can be wrong, can lie, and
can sign text that a machine wrote. What changes is that a real person stands
behind the words, and that each person counts once.

That still helps with truth. Much of what people have wrongly come to believe
reached them through fake accounts. A false claim looks credible when a crowd
appears to repeat it, and research on the 2016 US election found fake accounts
doing exactly that work: pushing false stories in their first moments, until
real people picked them up and passed them on. Without the fake crowd, a false
claim has to stand on the word of the real people willing to sign it.

It also carries risks. The largest is that messages without a signature begin to
look suspect, and that people who cannot sign are pushed out. More in
[What it could do for public debate](docs/society.md).

### A threat to well-functioning democracy

Foreign influence campaigns are not a risk that may or may not arrive. They are
running now, they get cheaper every year, and every large, open platform is a
target. For a country and for a platform alike, the question is when, not
whether.

This is not a fringe worry. Each year the World Economic Forum asks global
leaders and experts to rank the risks facing the world, and publishes the result
for its meeting in Davos. Misinformation and disinformation came first among all
risks for the next two years in 2024 and again in 2025, and second in 2026.

The reason is simple. A democracy runs on decisions that people have argued
over in the open: about energy, hospitals, defence, and what to do in a crisis.
Those decisions are only as good as the debate behind them. When nobody can
tell who is real, the debate stops working, and bad decisions follow. Bad
governance does not stay inside politics. It decides whether the power stays
on, and whether everything else in a society keeps working.

Left unanswered, this could destroy well-functioning democracy in the western
world. Not in one blow, but by making its debates worthless and its results
disputed. One European election has already been annulled after reports of such
a campaign.

![How fake voices wear a debate down, and where signed messages break the loop](docs/images/trust-loop.svg)

**It is the platforms' problem too.** What a platform offers is other people.
When readers can no longer tell whether the others are real, they believe less,
so they post less, and the fake voices become a larger share of what is left.
The healthy and interesting part of the debate dies first. A platform can live
with rudeness. It has little left to offer once its users conclude that nobody
on it is real.

The platforms remove fake accounts by the billion, and that has not brought the
trust back. A "verified" mark that a platform sells does not help either: in
2025 the EU fined X because its mark could be bought without any check. Civic
Proof gives platforms a signal they cannot make themselves: how many real,
registered people stand behind a debate, without the platform collecting
anyone's identity.

## How it works

![Three steps: sign in once a year, sign a message on your own device, anyone can check it](docs/images/how-it-works.svg)

1. **Sign in once a year.** You sign in with MitID. The issuer learns one thing:
   that you have a CPR number. It puts a digital credential on your own device.
2. **Sign a message.** When you choose to, your device adds a short code to a
   message you wrote. You see the exact text first, and you approve it.
3. **Anyone can check.** A reader, on any website, can check two things: the
   text has not been changed, and a registered person approved it.

MitID and the issuer take part in step 1 only. They are not contacted when you
write. They cannot see what you sign, or where.

## Works on any social media, without their help

![The code is ordinary text. Four ways to sign and check it, none built by the platform](docs/images/works-anywhere.svg)

The code is ordinary text. It goes wherever text can be posted, so no social
media company has to build, approve or change anything. People keep the accounts
they already have.

There are four ways to use it:

| Way | What it does | State |
|---|---|---|
| **Browser extension** | Adds a Sign button to the text fields of a website, and shows a badge beside signed posts. You switch it on for the websites you choose. | Built. Tested on two demo websites, not yet on real ones |
| **Copy and check** | Copy any post, with its code, into the checker. This works for every app, because it needs only the text. | Built |
| **Phone app** | An app for Android and one for iPhone that sign and check on the phone itself. On Android, "Sign with Civic Proof" also appears in the menu on selected text in other apps. | Both are built. Neither has been run on a real phone ([details](docs/mobile-apps.md)) |
| **Moderator bot** | Checks the posts in a community and says what it found, so readers do not have to install anything. | Built for Reddit. Never run on Reddit |

A platform can also choose to build the check in. That makes it more
convenient. It is not needed for the system to work.

Two limits. A website that rewrites what people post, for example by shortening
links, breaks the check for that post. And a website can imitate the extension's
badge, so the extension's own window has a checker that a website cannot
tamper with.

## Three promises

| | What it means |
|---|---|
| **Private** | The proof never says who you are. Not to readers, not to the website, not to the state. |
| **One person, one voice** | A person has one pseudonym at a time, so one person cannot pose as a crowd. |
| **Lasting** | A message that checks out today can still be checked in ten years. |

## One person, one voice

![One year: one MitID sign-in, a new credential each month, and one pseudonym at a time](docs/images/one-year.svg)

A pseudonym is a stand-in name. It stays the same from one message to the next,
and it says nothing about who you are.

* You have **one** pseudonym at a time.
* You can swap it for a new one **three times a year**. A swap starts with the
  next month.
* You sign in with MitID **once a year**. In between, your device renews the
  credential by itself every month.

The aim is more signed posts, not fewer. A signed post is what a debate wants:
one real person, counted once. So limits belong on the other side. A website can
slow the accounts that do not sign, which is where fake crowds come from, and
leave signed people free to post. It can do that without knowing who anyone is.

Because each person has one pseudonym, a hundred signed posts from one person
show up as one voice, not a hundred. A fresh start stays possible, but it is
rationed.

One limit on signed posts does make sense: repeats. Every signed post carries
its own code, so a website can tell when the same post is being pasted again and
again, by anyone, and count it once.

A campaign's next move is to reword the post. A [small tool](analysis/) in this
repository catches that. It groups comments that say much the same thing and
reports how many real people stand behind each group: "500 similar comments,
from 3 people" reads very differently from "500 similar comments, from 480".

## Two ways to sign

![A public post carries a tag for the day. A message bound to one platform carries a tag that lasts there](docs/images/two-ways.svg)

**A public post** can be checked wherever it is copied. A website can count how
many posts one person signs in a day. It cannot follow that person from one day
to the next.

**A message bound to one website** counts only there. The website sees the same
person each time, month after month. That is what a dating profile, "one review
per customer" or a ban that holds needs. No other website can recognise the
person.

## Checkable in ten years

![A message signed in 2026 can still be checked in 2036, from a saved copy](docs/images/ten-years.svg)

A credential lasts one month, but a signed message has to last much longer. So
when a message is signed, a dated receipt is stored with its proof. The receipt
shows that the proof existed while the credential was valid.

Anyone can save the proof and its receipt as one small file. With that file the
message can be checked years later, even with no service running.

## What "verified" means

| It tells you | It does not tell you |
|---|---|
| The text is exactly what was approved | That the text is true |
| The person who approved it has a Danish CPR number | Who that person is |
| | That they are a Danish citizen, or live in Denmark |
| | That a human typed it |
| | That the account posting it belongs to the signer |

**Not saying who is deliberate.** A signature that names nobody cannot name the
wrong person, and it leaves no register of who wrote what. It lets people stand
behind their words as real people without being found.

Signing is voluntary. A message without a code is simply unverified. It gets no
warning label, and it is never shown as fake. A website may give accounts that
do not sign less room, as many already do with new accounts. If something is out
of service, a message shows as "could not check", never as fake.

## Who learns what

| | Learns | Never learns |
|---|---|---|
| **MitID** | That you signed in to the issuer, once a year | What you write |
| **The issuer** | That you have a CPR number, and that your device renews each month | What you sign, or where |
| **The proof store** | A locked proof it cannot read, and the date it arrived | Who stored it, or what it says |
| **A website** | A tag, to count posts or to recognise a returning member | Who you are |
| **A reader** | That a registered person approved the text | Who you are |

## What it would cost

One MitID sign-in per person per year. At MitID's published wholesale price that
is about DKK 0.19 per person per year, or roughly DKK 280,000 a year for 1.5
million people.

These figures come from public price lists found by search. They have not been
confirmed with MitID. See [the MitID assessment](docs/mitid-integration.md).

## What government and researchers could learn, without knowing who anyone is

![A shared record of public debate that never holds who said what](docs/images/research-database.svg)

As people post, each public comment can be turned into a small record on the
side: the day, the community, whether it was signed, and a set of numbers that
describe its wording. Nobody posting has to do anything.

A person's own phone can also work out those numbers for a message they sign,
so the text passes through nobody else. That would be the person's choice, and
switched off until they turn it on.

Collected in one place, such records answer questions nobody can answer today:

* **How many people hold this view?** Not how many times it was posted.
* **Is this wave many people, or a few accounts?**
* **How much of the debate is signed,** and is that growing?

An authority could use it for a public consultation. Researchers could measure
influence campaigns without collecting personal data. The public could be shown
the totals.

People stay anonymous. A record holds no text, no name, no account and no time
of day, and nothing in it follows a person for more than one day. Whether that
meets the law's meaning of anonymous has not been assessed.

Such a database is only worth having if it is run by a body independent of the
platforms and of the government of the day. The record format and the tools that
make it exist here. The database itself does not. More in
[A shared record of public debate](docs/research-database.md).

## Other countries

![Each country brings its own login and its own fact. Everything else is shared](docs/images/other-countries.svg)

Civic Proof is not tied to Denmark. Three things are national. Everything else
is shared.

| National | Shared by everyone |
|---|---|
| The login. In Denmark, MitID | The code, and how it is checked |
| The fact that is confirmed. In Denmark, having a CPR number | The browser extension, the checker and the other tools |
| The body that issues credentials, and the law it works under | The privacy rules: one pseudonym at a time, and no identity in the proof |

A country needs four things: a trusted digital login, a register that can answer
yes or no, a legal basis, and an issuer that people have reason to trust.
Sweden, Norway, Finland and Estonia have the first two. Germany's identity card
already gives each service its own pseudonym. The EU's digital identity wallet
is meant to give every member state a login of this kind. Denmark's version,
AltID, launched in June 2026.

Every checker keeps its own list of the countries it accepts. A Danish forum
could accept Danish and Swedish signatures side by side, each under its own
label.

One warning. The design stops an issuer from seeing what people sign. It cannot
stop a government from refusing credentials to some people, handing out false
ones, or making signing compulsory. Where the issuer cannot be trusted, readers
elsewhere can leave that country off their list.

Only the Danish version exists, as a prototype. More in
[Building it for another country](docs/other-countries.md).

## Where it stands

**Built and tested as a prototype:** the rules, a browser extension, a
command-line tool, an issuer with a stand-in for MitID, a proof store, a
moderator bot for Reddit, a tool that groups similar comments and makes
anonymous records of them, and a page for trying it out.

**Open before any real use:**

* **Permission.** Nobody has confirmed that MitID's terms allow a sign-in to be
  turned into a reusable, anonymous credential. This is the first question to
  settle.
* **Review.** There has been no independent security review.
* **Stolen devices.** A copied credential works until the end of its month.
  Protection built into the device is needed.
* **Bans.** A banned person can come back under a new pseudonym, up to three
  times a year. Whether three is the right number is a political choice.
* **Dates.** The date on a receipt is the proof store's word. Nothing
  independent confirms it yet.
* **Real websites.** It has been tested on two demo websites, not on existing
  services. The Reddit bot has never run on Reddit.
* **Phones.** There is an Android app and an iPhone app, on top of one shared
  wallet that is tested. Neither has been run on a real phone yet, and neither
  asks for a fingerprint or a face before signing.
* **Text only.** Pictures, video and links are not covered.

The full list is in the [threat model](spec/threat-model.md).

## Common questions

**Does this end anonymity online?**

No. Signing is voluntary, and a signature never says who you are. It says one
thing: that you are registered in Denmark.

**Can the state see what I write?**

No. MitID is used once a year, to hand out the credential. It is not contacted
when you sign, and neither MitID nor the issuer can connect you to a message.

**Can one person still flood a debate?**

They can open many accounts, but they have one pseudonym, so everything they
sign shows up as one voice. A website can slow the accounts that do not sign,
which is where a flood comes from. And it can count a signed post once, however
many times it is pasted.

**What about people without a CPR number?**

They cannot sign with this credential. Their messages stay unsigned, without
any warning label. Where a website gives unsigned accounts less room, that
applies to them too. That is why other credentials matter, for example from
other countries, and they can be added in the same way.

**Doesn't AltID already do this?**

No. AltID proves something about you to one service, when that service asks: an
identity card, or that you are old enough. On social media that means checking
the account, and only on the platforms that have built it in. For an age limit
that is the right tool. Civic Proof works on the message. The proof goes with
the text, so it needs nothing from the platform, it follows the text when it is
copied somewhere else, and any reader can check it for themselves. A checked
account says nothing about a single post: the account can be sold, shared or
taken over afterwards, and a quote can be altered. The two fit together. AltID
could be the sign-in that hands out the credential, in place of MitID. More in
[Why the message, and not the account](docs/society.md#why-the-message-and-not-the-account).

**Why not a new social network that you enter with MitID?**

It would be simple, and everything in it would come from a real person. But the
company running it could trace every account to a person, and with that
everything the person writes there, for good. People would have to leave the
platforms where the debate is, and that debate would stay as it was. People
without MitID would be outside. And a post copied out of the network would
carry no proof with it. Civic Proof is meant for the platforms people already
use, and nobody holds the link between a person and what they sign. More in
[Why not a social network that you enter with MitID](docs/society.md#why-not-a-social-network-that-you-enter-with-mitid).

**Is it a weakness that a signature does not say who you are?**

No. It is the point. A signature says that a registered person approved the
text, and never which one. So it cannot name the wrong person when someone else
runs an account. There is no register of who wrote what to leak, to demand or to
sell. Nothing follows a person for life. And it is enough: to know that five
hundred comments came from five hundred people, nobody needs to know which
people. The price is that a signature cannot hold a named person to account.
Threats are dealt with as they are today, by the platform and the police. More
in [Not saying who is a feature, not a gap](docs/society.md#not-saying-who-is-a-feature-not-a-gap).

**Does "verified" mean the message is true?**

No. It means a registered person stands behind exactly that text. It does take
away the fake crowd that makes a false claim look widely believed.

## Read more

| | |
|---|---|
| The idea, in full | [Concept paper](docs/concept-paper.md) |
| What it could do for public debate, and the risks | [Public debate](docs/society.md) |
| Building it for another country | [Other countries](docs/other-countries.md) |
| A database for government and researchers | [A shared record of public debate](docs/research-database.md) |
| Apps for iPhone and Android | [Phone apps](docs/mobile-apps.md) |
| What connecting to MitID would take | [MitID assessment](docs/mitid-integration.md) |
| What can go wrong | [Threat model](spec/threat-model.md) |
| The evidence behind each claim | [Acceptance evidence](docs/acceptance.md) |
| Use in emergencies | [Emergency path](spec/emergency-integration.md) |
| The exact technical rules | [Protocol](spec/protocol.md) |
| Building, running and testing it | [For developers](docs/developers.md) |

## Licence

MIT. See [`LICENSE`](LICENSE).
