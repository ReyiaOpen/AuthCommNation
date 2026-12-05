// The optional alert on many similar comments, at the level of one handled item.
// The marker check is replaced by a stand-in here; bot.test.mjs covers real proofs.

import assert from 'node:assert/strict';
import { test } from 'node:test';

import { similarReport, withDefaults } from '../src/decide.mjs';
import { createModerator } from '../src/moderator.mjs';

const MARKER = '[cp1:DK:7kF9mX2pQ8vL4sT6zR2AQA]';
const LIBRARY = 'I strongly oppose the plan to close the local library. It serves our children and our elderly.';
const REWORDED = 'I firmly oppose the proposal to close the local library. It serves our kids and our elderly.';
const LANES = 'The new bicycle lanes on Havnegade are a great improvement for commuters.';

function setup(config = {}) {
  const kept = new Map();
  const calls = [];
  const reddit = Object.fromEntries(['reply', 'editText', 'distinguish', 'remove', 'report', 'delete'].map((name) => [name, async (...args) => {
    calls.push([name, ...args]);
    return name === 'reply' ? `t1_reply${calls.length}` : null;
  }]));
  // Stand-in for the marker check: a comment whose text ends in a marker is fully signed, by `tag`.
  const tags = new Map();
  const checker = {
    check: async (item) => ({
      segments: item.markdown.includes('cp1:') ? [{ marker: MARKER, words: 17, unconfirmed: false, unclear: false,
        result: { status: 'verified', reason: 'ok', integrity: true, claim_label: 'Danish civil registration verified', demo_issuer: true, pseudonym: tags.get(item.name), signed_on: '2026-12-05' } }] : [],
      unsignedWords: 0,
    }),
  };
  const moderator = createModerator({
    reddit, checker, log: { info() {}, warn() {} }, now: () => Date.UTC(2026, 11, 5, 12),
    settings: withDefaults({ subreddits: ['town'], reply: { verified: false }, ...config }),
    records: { get: async (name) => structuredClone(kept.get(name)), set: async (name, value) => void kept.set(name, structuredClone(value)) },
  });
  const comment = (n, markdown, tag) => {
    if (tag) tags.set(`t1_c${n}`, tag);
    return { name: `t1_c${n}`, kind: 'comment', author: `user${n}`, markdown: tag ? `${markdown}\n\n${MARKER}` : markdown, edited: false, created: Date.UTC(2026, 11, 5, 11), subreddit: 'town' };
  };
  return { moderator, calls, kept, comment, reports: () => calls.filter(([name]) => name === 'report') };
}

test('the alert is off unless asked for', async () => {
  const { moderator, comment, calls, kept } = setup();
  for (let n = 1; n <= 12; n += 1) await moderator.handle(comment(n, n % 2 ? LIBRARY : REWORDED));
  assert.deepEqual(calls, []);
  assert.equal([...kept.keys()].some((name) => name.startsWith('sim:')), false);
});

test('moderators hear when many comments say much the same, with how many are signed and by how many people', async () => {
  const { moderator, comment, reports, calls } = setup({ similarAlert: 5 });
  await moderator.handle(comment(1, LIBRARY, 'anna'));
  await moderator.handle(comment(2, REWORDED));
  await moderator.handle(comment(3, LIBRARY, 'dana'));
  await moderator.handle(comment(4, LANES)); // another subject does not count toward it
  await moderator.handle(comment(5, REWORDED));
  assert.deepEqual(reports(), []);
  await moderator.handle(comment(6, LIBRARY));
  assert.deepEqual(reports(), [['report', 't1_c6', 'Civic Proof: 5 similar comments (2 signed by up to 2 people, 3 not signed)']]);
  // It is said once, until the group has doubled.
  for (let n = 7; n <= 10; n += 1) await moderator.handle(comment(n, REWORDED));
  assert.equal(reports().length, 1);
  await moderator.handle(comment(11, LIBRARY));
  assert.deepEqual(reports().at(-1), ['report', 't1_c11', 'Civic Proof: 10 similar comments (2 signed by up to 2 people, 8 not signed)']);
  // Nothing is said in public, and nothing is removed.
  assert.deepEqual(calls.filter(([name]) => name !== 'report'), []);
});

test('a comment handled again is not counted again, and a dry run reports nothing', async () => {
  const { moderator, comment, reports } = setup({ similarAlert: 3 });
  const first = comment(1, LIBRARY);
  for (let i = 0; i < 5; i += 1) await moderator.handle(first);
  await moderator.handle(comment(2, REWORDED));
  assert.deepEqual(reports(), [], 'two comments, however often they are looked at');
  await moderator.handle(comment(3, LIBRARY));
  assert.equal(reports().length, 1);

  const dry = setup({ similarAlert: 2, dryRun: true });
  await dry.moderator.handle(dry.comment(1, LIBRARY));
  await dry.moderator.handle(dry.comment(2, REWORDED));
  assert.deepEqual(dry.reports(), []);
});

test('what the bot keeps for this holds no text and no author', async () => {
  const { moderator, comment, kept } = setup({ similarAlert: 2 });
  await moderator.handle(comment(1, LIBRARY, 'anna'));
  await moderator.handle(comment(2, REWORDED));
  const stored = JSON.stringify([...kept]);
  assert.doesNotMatch(stored, /library|oppose|children|user1|user2|cp1:/i);
  assert.ok([...kept.keys()].some((name) => name.startsWith('sim:town')));
});

test('the wording names a pattern and nobody', () => {
  assert.equal(similarReport({ size: 40, signed: 0, unsigned: 40, people: 0 }), 'Civic Proof: 40 similar comments (none signed, 40 not signed)');
  assert.equal(similarReport({ size: 3, signed: 1, unsigned: 2, people: 1 }), 'Civic Proof: 3 similar comments (1 signed by up to 1 person, 2 not signed)');
  const longest = similarReport({ size: 99999, signed: 99999, unsigned: 99999, people: 99999 });
  assert.ok(longest.length <= 100, 'Reddit caps a report reason at 100 characters');
  assert.doesNotMatch(longest, /spam|fake|bot|coordinat|suspicious/i);
});
