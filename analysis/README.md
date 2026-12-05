# Finding similar comments

A tool that groups comments which say much the same thing, and counts the signed
people behind each group. It answers the question a flooded debate or public
consultation raises: **is this view held by many people, or repeated by a few?**

```console
$ civic-proof-similar comments.json
8 comments in 3 groups (method civic-proof/lexical-256/v1, alike at 0.5 or more)

1. 5 comments in 4 wordings
   signed: 3, from 2 people on 2026-12-05
   not signed: 2
   copies of an already counted signed post: 1
   for example: "I strongly oppose the plan to close the local library. It serves our children and our elderly."

2. 2 comments in 2 wordings
   signed: 1, from 1 person on 2026-12-05
   not signed: 1
   for example: "The new bicycle lanes on Havnegade are a great improvement for commuters."
```

> **Research prototype**, like the rest of this repository. It has been tried on
> made-up comments only.

## Why it exists

A platform can already recognise an exact copy of a signed post by its code and
count it once. A campaign's next move is to reword the post. This tool catches
that: it turns each comment into a vector, groups the comments whose vectors
point the same way, and reports for each group how many comments are signed and
by how many different people.

That last number is what Civic Proof adds. Without signatures, a group of 500
similar comments could be 500 people or one. With them, the report says.

## Three levels of "the same"

| Level | Catches | How |
|---|---|---|
| The same signed post | A signed post pasted again, by anyone | The code on the post. Exact |
| Nearly the same text | A text with a few words changed | A 64-bit fingerprint |
| Similar | Reworded copies: swapped words, reordered sentences | A 256-number vector, compared by angle |

## How a comment becomes a vector

By fixed rules, with no language model:

1. Remove any Civic Proof marker. Fold the text to lower case and keep letters
   and digits.
2. Take every word, every pair of neighbouring words, and every four-letter
   piece of each word.
3. Hash each of those to one of 256 positions and add it up there.
4. Take the square root of each sum, so that a word used ten times does not
   count ten times as much, and scale the result to length 1.

The same text gives the same 256 numbers on any machine. The method has a name,
`civic-proof/lexical-256/v1`, and two pinned test values, so that another
implementation can check that it agrees. Two comments are compared by the cosine
of the angle between their vectors: 1 means the same wording, 0 means nothing in
common.

There are two implementations, tested against the same pinned values: this one
in JavaScript, and one in the shared Rust core
(`crates/civic-proof-core/src/similar.rs`). The second is what a phone app
calls, so that a vector can be made on the device a comment is written on
([phone apps](../docs/mobile-apps.md)).

## What it catches and what it misses

It sees shared words, not shared meaning.

* **Caught:** the kind of rewording a campaign produces from a template. "I
  strongly oppose the plan to close the local library" and "I firmly oppose the
  proposal to close the local library" come out about 0.75 alike. It works the
  same way in Danish.
* **Missed:** a true paraphrase in other words. "Closing the library would hurt
  families" scores about 0.25 against the sentences above, and stays in its own
  group.
* **Missed:** the same message in another language.

For meaning, use a language model. The tool takes vectors from any model in
place of its own:

```console
$ civic-proof-similar --vectors vectors.jsonl --method my-model comments.json
```

where `vectors.jsonl` has one line per comment, `{ "id": "c1", "vector": [ … ] }`.
No model is included or recommended here. Which one to trust with people's
comments, and where it runs, is a decision for whoever operates it.

## As comments arrive

The same grouping can run on the side, one comment at a time
(`src/live.mjs`). Each new comment joins the group it most resembles or starts a
new one, and the caller is told at once how many comments like it there are, how
many are signed, and by how many people. A comment looked at twice counts once,
an edited comment moves, and a group is forgotten when nothing has joined it
within the window.

It keeps a vector per group and, per comment, whether it was signed and under
which tag. It keeps no text and no author. The Reddit bot uses it for an
optional alert to moderators ([bot](../reddit-bot/README.md)).

## Records for research

`src/research.mjs` makes the records for a shared database that government and
researchers could use without learning who anyone is: the day, the place,
whether the comment was signed, the fingerprint and the vector. Tags and codes
enter only as keyed hashes under a secret the database holds, the tag hashed
together with the day, so that a record matches nothing outside the database and
relates nothing across days. The design, its safeguards and where they could
fail are in [docs/research-database.md](../docs/research-database.md).

## For another program to read

```console
$ civic-proof-similar --export comments.json
{"id":"c1","signed":true,"marker":"[cp1:DK:…]","tag":"…","day":"2026-12-05","words":17,"fingerprint":"82f7b91d8509c0b4","method":"civic-proof/lexical-256/v1","vector":"EQAAAA…"}
```

One line per comment: whether it is signed, its code and tag if it is, a
fingerprint, and the vector packed into 256 bytes. The text itself is not
included.

## Input

A JSON array, or one JSON object per line:

```json
{ "id": "c1", "text": "…", "signed": true, "marker": "[cp1:DK:…]", "tag": "…", "day": "2026-12-05" }
```

Only `id` and `text` are required. `signed`, `marker`, `tag` and `day` come from
checking the comment's marker, for example with `civic-proof verify --json`,
whose result calls the tag `pseudonym` and the day `signed_on`. Set `signed`
only when the marker verified for exactly that text.

## Why the vector is not inside the signed proof

It was considered, and left out.

* **A signer could lie about it.** A vector supplied by the signer would have to
  be recomputed by the reader to be trusted, and then it need not be supplied.
* **Anyone with the text can compute it.** The method is fixed and public.
* **Models change.** A proof has to verify in ten years. A vector from this
  year's model would be noise by then.

So the proof says who stands behind a text, and the vector is worked out from
the text by whoever wants to compare.

## Limits and cautions

* **Counting people works within one day.** A tag belongs to one pseudonym on
  one day, so the report counts people per day. Across days the same person
  shows up under a new tag. That is deliberate, and the report does not claim
  to know.
* **Similar is not coordinated.** People agree with each other, and people copy
  a text they like. A large group of similar signed comments from many people
  may simply be a popular view. The tool shows the pattern. Judging it is for a
  person.
* **Do not use it to work out who wrote something.** Comparing what comments
  say is one thing. Comparing how people write, to link one person's posts
  across days, would undo the protection the daily tag gives. The built-in
  vector follows subject matter. A language model can pick up style, and should
  not be pointed at that.
* **A vector can leak the text.** The export leaves the text out, but short
  texts can be guessed back from their vectors. Treat an export like the
  comments themselves.
* **It compares every comment with every group,** which is fine for thousands
  of comments and too slow for millions.

## Tests

```sh
npm test
```

21 tests, with no dependencies beyond Node.js 22.
