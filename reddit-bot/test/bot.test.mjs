// The bot end to end: messages are signed with the real command-line client,
// proofs live in the real resolver, and the protocol core does the checking.
// Only Reddit is a stand-in (fake-reddit.mjs).
//
// Prerequisites: `cargo build` and scripts/build-wasm.sh.

import assert from 'node:assert/strict';
import { execFile, spawn } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { after, before, test } from 'node:test';
import { fileURLToPath } from 'node:url';

import { createBot, fileStore, memoryStore } from '../src/bot.mjs';
import { createChecker } from '../src/checker.mjs';
import { loadCore } from '../src/core.mjs';
import { createReddit } from '../src/reddit.mjs';
import { startFakeReddit } from './fake-reddit.mjs';

const root = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
const bin = (name) => join(root, 'target', 'debug', name);
const ISSUER = 'http://127.0.0.1:18787';
const RESOLVER = 'http://127.0.0.1:18788';
const STATEMENT = 'I think Denmark needs a broader discussion about digital sovereignty.';

const servers = [];
let workdir, core, policy, fake, clock, resolverDown;
const quiet = { info() {}, warn() {}, error(message) { throw new Error(message); } };

async function waitFor(url) {
  for (let i = 0; i < 100; i++) {
    try {
      await fetch(url);
      return;
    } catch {
      await new Promise((resolve) => setTimeout(resolve, 50));
    }
  }
  throw new Error(`${url} did not start`);
}

function cli(args, input, wallet = 'wallet.json') {
  return new Promise((resolve, reject) => {
    const child = execFile(bin('civic-proof'), ['--wallet', join(workdir, wallet), '--resolver', RESOLVER, '--policy', join(root, 'config', 'demo-trust-policy.json'), ...args],
      (error, stdout, stderr) => (error ? reject(new Error(stderr || error.message)) : resolve(stdout)));
    child.stdin.end(input ?? '');
  });
}

/** Signs `text` and returns the marker. */
async function sign(text, wallet) {
  const published = await cli(['sign'], text, wallet);
  return published.match(/\[cp1:DK:[A-Za-z0-9]{22}\]/)[0];
}

function makeBot(config = {}, store = memoryStore()) {
  const reddit = createReddit({ clientId: 'id', clientSecret: 'secret', username: 'civicproofbot', password: 'pw', userAgent: 'test:civic-proof-reddit-bot:0 (by /u/civicproofbot)', apiBase: fake.url, tokenUrl: `${fake.url}/api/v1/access_token` });
  const fetchImpl = (...args) => (resolverDown ? Promise.reject(new Error('connection refused')) : fetch(...args));
  const checker = createChecker({ core, policy, resolvers: [RESOLVER], fetchImpl });
  return createBot({ reddit, checker, config: { subreddits: ['test'], username: 'civicproofbot', infoUrl: 'https://example.org/how', ...config }, store, log: quiet, now: () => clock });
}

/** A bot that has already taken its first look, so that everything added afterwards is new to it. */
async function startedBot(config, store) {
  const bot = makeBot(config, store);
  await bot.runOnce();
  fake.calls.length = 0;
  return bot;
}

before(async () => {
  workdir = mkdtempSync(join(tmpdir(), 'civic-proof-reddit-'));
  for (const [name, args] of [['civic-proof-issuer', ['--listen', '127.0.0.1:18787']], ['civic-proof-resolver', ['--listen', '127.0.0.1:18788']]]) {
    servers.push(spawn(bin(name), args, { stdio: 'ignore' }));
  }
  await Promise.all([waitFor(ISSUER), waitFor(RESOLVER)]);
  await cli(['enroll', '--issuer', ISSUER, '--identity', 'anna']);
  core = await loadCore();
  policy = JSON.parse(readFileSync(join(root, 'config', 'demo-trust-policy.json'), 'utf8'));
});

after(() => {
  for (const server of servers) server.kill();
  rmSync(workdir, { recursive: true, force: true });
});

test.beforeEach(async () => {
  fake = await startFakeReddit();
  fake.addPost({ name: 't3_post1', text: 'An ordinary post.' });
  clock = Date.now();
  resolverDown = false;
});
test.afterEach(() => fake.close());

