// The Devvit app's logic with stand-ins for everything Devvit provides.
//
// Signing is done with the real command-line client, proofs live in the real
// resolver and the protocol core does the checking. Reddit, Redis, settings and the
// scheduler are stand-ins shaped after the Devvit SDK's types. This shows the app's
// logic. It does not show that the app runs on Reddit.
//
// Prerequisites: `cargo build` and scripts/build-wasm.sh.

import assert from 'node:assert/strict';
import { execFile, spawn } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { after, before, test } from 'node:test';
import { fileURLToPath } from 'node:url';

import { loadCore } from '../../reddit-bot/src/core.mjs';
import { createApp, toSettings } from '../src/app.mjs';

const root = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
const bin = (name) => join(root, 'target', 'debug', name);
const ISSUER = 'http://127.0.0.1:18797';
const RESOLVER = 'http://127.0.0.1:18798';
const STATEMENT = 'I think Denmark needs a broader discussion about digital sovereignty.';
const APP_USER = 'civic-proof-check';

const servers = [];
let workdir, core, demoPolicy;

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

function cli(args, input) {
  return new Promise((resolve, reject) => {
    const child = execFile(bin('civic-proof'), ['--wallet', join(workdir, 'wallet.json'), '--resolver', RESOLVER, '--policy', join(root, 'config', 'demo-trust-policy.json'), ...args],
      (error, stdout, stderr) => (error ? reject(new Error(stderr || error.message)) : resolve(stdout)));
    child.stdin.end(input ?? '');
  });
}
const sign = async (text) => (await cli(['sign'], text)).match(/\[cp1:DK:[A-Za-z0-9]{22}\]/)[0];
// What Reddit's rich text editor stores: punctuation escaped.
const stored = (text) => text.replace(/([\\`*_{}[\]()#+\-.!~>])/g, '\\$1');

before(async () => {
  workdir = mkdtempSync(join(tmpdir(), 'civic-proof-devvit-'));
  for (const [name, port] of [['civic-proof-issuer', 18797], ['civic-proof-resolver', 18798]]) {
    servers.push(spawn(bin(name), ['--listen', `127.0.0.1:${port}`], { stdio: 'ignore' }));
  }
  await Promise.all([waitFor(ISSUER), waitFor(RESOLVER)]);
  await cli(['enroll', '--issuer', ISSUER, '--identity', 'anna']);
  core = await loadCore();
  demoPolicy = JSON.parse(readFileSync(join(root, 'config', 'demo-trust-policy.json'), 'utf8'));
});

after(() => {
  for (const server of servers) server.kill();
  rmSync(workdir, { recursive: true, force: true });
});

/** Stand-ins for the Devvit clients, recording what the app asks of them. */
function world(settingValues = {}) {
  const w = {
    calls: [], jobs: [], logs: [], store: new Map(), comments: new Map(), posts: new Map(), moderators: new Set(['amod']),
    settings: { resolverUrl: 'https://proofs.test', ...settingValues },
    down: false, clock: Date.now(), coreBroken: false, replies: 0,
    did: (kind) => w.calls.filter((call) => call.kind === kind),
  };
  const commentObject = (id) => ({
    id,
    get body() { return w.comments.get(id)?.body ?? ''; },
    authorName: w.comments.get(id)?.author ?? APP_USER,
    edited: false, removed: false, createdAt: new Date(w.clock), subredditName: 'test',
    edit: async ({ text }) => void w.calls.push({ kind: 'edit', id, text }),
    distinguish: async () => void w.calls.push({ kind: 'distinguish', id }),
    delete: async () => void w.calls.push({ kind: 'delete', id }),
  });
  const reddit = {
    submitComment: async ({ id, text, runAs }) => {
      const reply = `t1_bot${++w.replies}`;
      w.calls.push({ kind: 'reply', parent: id, text, runAs, id: reply });
      return commentObject(reply);
    },
    getCommentById: async (id) => commentObject(id),
    getPostById: async (id) => ({ id, ...w.posts.get(id), authorName: 'poster', edited: false, removed: false, createdAt: new Date(w.clock), subredditName: 'test' }),
    remove: async (id, spam) => void w.calls.push({ kind: 'remove', id, spam }),
    report: async (thing, { reason }) => (w.calls.push({ kind: 'report', id: thing.id, reason }), {}),
    getAppUser: async () => ({ username: APP_USER }),
    getModerators: ({ username }) => ({ all: async () => (w.moderators.has(username) ? [{ username }] : []) }),
  };
  const redis = {
    get: async (key) => w.store.get(key),
    set: async (key, value, options) => {
      if (options?.nx && w.store.has(key)) return '';
      w.store.set(key, value);
      return 'OK';
    },
    del: async (...keys) => keys.forEach((key) => w.store.delete(key)),
  };
  const log = Object.fromEntries(['info', 'warn', 'error'].map((level) => [level, (message) => w.logs.push(`${level}: ${message}`)]));
  w.app = createApp({
    reddit, redis, log, demoPolicy,
    settings: { getAll: async () => w.settings },
    scheduler: { runJob: async (job) => (w.jobs.push(job), 'job-1') },
    loadCore: () => {
      if (w.coreBroken) throw new Error('this runtime has no WebAssembly');
      return core;
    },
    fetchImpl: (url, init) => (w.down ? Promise.reject(new Error('fetch is not allowed for this domain')) : fetch(String(url).replace('https://proofs.test', RESOLVER), init)),
    now: () => w.clock,
  });
  /** A comment event as Devvit delivers it. */
  w.comment = (id, body, { author = 'someone', flair, type = 'CommentCreate', edited = 0, created } = {}) => {
    w.comments.set(id, { body, author });
    return w.app.onComment({
      type,
      comment: { id, body, author, deleted: false, spam: false, lastModifiedAt: edited, createdAt: created ?? w.clock, postId: 't3_post', parentId: 't3_post' },
      author: { name: author },
      post: { id: 't3_post', linkFlair: flair ? { text: flair } : undefined },
      subreddit: { name: 'test' },
    });
  };
  return w;
}

test('a signed comment gets one verified reply, posted as the app and distinguished', async () => {
  const w = world();
  const marker = await sign(STATEMENT);
  const body = `${stored(STATEMENT)}\n\n${stored(marker)}`;
  await w.comment('t1_signed', body);
  await w.comment('t1_plain', 'Nothing to see here.');

  const [reply] = w.did('reply');
  assert.equal(w.did('reply').length, 1);
  assert.deepEqual([reply.parent, reply.runAs], ['t1_signed', 'APP']);
  assert.match(reply.text, /\*\*Verified:\*\* Danish civil registration verified \(demo issuer\)\. The 10 words before the marker/);
  assert.deepEqual(w.did('distinguish').map((c) => c.id), [reply.id]);

  // Reddit can deliver the same content twice, and the app's own reply arrives as an event too.
  await w.comment('t1_signed', body);
  await w.comment(reply.id, reply.text, { author: APP_USER });
  assert.equal(w.did('reply').length, 1);
  assert.equal([...w.store.keys()].some((key) => key.startsWith('lock:')), false, 'locks are released');
  assert.doesNotMatch([...w.store.values()].join(), /someone|Denmark/, 'nothing about the author or the text is stored');
});

test('an edit after signing turns the reply around and tells the moderators', async () => {
  const w = world();
  const marker = await sign(STATEMENT);
  await w.comment('t1_e', `${stored(STATEMENT)}\n\n${stored(marker)}`);
  const [reply] = w.did('reply');
  await w.comment('t1_e', `${stored(STATEMENT.replace('broader', 'narrower'))}\n\n${stored(marker)}`, { type: 'CommentUpdate', edited: 1_800_000_000 });
  assert.deepEqual(w.did('edit').map((c) => c.id), [reply.id]);
  assert.match(w.did('edit')[0].text, /Does not match/);
  assert.deepEqual(w.did('report').map((c) => [c.id, /does not match/.test(c.reason)]), [['t1_e', true]]);
  assert.equal(w.did('reply').length, 1);
});

test('formatted text is never called verified, and is not reported when a signature matches it', async () => {
  const w = world();
  const marker = await sign('I really agree with this.');
  await w.comment('t1_f', `I **really** agree with this\\.\n\n${stored(marker)}`);
  assert.match(w.did('reply')[0].text, /Not confirmed as displayed/);
  assert.equal(w.did('report').length, 0);

  // A marker from elsewhere under formatted text goes to the moderators without a verdict.
  await w.comment('t1_g', `Something *else* entirely\\.\n\n${stored(marker)}`);
  assert.match(w.did('reply')[1].text, /Could not be matched/);
  assert.match(w.did('report')[0].reason, /could not be matched to formatted text/);
});

test('a text post is checked against Reddit\'s own rendering of it', async () => {
  const w = world();
  const marker = await sign(STATEMENT);
  // Markdown with formatting, which alone could not be confirmed; the rendered HTML settles it.
  w.posts.set('t3_signed', { bodyHtml: `<div class="md"><p>${STATEMENT}</p>\n\n<p>${marker}</p>\n</div>`, body: '' });
  await w.app.onPost({ type: 'PostCreate', post: { id: 't3_signed', selftext: `${STATEMENT}\n\n${marker}`, isSelf: true, deleted: false, spam: false, updatedAt: 0 }, author: { name: 'poster' } });
  assert.deepEqual(w.did('reply').map((c) => [c.parent, /Verified/.test(c.text)]), [['t3_signed', true]]);

  // Link posts and posts without a marker cost nothing.
  await w.app.onPost({ type: 'PostCreate', post: { id: 't3_link', selftext: '', isSelf: false, deleted: false, spam: false, updatedAt: 0 } });
  assert.equal(w.did('reply').length, 1);
});

test('signed-only threads: others\' unsigned comments are set aside, moderators and other threads are not', async () => {
  const w = world({ requireFlair: 'Verified only' });
  const marker = await sign(STATEMENT);
  await w.comment('t1_ok', `${stored(STATEMENT)}\n\n${stored(marker)}`, { flair: 'verified only' });
  await w.comment('t1_unsigned', 'No marker here.', { flair: 'Verified only' });
  await w.comment('t1_mod', 'A moderator note.', { flair: 'Verified only', author: 'amod' });
  await w.comment('t1_other', 'Unsigned, in an ordinary thread.', { flair: 'Discussion' });
  await w.comment('t1_noflair', 'Unsigned, no flair at all.');

  assert.deepEqual(w.did('remove').map((c) => [c.id, c.spam]), [['t1_unsigned', false]]);
  const replies = Object.fromEntries(w.did('reply').map((c) => [c.parent, c.text]));
  assert.deepEqual(Object.keys(replies).sort(), ['t1_ok', 't1_unsigned']);
  assert.match(replies.t1_unsigned, /accepts only signed comments/);
  // The app's own notice in that thread is not itself treated as an unsigned comment.
  const notice = w.did('reply').find((c) => c.parent === 't1_unsigned');
  await w.comment(notice.id, notice.text, { flair: 'Verified only', author: APP_USER });
  assert.equal(w.did('remove').length, 1);
});

test('when the proof store cannot be reached, nothing is said and a second look is scheduled', async () => {
  const w = world({ requireFlair: 'Verified only' });
  const marker = await sign(STATEMENT);
  w.down = true;
  await w.comment('t1_o', `${stored(STATEMENT)}\n\n${stored(marker)}`, { flair: 'Verified only' });
  assert.equal(w.calls.length, 0, 'not even in a signed-only thread is anything removed during an outage');
  assert.equal(w.jobs.length, 1);
  assert.deepEqual([w.jobs[0].name, w.jobs[0].data, w.jobs[0].runAt.getTime() - w.clock], ['recheck', { name: 't1_o', required: true }, 60_000]);

  w.down = false;
  await w.app.onRecheck({ name: 'recheck', data: w.jobs[0].data });
  assert.match(w.did('reply')[0].text, /Verified/);
  assert.equal(w.did('remove').length, 0);
  await w.app.onRecheck({ name: 'recheck', data: { name: 'not a fullname; drop table' } });
});

test('without a proof store address, or without WebAssembly, the app stays quiet and says why', async () => {
  const marker = await sign(STATEMENT);
  const body = `${stored(STATEMENT)}\n\n${stored(marker)}`;

  const unset = world({ resolverUrl: '' });
  await unset.comment('t1_a', body);
  assert.equal(unset.calls.length, 0);
  assert.match(unset.logs.join('\n'), /No proof store address/);
  assert.match((await unset.app.selfCheck()).showToast.text, /Core: running.*Trust policy: built-in demo, 1 issuer\(s\)\..*Proof store: no https address set/);

  const insecure = world({ resolverUrl: 'http://proofs.test' });
  await insecure.comment('t1_a', body);
  assert.equal(insecure.calls.length, 0, 'a proof store must be reached over https');

  const noWasm = world();
  noWasm.coreBroken = true;
  await noWasm.comment('t1_a', body);
  await noWasm.comment('t1_b', body);
  assert.equal(noWasm.calls.length, 0);
  assert.equal(noWasm.logs.filter((line) => /could not start/.test(line)).length, 1, 'said once, not on every event');
  assert.match((await noWasm.app.selfCheck()).showToast.text, /Core: cannot start here \(this runtime has no WebAssembly\)/);

  const badPolicy = world({ trustPolicy: '{ not json' });
  await badPolicy.comment('t1_a', body);
  assert.equal(badPolicy.calls.length, 0);
  assert.match((await badPolicy.app.selfCheck()).showToast.text, /Trust policy: not valid JSON/);
});

test('the setup check reports a working installation and an unreachable proof store', async () => {
  const w = world();
  const good = (await w.app.selfCheck()).showToast;
  assert.match(good.text, /Core: running \(protocol 1\)\. Trust policy: built-in demo, 1 issuer\(s\)\. Proof store: answered \(200\)\./);
  assert.equal(good.appearance, 'success');
  w.down = true;
  const bad = (await w.app.selfCheck()).showToast;
  assert.match(bad.text, /Proof store: not reachable\. Is its domain approved for this app\?/);
  assert.equal(bad.appearance, 'neutral');
});

test('subreddit settings map onto the bot\'s configuration', () => {
  const defaults = toSettings({}, APP_USER);
  assert.deepEqual([defaults.reply, defaults.report, defaults.remove, defaults.require, defaults.exempt, defaults.infoUrl],
    [{ verified: true, mismatch: true }, { mismatch: true }, { mismatch: false }, null, ['AutoModerator'], null]);
  const custom = toSettings({ replyVerified: false, replyOther: false, reportMismatch: false, removeMismatch: true, requireFlair: ' Signed ', requireAction: 'report', requireNotice: false, exempt: 'u/One, two ,', infoUrl: 'https://example.org/how' }, APP_USER);
  assert.deepEqual([custom.reply, custom.report, custom.remove, custom.require, custom.exempt, custom.infoUrl, custom.username],
    [{ verified: false, mismatch: false }, { mismatch: false }, { mismatch: true }, { postFlair: 'Signed', action: 'report', reply: false }, ['One', 'two'], 'https://example.org/how', APP_USER]);
  // The alert on similar comments is off unless a whole number above zero is given.
  assert.deepEqual([defaults.similarAlert, toSettings({ similarAlert: 25.9 }, APP_USER).similarAlert, toSettings({ similarAlert: -3 }, APP_USER).similarAlert], [0, 25, 0]);
  // A link that is not plain https never reaches a reply.
  assert.equal(toSettings({ infoUrl: 'javascript:alert(1)' }, APP_USER).infoUrl, null);
  assert.equal(toSettings({ infoUrl: 'https://example.org/a) [x](https://evil.example' }, APP_USER).infoUrl, null);
});

test('a pseudonym\'s messages are counted per day against the community\'s limit', async () => {
  const w = world({ dailyLimit: 1 });
  const first = 'First of the day.';
  const second = 'Second of the day.';
  await w.comment('t1_one', `${stored(first)}\n\n${stored(await sign(first))}`);
  // Reddit reports times in seconds in some places and milliseconds in others.
  await w.comment('t1_two', `${stored(second)}\n\n${stored(await sign(second))}`, { created: Math.floor(w.clock / 1000) });
  const replies = w.did('reply').map((c) => c.text);
  assert.match(replies[0], /this pseudonym's 1st signed message here today\.$/m);
  assert.match(replies[1], /2nd signed message here today\. That is over this community's limit of 1 a day\./);
  assert.deepEqual(w.did('report').map((c) => [c.id, c.reason]), [['t1_two', 'Civic Proof: pseudonym over the daily limit of 1 signed messages']]);
  assert.equal(w.did('remove').length, 0);

  // The same event again does not count twice.
  await w.comment('t1_one', `${stored(first)}\n\n${stored(await sign(first))}`);
  assert.equal(w.did('edit').length, 0);

  // Signed today, posted three days later: verified, dated, not counted.
  await w.comment('t1_late', `${stored(first)}\n\n${stored(await sign(first))}`, { created: w.clock + 3 * 86_400_000 });
  assert.match(w.did('reply').at(-1).text, /It was signed on \d{4}-\d{2}-\d{2}, not on the day it was posted/);
  assert.equal(w.did('report').length, 1);

  assert.deepEqual([toSettings({ dailyLimit: 3, overLimitAction: 'remove' }, APP_USER).dailyLimit, toSettings({ dailyLimit: 3, overLimitAction: 'remove' }, APP_USER).overLimit], [3, 'remove']);
  assert.deepEqual([toSettings({ dailyLimit: -2 }, APP_USER).dailyLimit, toSettings({ dailyLimit: 'x' }, APP_USER).dailyLimit, toSettings({}, APP_USER).overLimit], [0, 0, 'report']);
});
