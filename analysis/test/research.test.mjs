import assert from 'node:assert/strict';
import { test } from 'node:test';

import { RECORD, researchRecords } from '../src/research.mjs';

const SECRET = 'a secret only the database holds, 32+ bytes';
const M1 = '[cp1:DK:7kF9mX2pQ8vL4sT6zR2AQA]';
const LIBRARY = 'I strongly oppose the plan to close the local library.';
const COMMENTS = [
  { id: 't1_a', author: 'someone', text: `${LIBRARY}\n\n${M1}`, signed: true, marker: M1, tag: 'tag-of-anna-today', day: '2026-12-05' },
  { id: 't1_b', author: 'other', text: `${LIBRARY}\n\n${M1}`, signed: true, marker: M1, tag: 'tag-of-anna-today', day: '2026-12-05' },
  { id: 't1_c', author: 'third', text: 'I firmly oppose the proposal to close the local library.' },
];

test('a research record holds no text, name, account, marker or tag', () => {
  const records = researchRecords(COMMENTS, { secret: SECRET, place: 'town', day: '2026-12-05' });
  assert.deepEqual(Object.keys(records[0]), ['record', 'day', 'place', 'signed', 'person', 'post', 'words', 'fingerprint', 'method', 'vector']);
  assert.deepEqual(Object.keys(records[2]), ['record', 'day', 'place', 'signed', 'words', 'fingerprint', 'method', 'vector']);
  assert.equal(records[0].record, RECORD);
  assert.doesNotMatch(JSON.stringify(records), /library|oppose|someone|other|third|t1_|cp1:|tag-of-anna/i);
});

test('people and copies can still be counted within a day', () => {
  const [a, b, c] = researchRecords(COMMENTS, { secret: SECRET, place: 'town', day: '2026-12-05' });
  assert.equal(a.person, b.person, 'the same person on the same day');
  assert.equal(a.post, b.post, 'the same signed post, copied');
  assert.equal(c.person, undefined);
  assert.match(a.person, /^[0-9a-f]{32}$/);
});

test('nothing follows a person past a day, or out of the database', () => {
  const options = { secret: SECRET, place: 'town', day: '2026-12-05' };
  const [today] = researchRecords(COMMENTS, options);
  // Even if a tag were the same on two days, as a platform-bound tag is, the records would not show it.
  const [tomorrow] = researchRecords(COMMENTS, { ...options, day: '2026-12-06' });
  assert.notEqual(today.person, tomorrow.person);
  // Another database, with another secret, cannot be joined with this one.
  const [elsewhere] = researchRecords(COMMENTS, { ...options, secret: 'another database with another secret 32+' });
  assert.notEqual(today.person, elsewhere.person);
  assert.notEqual(today.post, elsewhere.post);
  assert.throws(() => researchRecords(COMMENTS, { ...options, secret: 'short' }), /at least 32 bytes/);
  assert.throws(() => researchRecords(COMMENTS, { ...options, day: '5 Dec' }), /YYYY-MM-DD/);
});