test('content that was already there on the first look is left alone', async () => {
  const marker = await sign(STATEMENT);
  fake.addComment({ name: 't1_old', text: `${STATEMENT}\n\n${marker}` });
  const bot = makeBot();
  assert.deepEqual(await bot.runOnce(), { handled: 0 });
  assert.deepEqual(await bot.runOnce(), { handled: 0 });
  assert.equal(fake.calls.length, 0);
  assert.equal(fake.tokenRequests, 1, 'signs in once and reuses the token');
});

test('a signed comment gets one verified, moderator-distinguished reply', async () => {
  const bot = await startedBot();
  const marker = await sign(STATEMENT);
  // Typed in the rich text editor: Reddit stores the marker as \[cp1:…\] and shows it without the backslashes.
  fake.addComment({ name: 't1_signed', text: `${STATEMENT}\n\n${marker}` });
  fake.addComment({ name: 't1_plain', text: 'Just an ordinary comment.' });
  assert.match(fake.comments[1].data.body, /\\\[cp1:DK:/);

  await bot.runOnce();
  const [reply] = fake.changes('comment');
  assert.equal(fake.changes('comment').length, 1, 'unsigned comments get no reply');
  assert.equal(reply.thing_id, 't1_signed');
  assert.match(reply.text, /\*\*Civic Proof\*\* · \*\*Verified:\*\* Danish civil registration verified \(demo issuer\)\. The 10 words before the marker/);
  assert.deepEqual(fake.changes('distinguish').map((c) => [c.id, c.how]), [[reply.name, 'yes']]);
  assert.equal(fake.changes('report').length + fake.changes('remove').length, 0);

  // Nothing changes on later looks: no second reply, no edits.
  await bot.runOnce();
  await bot.runOnce();
  assert.equal(fake.calls.length, 2);
});

test('a marker copied under other text is flagged for moderators', async () => {
  const bot = await startedBot();
  const marker = await sign(STATEMENT);
  fake.addComment({ name: 't1_copied', author: 'impersonator', text: `Denmark should leave every international standards body.\n\n${marker}` });
  await bot.runOnce();
  const [reply] = fake.changes('comment');
  assert.match(reply.text, /\*\*Does not match\.\*\* The text before the marker is not the text that was signed/);
  assert.doesNotMatch(reply.text, /Danish civil registration|demo issuer/, 'a failed check lends the text no credential');
  assert.deepEqual(fake.changes('report').map((c) => c.thing_id), ['t1_copied']);
  assert.equal(fake.changes('remove').length, 0);
});

test('editing a signed comment afterwards turns the reply around', async () => {
  const bot = await startedBot();
  const marker = await sign(STATEMENT);
  fake.addComment({ name: 't1_edited', text: `${STATEMENT}\n\n${marker}` });
  await bot.runOnce();
  const [reply] = fake.changes('comment');
  assert.match(reply.text, /Verified/);

  fake.editComment('t1_edited', `${STATEMENT.replace('broader', 'narrower')}\n\n${marker}`);
  await bot.runOnce();
  const [edit] = fake.changes('editusertext');
  assert.equal(edit.thing_id, reply.name, 'the bot rewrites its own reply instead of adding another');
  assert.match(edit.text, /Does not match/);
  assert.equal(fake.changes('comment').length, 1);
  assert.deepEqual(fake.changes('report').map((c) => c.thing_id), ['t1_edited']);

  // Removing the marker altogether leaves nothing to say.
  fake.editComment('t1_edited', 'I have changed my mind.', 1_800_000_100);
  await bot.runOnce();
  assert.deepEqual(fake.changes('del').map((c) => c.id), [reply.name]);
});

test('a marker with no stored proof draws no comment and no report', async () => {
  const bot = await startedBot();
  fake.addComment({ name: 't1_noproof', text: `${STATEMENT}\n\n[cp1:DK:AAAAAAAAAAAAAAAAAAAAAA]` });
  await bot.runOnce();
  assert.equal(fake.calls.length, 0);
});

test('an outage is waited out, then the comment is checked', async () => {
  const bot = await startedBot();
  const marker = await sign(STATEMENT);
  fake.addComment({ name: 't1_outage', text: `${STATEMENT}\n\n${marker}` });
  resolverDown = true;
  await bot.runOnce();
  assert.equal(fake.calls.length, 0, 'nothing is said while the proof store cannot be reached');

  resolverDown = false;
  await bot.runOnce();
  assert.equal(fake.calls.length, 0, 'not retried before its time');
  clock += 2 * 60_000;
  await bot.runOnce();
  assert.match(fake.changes('comment')[0].text, /Verified/);
});

test('text signed as Markdown but displayed differently is explained, not called verified', async () => {
  const bot = await startedBot();
  const typed = 'I **really** agree with this.';
  const marker = await sign(typed);
  fake.addComment({
    name: 't1_markdown',
    markdown: `${typed}\n\n${marker}`,
    html: `<div class="md"><p>I <strong>really</strong> agree with this.</p>\n\n<p>${marker}</p>\n</div>`,
  });
  await bot.runOnce();
  assert.match(fake.changes('comment')[0].text, /Not confirmed as displayed/);
  assert.equal(fake.changes('report').length, 0, 'formatting is not grounds for a report');
});

test('a quoted signed statement verifies inside someone else\'s comment, and the rest is marked as uncovered', async () => {
  const bot = await startedBot();
  const marker = await sign(STATEMENT);
  fake.addComment({
    name: 't1_quote',
    author: 'replier',
    markdown: `> ${STATEMENT} ${marker.replace(/[[\]]/g, '\\$&')}\n\nWorth reading, though I only half agree.`,
    html: `<div class="md"><blockquote>\n<p>${STATEMENT} ${marker}</p>\n</blockquote>\n\n<p>Worth reading, though I only half agree.</p>\n</div>`,
  });
  await bot.runOnce();
  const [reply] = fake.changes('comment');
  assert.match(reply.text, /\*\*Verified:\*\*/);
  assert.match(reply.text, /The 7 words after the last marker are not covered by any proof/);
  assert.match(reply.text, /does not show who posted the text/);
});

test('a signed text post is checked like a comment', async () => {
  const bot = await startedBot();
  const marker = await sign(STATEMENT);
  fake.addPost({ name: 't3_signed', text: `${STATEMENT}\n\n${marker}` });
  await bot.runOnce();
  const [reply] = fake.changes('comment');
  assert.equal(reply.thing_id, 't3_signed');
  assert.match(reply.text, /Verified/);
});

test('the bot ignores itself, AutoModerator and removed content', async () => {
  const bot = await startedBot();
  const marker = await sign(STATEMENT);
  const text = `${STATEMENT}\n\n${marker}`;
  fake.addComment({ name: 't1_self', author: 'CivicProofBot', text });
  fake.addComment({ name: 't1_automod', author: 'AutoModerator', text });
  fake.addComment({ name: 't1_removed', text });
  fake.comments[0].data.removed = true;
  await bot.runOnce();
  assert.equal(fake.calls.length, 0);
});

test('signed-only threads: unsigned and partly signed comments are set aside, signed ones stay', async () => {
  fake.addPost({ name: 't3_strict', text: 'Signed comments only, please.', flair: 'Verified only' });
  const bot = await startedBot({ require: { postFlair: 'verified only' } });
  const marker = await sign(STATEMENT);
  fake.addComment({ name: 't1_ok', post: 't3_strict', text: `${STATEMENT}\n\n${marker}` });
  fake.addComment({ name: 't1_unsigned', post: 't3_strict', text: 'No marker here.' });
  fake.addComment({ name: 't1_tail', post: 't3_strict', text: `${STATEMENT}\n\n${marker}\n\nAnd one more thing.` });
  fake.addComment({ name: 't1_mod', post: 't3_strict', text: 'A moderator note.', distinguished: 'moderator' });
  fake.addComment({ name: 't1_elsewhere', post: 't3_post1', text: 'Unsigned, in an ordinary thread.' });

  await bot.runOnce();
  assert.deepEqual(fake.changes('remove').map((c) => c.id).sort(), ['t1_tail', 't1_unsigned']);
  const replies = Object.fromEntries(fake.changes('comment').map((c) => [c.thing_id, c.text]));
  assert.deepEqual(Object.keys(replies).sort(), ['t1_ok', 't1_tail', 't1_unsigned']);
  assert.match(replies.t1_ok, /Verified/);
  assert.match(replies.t1_unsigned, /accepts only signed comments/);
  assert.match(replies.t1_unsigned, /Nothing is wrong with unsigned comments elsewhere/);

  // During an outage nobody is removed for lack of a proof.
  fake.calls.length = 0;
  resolverDown = true;
  fake.addComment({ name: 't1_during_outage', post: 't3_strict', text: `${STATEMENT}\n\n${marker}` });
  await bot.runOnce();
  assert.equal(fake.calls.length, 0);
});

test('a dry run changes nothing on Reddit', async () => {
  const bot = await startedBot({ dryRun: true });
  const marker = await sign(STATEMENT);
  fake.addComment({ name: 't1_dry', text: `Altered text.\n\n${marker}` });
  await bot.runOnce();
  await bot.runOnce();
  assert.equal(fake.calls.length, 0);
});

test('a restart does not repeat what was already done', async () => {
  const path = join(workdir, 'state.json');
  const first = await startedBot({}, fileStore(path));
  const marker = await sign(STATEMENT);
  fake.addComment({ name: 't1_restart', text: `${STATEMENT}\n\n${marker}` });
  await first.runOnce();
  assert.equal(fake.changes('comment').length, 1);

  const second = makeBot({}, fileStore(path));
  await second.runOnce();
  assert.equal(fake.changes('comment').length, 1);
  assert.doesNotMatch(readFileSync(path, 'utf8'), /someone|Denmark/, 'the state file holds no authors and no message text');
});

test('without moderator access the bot still checks new content', async () => {
  fake.editedForbidden = true;
  const warnings = [];
  const reddit = createReddit({ clientId: 'id', clientSecret: 'secret', username: 'civicproofbot', password: 'pw', userAgent: 'test', apiBase: fake.url, tokenUrl: `${fake.url}/api/v1/access_token` });
  const limited = createBot({ reddit, checker: createChecker({ core, policy, resolvers: [RESOLVER] }), config: { subreddits: ['test'] }, store: memoryStore(), log: { ...quiet, warn: (m) => warnings.push(m) }, now: () => clock });
  await limited.runOnce();
  const marker = await sign(STATEMENT);
  fake.addComment({ name: 't1_limited', text: `${STATEMENT}\n\n${marker}` });
  await limited.runOnce();
  assert.equal(fake.changes('comment').length, 1);
  assert.equal(warnings.length, 1);
  assert.match(warnings[0], /moderator access/);
});

test('a ready-made access token is used as it is, and a network block is reported plainly', async () => {
  const withToken = (accessToken) => createReddit({ accessToken, userAgent: 'test', apiBase: fake.url, tokenUrl: `${fake.url}/api/v1/access_token` });
  assert.equal((await withToken('token-1').newPosts(['test'])).length, 1);
  assert.equal(fake.tokenRequests, 0, 'no sign-in when a token is supplied');
  await assert.rejects(withToken('expired').newPosts(['test']), /rejected the access token/);

  fake.blocked = true;
  await assert.rejects(withToken('token-1').newPosts(['test']), /Reddit blocked the request before looking at it.*another network/);
});

// On Reddit's Devvit platform a comment arrives as Markdown only, without rendered HTML.
test('Markdown alone: plain text verifies, formatted text never does', async () => {
  const checker = createChecker({ core, policy, resolvers: [RESOLVER] });
  const escaped = (marker) => marker.replace(/[[\]]/g, '\\$&');
  const outcome = async (markdown) => {
    const { segments, unsignedWords } = await checker.check({ markdown });
    return [segments.map((s) => (s.unconfirmed ? 'unconfirmed' : s.unclear ? 'unclear' : s.result.reason)), unsignedWords];
  };

  // As stored by the rich text editor: escaped punctuation, escaped marker.
  const marker = await sign(STATEMENT);
  assert.deepEqual(await outcome(`${STATEMENT.replace('.', '\\.')}\n\n${escaped(marker)}`), [['ok'], 0]);
  assert.deepEqual(await outcome(`${STATEMENT.replace('broader', 'narrower')}\n\n${escaped(marker)}`), [['content_mismatch'], 0]);

  // Signed in the rich text editor with a bold word: the displayed text was signed.
  const bold = await sign('I really agree with this.');
  assert.deepEqual(await outcome(`I **really** agree with this\\.\n\n${escaped(bold)}`), [['unconfirmed'], 0]);
  // Signed in Markdown mode: the source was signed, asterisks included.
  const typed = await sign('I **really** agree with this.');
  assert.deepEqual(await outcome(`I **really** agree with this.\n\n${typed}`), [['unconfirmed'], 0]);
  // A marker under formatted text it was never issued for: neither verified nor called altered.
  assert.deepEqual(await outcome(`Something *else* entirely.\n\n${marker}`), [['unclear'], 0]);

  // Formatting in a reply does not cast doubt on a plain quotation above it.
  assert.deepEqual(await outcome(`> ${STATEMENT} ${escaped(marker)}\n\nI *only* half agree.`), [['ok'], 4]);
  // Several statements in one comment are judged one by one.
  assert.deepEqual(await outcome(`${STATEMENT} ${marker}\n\nI **really** agree with this. ${typed}\n\nUnsigned.`), [['ok', 'unconfirmed'], 1]);
  // Something shaped like a marker but not valid is ordinary text.
  assert.deepEqual(await outcome(`${STATEMENT} [cp1:DK:7kF9mX2pQ8vL4sT6zR2AQB]`), [[], 11]);
});

test('a pseudonym\'s signed messages are counted per day, and a daily limit is enforced', async () => {
  const bot = await startedBot({ dailyLimit: 2 });
  const texts = ['First statement of the day.', 'Second statement of the day.', 'Third statement of the day.'];
  for (const [i, text] of texts.entries()) fake.addComment({ name: `t1_n${i + 1}`, text: `${text}\n\n${await sign(text)}` });
  await bot.runOnce();

  const replies = Object.fromEntries(fake.changes('comment').map((c) => [c.thing_id, c.text]));
  assert.match(replies.t1_n1, /Verified.*It is this pseudonym's 1st signed message here today\.$/m);
  assert.match(replies.t1_n2, /It is this pseudonym's 2nd signed message here today\.$/m);
  assert.match(replies.t1_n3, /It is this pseudonym's 3rd signed message here today\. That is over this community's limit of 2 a day\./);
  // Over the limit is a matter for the moderators, not a removal, unless they choose that.
  assert.deepEqual(fake.changes('report').map((c) => [c.thing_id, c.reason]), [['t1_n3', 'Civic Proof: pseudonym over the daily limit of 2 signed messages']]);
  assert.equal(fake.changes('remove').length, 0);

  // Looking again, or an edit that keeps the text, does not count a message twice.
  fake.calls.length = 0;
  await bot.runOnce();
  fake.editComment('t1_n1', `${texts[0]}\n\n${replies.t1_n1 && (await sign(texts[0]))}`);
  await bot.runOnce();
  assert.equal(fake.changes('editusertext').length, 0, 'still the 1st');

  // Another credential is another pseudonym, with its own count. One person can hold five.
  await cli(['enroll', '--issuer', ISSUER, '--identity', 'dana'], '', 'second-wallet.json');
  fake.addComment({ name: 't1_other', text: `A different voice.\n\n${await sign('A different voice.', 'second-wallet.json')}` });
  await bot.runOnce();
  assert.match(fake.changes('comment').at(-1).text, /this pseudonym's 1st signed message here today/);

  // A statement signed on another day than it is posted is verified, not counted, and says so.
  fake.clock += 3 * 86_400;
  fake.addComment({ name: 't1_later', author: 'quoter', text: `${texts[1]}\n\n${await sign(texts[1])}` });
  await bot.runOnce();
  const later = fake.changes('comment').at(-1).text;
  assert.match(later, /Verified.*It was signed on \d{4}-\d{2}-\d{2}, not on the day it was posted, so it does not count as one of today's\./);
  assert.equal(fake.changes('report').length, 0, 'quoting an older statement is not an offence');
});

test('with removal chosen, messages over the daily limit are removed', async () => {
  const bot = await startedBot({ dailyLimit: 1, overLimit: 'remove' });
  for (const [i, text] of ['One.', 'Two.'].entries()) fake.addComment({ name: `t1_r${i + 1}`, text: `${text}\n\n${await sign(text)}` });
  await bot.runOnce();
  assert.deepEqual(fake.changes('remove').map((c) => c.id), ['t1_r2']);
});

test('without a limit the count is mentioned only from the second message on', async () => {
  const bot = await startedBot();
  for (const [i, text] of ['Alpha.', 'Beta.'].entries()) fake.addComment({ name: `t1_c${i + 1}`, text: `${text}\n\n${await sign(text)}` });
  await bot.runOnce();
  const replies = Object.fromEntries(fake.changes('comment').map((c) => [c.thing_id, c.text]));
  assert.doesNotMatch(replies.t1_c1, /signed message here today/);
  assert.match(replies.t1_c2, /this pseudonym's 2nd signed message here today/);
  assert.equal(fake.changes('report').length, 0);
});
