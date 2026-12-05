# Civic Proof check: a Devvit app for Reddit

The Reddit moderator bot as an app for [Devvit](https://developers.reddit.com),
Reddit's own app platform. It runs on Reddit's servers, is installed per
community, and is told about new and edited content by Reddit instead of polling.

> **Not yet run on Reddit.** The app is written against version 0.15.6 of the
> Devvit SDK and type-checked against it. Its configuration validates against the
> SDK's schema, its bundle starts, and its logic is tested with stand-ins for
> Reddit. It has never been uploaded. Expect the first run on Reddit to turn up
> things to fix. Research prototype using demo credentials.

It does what [the polling bot](../reddit-bot/) does and shares its code for
checking, deciding and wording: it replies under verified content, reports markers
that do not match, rewrites its reply when a signed comment is edited, and can keep
chosen threads to fully signed comments. Read that README for the behaviour and
the reasoning. This one covers what is different here.

## Before it can verify anything

Two things have to be true on Reddit, and neither could be checked from outside:

1. **The proof store must be reachable from Reddit's servers.** That means a
   public `https` address, with its domain listed in `devvit.json` under
   `permissions.http.domains` and approved by Reddit. The demo proof store in this
   repository runs on `localhost` and will not do. Until a domain is approved,
   every marker reads as "could not be checked" and the app stays silent.
2. **Reddit's runtime must run WebAssembly.** The protocol core is WebAssembly,
   embedded in the app's bundle. The bundle starts the core under plain Node.js;
   whether Reddit's runtime allows it is not documented anywhere I could find.

The app has a way to find out. After installing it, open the community's menu as
a moderator and choose **Civic Proof: check setup**. It reports whether the core
runs, whether the settings are usable and whether the proof store answers.

## Try it

You need Node.js 22, the protocol core built once, and a Reddit account signed up
at <https://developers.reddit.com>.

```sh
scripts/build-wasm.sh              # from the repository root
cd reddit-devvit
npm install
npx devvit login                   # opens a browser; --copy-paste if it cannot
npx devvit playtest YourTestSub    # builds, installs and streams the app's logs
```

`devvit playtest` only installs into a small test community (under 200 members).
`npx devvit upload` followed by `npx devvit install YourTestSub` does the same
without the live log.

If the name `civic-proof-check` is taken, change `name` in `devvit.json`. To sign
in without a browser, for example on a server, put your Devvit token in the
`DEVVIT_AUTH_TOKEN` environment variable instead of running `devvit login`.

Then, in the community: run **Civic Proof: check setup**, and set the app's
settings (Mod Tools, Apps, this app).

## Settings

Set per community, by its moderators.

| Setting | Default | Meaning |
|---|---|---|
| Proof store address | none | Where proofs are fetched. Nothing is checked without it |
| Trust policy (JSON) | built-in demo | Which issuers and keys to accept |
| Reply under verified content | on | |
| Reply when a marker does not match or cannot be confirmed | on | |
| Report markers that do not match | on | |
| Remove content whose marker does not match | off | |
| Daily limit per pseudonym | 0 (none) | Signed messages one pseudonym may post here in a day |
| Messages over the daily limit | report | Or remove |
| Tell moderators about similar comments | 0 (off) | Report when this many recent comments say much the same thing, with how many are signed and by how many people |
| Signed-only threads: post flair | empty (off) | Posts with this flair accept only fully signed comments |
| Signed-only threads: what happens to other comments | remove | Or report |
| Signed-only threads: leave a short notice | on | |
| Accounts to ignore | `AutoModerator` | Moderators are always exempt from signed-only threads |
| Link added to replies | none | Shown as "How this works" |

## What is different from the polling bot

**Comments arrive as Markdown, without Reddit's rendering.** A marker covers
displayed text, and only for plain text can the app be sure what is displayed. So:

* Plain paragraphs, line breaks and quotations verify. That is what the rich text
  editor produces for ordinary text.
* A comment with formatting in the signed part (bold, links, lists, code and so
  on) is never called verified. If a signature matches it, the reply says "not
  confirmed as displayed" and nothing is reported. If nothing matches, the reply
  says so without a verdict and the moderators get a report, so that formatting is
  not a way around the check.
* Formatting elsewhere in the comment does not matter. Each signed statement is
  judged on its own text.

For text posts Reddit does provide its rendering, and the app uses it.

**No polling.** Reddit calls the app when a comment or post is created or edited.
After a proof-store outage the app schedules its own second look.

**Storage.** What the app remembers (which reply belongs to which item, what was
reported) is kept in the app's Redis on Reddit for 90 days. No author names and no
message text are stored.

## Layout

| | |
|---|---|
| `devvit.json` | The app's declaration: triggers, settings, permissions, menu item |
| `src/app.mjs` | The app's logic, with everything from Devvit passed in |
| `src/server/index.mjs` | Wires in Devvit's clients and serves the endpoints |
| `build.mjs` | Embeds the core and bundles the server into one file |
| `../reddit-bot/src/` | Shared: text extraction, checking, decisions, wording |

## Tests

```sh
npm run build && npm run typecheck && npm test    # needs `cargo build`
```

Eleven tests: the app's logic with real signatures and a real proof store against
stand-ins for Devvit's clients, and a start of the built bundle.

## Publishing

This is set up for testing in your own small community. Listing an app for others
is a separate step (`devvit publish`) with Reddit's review. Apps that fetch from
outside domains must, per Reddit's rules, name each domain and why it is needed,
and provide terms and a privacy policy. For this app the only outside domain is
the proof store, which receives an opaque lookup identifier per marker and learns
that this app is checking it.
