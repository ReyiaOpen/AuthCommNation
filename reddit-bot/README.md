# Civic Proof moderator bot for Reddit

A bot that checks Civic Proof markers in a subreddit's posts and comments and tells
readers and moderators what it found.

> **Not yet run against Reddit.** The bot was written from Reddit's API
> documentation and tested against a local stand-in for that API, with real
> signing and a real proof store. It has never talked to reddit.com. Start with a
> dry run in a test community. Like everything in this repository it is a research
> prototype using demo credentials.

## Why a bot

Reddit's built-in AutoModerator can match patterns, but it cannot fetch a proof or
check a signature. So it can notice that a comment contains something shaped like
a marker and nothing more. This bot does the actual check, with the same protocol
core the browser extension uses. [`automoderator.yaml`](automoderator.yaml) has
two AutoModerator rules that work well next to it.

There are two ways to run it. This directory is a stand-alone bot that polls
Reddit's classic API with its own account. [`../reddit-devvit/`](../reddit-devvit/)
is the same bot as an app for Devvit, Reddit's own app platform, which is what
Reddit now steers new developers to. Both share the code here that does not touch
Reddit (`html-text`, `markdown-text`, `checker`, `decide`, `moderator`).

## What it does

| It sees | It does |
|---|---|
| A comment or text post whose marker verifies | Replies once, as a moderator: verified, which claim, how many words are covered |
| A marker under text it was not issued for, or text edited after signing | Replies that the text does not match, and reports the item to the moderators |
| A signed comment that is edited later | Rewrites its own reply to say what is true now |
| A marker with no proof available, or an unreachable proof store | Nothing. It tries again later after an outage |
| Content with no marker | Nothing |

Optionally, in threads you mark with a post flair, it sets aside comments that
are not fully signed (see *Signed-only threads*).

### Counting per pseudonym

