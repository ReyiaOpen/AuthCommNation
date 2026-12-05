# A shared record of public debate, without knowing who anyone is

**Design, December 2026.** The record format and the tools that produce it exist
in this repository and are tested on made-up comments. The database itself, the
body that would run it and the rules for access do not exist. This page describes
what such a database could give government and researchers, how it keeps people
anonymous, and where that could fail. It is not legal advice.

## In short

* As people post, each public comment can be turned into a small record **on the
  side**: a vector of its wording, the day, the community, and whether it was
  signed. Nobody posting has to do anything.
* A record holds **no text, no name, no account, no CPR number and no time of
  day**, and nothing in it follows a person for more than one day.
* Collected in one place, such records answer questions nobody can answer today:
  how many people really hold a view, whether a wave of comments is many people
  or a few accounts, and how much of a debate is signed.
* It is only worth having if it is run by a body independent of both the
  platforms and the government of the day.

![A shared record of public debate that never holds who said what](images/research-database.svg)

## What a record holds

One record per public comment, signed or not:

| Field | What it is | Why |
|---|---|---|
| `day` | The day the comment was posted | Debate is studied by day. Nothing finer is kept |
| `place` | The community or platform, as coarsely as the purpose allows | To compare places |
| `signed` | Whether a Civic Proof signature on it verified | The difference between a voice and an account |
| `person` | Only for signed comments: the day's tag, scrambled with a secret that only the database holds | To count different people within a day |
| `post` | Only for signed comments: the post's code, scrambled the same way | To count copies of one signed post once |
| `vector` | 256 numbers describing the wording | To find comments that say much the same thing |
| `fingerprint` | 64 bits, for nearly identical texts | To find near-copies quickly |
| `words` | How many words the comment has | To tell a slogan from an argument |

The vector is computed by fixed, public rules with no language model, so any two
bodies get the same numbers from the same text ([how](../analysis/README.md)).

## What it never holds

* **The text.** A reader of the database cannot read what anyone wrote.
* **A name, an account or a CPR number.** None of these reaches the database.
  Civic Proof itself never has the CPR number.
* **The time of day.** Only the day.
* **Anything that follows a person past one day.** A signed comment's tag
  already changes every day. The database scrambles it together with the day, so
  that even a tag made to last on one platform shows up as unrelated values on
  different days.
* **Anything that can be matched outside the database.** The scrambling uses a
  secret the database keeps. A record cannot be matched to a proof someone holds,
  or to a record in another database.

## What it could answer

**For a government or an authority**

* In a public consultation: how many different people stand behind each view,
  as opposed to how many responses arrived.
* During a wave of comments on a bill or a crisis: is this many people, or a
  few accounts repeating themselves?
* Over the years: how much of public debate is carried by people who sign, and
  is that share growing?

**For researchers**

* Measuring influence campaigns without collecting personal data: many similar
  comments, few or none of them signed, is a pattern that can be counted.
* Comparing platforms and communities on the same scale, because the vector is
  the same everywhere.
* Checking each other's results. The method is fixed and public, so a finding
  can be reproduced from the same records.
* Testing whether a measure worked, for example whether slowing unsigned
  accounts changed the share of repeated messages.

**For the public**

* Published totals anyone can look at: the share of signed comments, and the
  largest groups of similar comments with the number of people behind each.

## What it cannot answer, on purpose

* Who wrote something.
* What one person has written over time.
* What exactly was said.
* Whether similar comments were coordinated. People agree with each other, and
  a popular view looks the same as an organised one from many real people. The
  database shows the pattern. Judging it is for a person.

## How people stay anonymous, and where that could fail

| Risk | Safeguard | What remains |
|---|---|---|
| The text is worked out from a vector | The text is not stored. Record-level access only under agreement. Public outputs are totals | A short, guessable comment can be confirmed from its vector by someone who already suspects what it said |
| One person's comments are linked across days by how they write | The built-in vector follows subject matter, not style. Tags are cut at one day. Linking by style is forbidden by the access rules | A language model pointed at the same texts could do it. The texts are public, so this risk exists without the database. The database must not make it easier |
| A small group is exposed | Public outputs leave out any group below a fixed size, for example ten comments | In a small community, even a count can say something about a known person |
| A platform matches a record to an account | The database never receives accounts | The platform that supplied a comment knows which account posted it. That is true today, with or without this |
| The database is used to find and watch dissent | Independent operator. No text, no identity, nothing past a day. Published rules and published access logs | Who operates it is a political decision, and the wrong answer makes the rest worthless |
| The secret leaks | It is kept like a signing key. A leak allows matching one day's records to public proofs, nothing more | That is still a loss, and the day's records would have to be treated as exposed |
| A device sends a false vector for its own message | The proof that comes with it limits one person to one voice a day. Records from devices are counted apart | Nobody can check a vector for a text that is not public |
| Sending a record shows where the phone is on the network | Off by default. Sent later and through a relay | Not built. Until it is, contributing from a phone tells the receiver more than the record does |
| Records are flooded to mislead | Signed and unsigned are always counted apart | Unsigned floods will distort any total that mixes the two |

**The legal question is open.** Records without names can still count as personal
data under European law if anyone could link them back to a person, and comments
on politics reveal opinions, which the law protects specially. The design removes
what it can. Whether that is enough is for a data-protection assessment, not for
this page.

## Who should run it

Not a platform, because platforms have their own interest in how their debate
looks. Not the issuer of credentials, which must know as little as possible
about how credentials are used. Not a ministry with a stake in the debate.

A body with independence written into its mandate fits: a national statistics
office, a national library, or a consortium of universities. Three rules would
follow from the design:

1. **Totals are public.** Government gets the same published figures as everyone
   else.
2. **Record-level access is for research,** by agreement, for a stated question,
   with the access logged and the log published.
3. **The method is fixed and open.** Anyone can check how a record is made, and
   contribute records made the same way.

## How records get made

On the side, by whoever already sees the comments:

* **A platform** makes a record as it handles each new post.
* **A moderator bot** does it for a community. The Reddit bot in this repository
  already looks at every new comment and can group similar ones for its
  moderators ([bot](../reddit-bot/README.md)).
* **An authority** does it for the responses to its own consultation.
* **A researcher** does it from public posts.
* **A person's own phone or browser** can do it for a message they sign, so the
  text passes through nobody else on its way to a record
  ([phone apps](mobile-apps.md)).

Because the method is fixed, records from all five can be compared.

Records made on a person's own device are different in three ways, and the
design has to say so:

* **They cover only people who sign,** and only those who choose to take part.
  The unsigned side of a debate still has to be recorded by someone who sees it.
* **The device vouches for its own vector.** For a public post anyone can
  recompute it. For anything else it is the sender's word, so such a record is
  marked as coming from the writer and counted apart.
* **It cannot be used to look like many people.** The record comes with the
  proof for the message. The proof shows that a registered person signed some
  text that day, without showing the text, and a person has one tag a day.

It must stay a choice. An app computes a vector only for a message its owner
decided to sign and post, and sends it only if they have switched that on.

## What exists and what does not

| | State |
|---|---|
| The vector and fingerprint method, with pinned test values | Built ([`analysis/`](../analysis/)) |
| Grouping similar comments and counting the people behind each group | Built, for a file of comments and for comments as they arrive |
| The anonymous record format, with scrambled tags | Built (`analysis/src/research.mjs`), tested |
| An optional moderator alert in the Reddit bot | Built, off by default, never run on Reddit |
| The same vector method in the shared core, for phones and browsers | Built. Called from Kotlin in a test, with the same pinned values |
| Contributing a record from a person's own device, with its proof | Not built |
| The database, its operator and its access rules | Not built |
| Leaving out small groups from published totals | Not built |
| A data-protection assessment | Not done |
| Any trial with real comments | Not done |