Every proof carries a tag that is the same for all messages one pseudonym signs
on the same day, and a person has one pseudonym at a time. The bot counts
verified messages per tag in each community, so a daily limit per pseudonym is a
daily limit per person. From a pseudonym's second
message of the day its reply says which one it is ("this pseudonym's 3rd signed
message here today"). With `dailyLimit` set, messages over the limit are reported
to the moderators, or removed if you choose.

A message only counts if it was posted on the day it was signed; otherwise a
signer could date it differently to get a fresh tag. A statement signed earlier
and quoted later is still verified. The reply gives its signing date and it is
not counted. The bot stores the tags it has seen, with the items that carried
them, and nothing about who posted.

### Similar comments

Off by default. With `similarAlert` set to a number, the bot compares every new
comment, signed or not, with the recent ones in the community. When that many
comments say much the same thing, it tells the moderators once, and again each
time the group doubles:

> Civic Proof: 40 similar comments (3 signed by up to 2 people, 37 not signed)

That is the difference between a view many people hold and one that a few
accounts repeat. The bot says nothing in public about it and removes nothing.
Similar comments are not proof of coordination: people agree with each other, and
the judgement is the moderators'.

For this the bot keeps a vector for each group of similar comments, and for each
comment whether it was signed and under which tag. It keeps no text and no
author, and forgets a group when nothing has joined it for `similarHours`. How
the comparison works, and what it misses, is in [`analysis/`](../analysis/).

A reply looks like this:

> **Civic Proof** · **Verified:** Danish civil registration verified (demo issuer).
> The 10 words before the marker are exactly what a credential holder signed.
>
> A verified marker does not show who posted the text, or that it is true. Demo
> credentials prove nothing about a real person.
>
> *Automated check.*

### Rules it keeps

* **It never repeats a user's text.** Its replies carry the moderators' voice, so
  it says what was covered by counting words and quotes nothing.
* **An outage is never held against anyone.** A proof that cannot be fetched leads
  to no reply, no report and no removal.
* **It labels messages, not people.** A proof belongs to one message. The bot sets
  no user flair and keeps no record of who signed what.
* **It does not accuse.** A mismatch can mean an innocent edit. The reply says so.

## Setting it up

You need Node.js 20 or newer and the protocol core built once:

```sh
scripts/build-wasm.sh        # from the repository root
```

1. Create a Reddit account for the bot and make it a moderator of your community
   with the permission to manage posts and comments. Without moderator access it
   can still check new content, but it cannot see later edits, mark its replies as
   a moderator's, or remove anything.
2. Signed in as the bot, create an app of type **script** at
   <https://www.reddit.com/prefs/apps>. Note its client ID and secret.
3. Copy `config.example.json` to `config.json` and set `subreddits`.
4. Put the credentials in the environment. They are never read from the file.

   ```sh
   export REDDIT_CLIENT_ID=…  REDDIT_CLIENT_SECRET=…
   export REDDIT_USERNAME=…   REDDIT_PASSWORD=…
   ```

   If the account uses two-factor authentication, set `REDDIT_REFRESH_TOKEN`
   instead of the username and password. To use a token you obtained yourself,
   set `REDDIT_ACCESS_TOKEN` alone; the bot then never signs in, and stops
   working when the token expires.
5. Look before it acts. A dry run logs what it would do and changes nothing:

   ```sh
   node bin/civic-proof-reddit-bot.mjs config.json --dry-run --once
   ```

6. When the log looks right, set `"dryRun": false` and run it without `--once`.

On its first look the bot only takes note of what is already there. It acts on
what is posted or edited from then on, unless `backfill` is set.

## Configuration

| Setting | Default | Meaning |
|---|---|---|
| `subreddits` | none | Communities to watch |
| `policy` | `../config/demo-trust-policy.json` | Trust policy: which issuers and proof stores to accept |
| `resolvers` | from the policy | Proof stores to ask, if different |
| `reply.verified` | `true` | Reply under verified content |
| `reply.mismatch` | `true` | Reply when a marker does not match its text |
| `report.mismatch` | `true` | Report mismatches to the moderators |
| `remove.mismatch` | `false` | Remove content whose marker does not match |
| `dailyLimit` | `0` | Signed messages one pseudonym may post here in a day; `0` for no limit |
| `overLimit` | `"report"` | What happens to messages over the limit: `"report"` or `"remove"` |
| `similarAlert` | `0` | Tell the moderators when this many recent comments say much the same thing; `0` for never |
| `similarThreshold` | `0.5` | How alike comments have to be, from 0 to 1 |
| `similarHours` | `24` | A group of similar comments is forgotten when nothing joined it for this long |
| `require` | `null` | Signed-only threads, see below |
| `exempt` | `["AutoModerator"]` | Accounts the bot ignores. It always ignores itself |
| `distinguish` | `true` | Mark replies as a moderator's |
| `infoUrl` | `null` | A link added to replies as "How this works" |
| `pollSeconds` | `30` | How often to look |
| `backfill` | `false` | Also act on what was there before the first look |
| `stateFile` | `state.json` | Where the bot remembers what it has done |
| `dryRun` | `false` | Log only. The example file sets this to `true` |

The state file holds Reddit item identifiers, outcomes and the bot's own reply
texts. It holds no author names and no message text.

### Signed-only threads

```json
"require": { "postFlair": "Verified only", "action": "remove", "reply": true }
```

In posts carrying that flair, a comment stays only if it ends with a verified
marker that covers all of its text. Other comments are removed (or, with
`"action": "report"`, reported) and get a short notice. Moderator-distinguished
comments and exempt accounts are left alone; add your moderators to `exempt` if
they comment without distinguishing. During a proof-store outage nothing is
removed.

This is off by default on purpose. The protocol is meant to add evidence to
messages whose authors want it, without making everyone else a second-class
participant. A signed-only thread is a deliberate exception that a community
chooses for a particular discussion.

## How it reads Reddit

A marker covers displayed text, so the bot checks the HTML Reddit renders, the way
a reader's browser extension would, and not the Markdown source.

* **Rich text editor.** What is typed is what is displayed. This is the reliable
  way to post a signed message. Reddit stores the marker with backslashes
  (`\[cp1:…\]`); the bot reads the rendered form, where they are gone.
* **Markdown mode.** Plain paragraphs work. Formatting does not: `**bold**` is
  signed with its asterisks and displayed without them. The bot recognizes this
  case and says the text is "not confirmed as displayed" instead of calling it
  altered, and does not report it.
* **Line breaks.** A single line break inside a Markdown paragraph is displayed as
  a space, which is a different text. Separate lines with a blank line.
* **Quotes.** A signed statement quoted in someone else's comment verifies there
  too. The reply says how many words after the last marker are covered by nothing.
* **Posts.** Only the body of a text post is checked. Titles, link targets and
  images are outside any proof.

## Limits

* Never run against reddit.com. Endpoints, permissions and rate limits behave as
  documented in the stand-in only.
* Reddit refuses some networks outright. From the cloud environment this was
  developed in, every request was answered with Reddit's "blocked due to a network
  policy" page, with or without a token. Run the bot from an ordinary host; it
  reports this case in plain words.
* It polls, so a reply can lag by `pollSeconds`. Edits are noticed through the
  moderators' edited-content list, which needs moderator access.
* The proof store sees the bot's lookups, not individual readers'. That is better
  for readers than each of them looking up proofs, and it makes the bot's
  operator someone the community has to trust to report honestly.
* Anyone can type "verified" in a comment. The bot's replies are marked as a
  moderator's, and the first rule in `automoderator.yaml` holds back imitations,
  but a reader who ignores the moderator mark can still be fooled.
* It trusts the configured policy. With the demo policy every result is a demo
  result and says so.
* Running a bot on Reddit is subject to Reddit's API terms.

## Tests

```sh
npm test        # needs `cargo build` and scripts/build-wasm.sh
```

Forty-two tests: how rendered HTML becomes text, every decision and its wording, and
the whole loop with real signatures and a real proof store against a local
stand-in for Reddit's API.
