import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';

import { analyse, exportRecords, summarise } from '../src/cluster.mjs';
import { cosine, unpack, vector } from '../src/vectorize.mjs';

const M1 = '[cp1:DK:7kF9mX2pQ8vL4sT6zR2AQA]', M2 = '[cp1:DK:AAAAAAAAAAAAAAAAAAAAAA]', M3 = '[cp1:DK:BBBBBBBBBBBBBBBBBBBBBB]';
const LIBRARY = 'I strongly oppose the plan to close the local library. It serves our children and our elderly.';
const COMMENTS = [
  { id: 'c1', text: `${LIBRARY}\n\n${M1}`, signed: true, marker: M1, tag: 'anna', day: '2026-12-05' },
  { id: 'c2', text: 'I firmly oppose the proposal to close the local library. It serves our kids and our elderly.' },
  { id: 'c3', text: 'We strongly oppose the plan to shut the local library, which serves our children and elderly.' },
  // The same signed post, pasted again by another account.
  { id: 'c4', text: `${LIBRARY}\n\n${M1}`, signed: true, marker: M1, tag: 'anna', day: '2026-12-05' },
  { id: 'c5', text: `I really oppose the plan to close our local library. It serves the children and the elderly.\n\n${M2}`, signed: true, marker: M2, tag: 'dana', day: '2026-12-05' },
  { id: 'c6', text: 'The new bicycle lanes on Havnegade are a great improvement for commuters.', signed: true, marker: M3, tag: 'erik', day: '2026-12-05' },
  { id: 'c7', text: 'Great improvement: the new bike lanes on Havnegade help commuters a lot.' },
  { id: 'c8', text: 'Hvornår åbner svømmehallen igen efter renoveringen?' },
];

test('similar comments are grouped, and the signed people behind each group are counted', () => {
  const report = analyse(COMMENTS);
  assert.equal(report.comments, 8);
  assert.deepEqual(report.groups.map((g) => g.ids), [['c1', 'c2', 'c3', 'c4', 'c5'], ['c6', 'c7'], ['c8']]);
  const [library, lanes, pool] = report.groups;
  // Five comments, four wordings, three signatures, but two people: one signed post was pasted twice.
  assert.deepEqual(
    { size: library.size, wordings: library.wordings, signed: library.signed, unsigned: library.unsigned, repeats: library.repeats, people: library.people },
    { size: 5, wordings: 4, signed: 3, unsigned: 2, repeats: 1, people: { '2026-12-05': 2 } },
  );
  assert.deepEqual([lanes.signed, lanes.unsigned, lanes.people], [1, 1, { '2026-12-05': 1 }]);
  assert.deepEqual([pool.signed, pool.people], [0, {}]);
});

test('people are counted per day, because a tag is only comparable within a day', () => {
  const twoDays = [
    { id: 'a', text: LIBRARY, signed: true, marker: M1, tag: 'monday-tag', day: '2026-12-07' },
    { id: 'b', text: LIBRARY, signed: true, marker: M2, tag: 'tuesday-tag', day: '2026-12-08' },
  ];
  // It may be the same person on both days. The report does not claim to know.
  assert.deepEqual(analyse(twoDays).groups[0].people, { '2026-12-07': 1, '2026-12-08': 1 });
});

test('a stricter threshold keeps only close rewordings together', () => {
  const groups = analyse(COMMENTS, { threshold: 0.95 }).groups;
  assert.ok(groups.length > 3);
  assert.deepEqual(groups[0].ids, ['c1', 'c4'], 'identical texts still meet');
});

test('vectors from another method, such as a language model, can be supplied', () => {
  // Stand-in for a model that understands these two comments mean the same.
  const vectors = new Map([['p', [1, 0]], ['q', [0.9, 0.1]], ['r', [0, 1]]]);
  const paraphrases = [
    { id: 'p', text: LIBRARY },
    { id: 'q', text: 'Closing the library would hurt families. Please keep it open.' },
    { id: 'r', text: 'The new bicycle lanes are a great improvement.' },
  ];
  assert.equal(analyse(paraphrases).groups.length, 3, 'the word vector alone keeps the paraphrase apart');
  const report = analyse(paraphrases, { vectors, method: 'some-model' });
  assert.equal(report.method, 'some-model');
  assert.deepEqual(report.groups.map((g) => g.ids), [['p', 'q'], ['r']]);
  assert.throws(() => analyse(paraphrases, { vectors: new Map([['p', [1, 0]]]) }), /no vector was supplied for comment q/);
});

test('the export gives each comment a fingerprint and a vector another program can read', () => {
  const records = exportRecords(COMMENTS);
  assert.equal(records.length, 8);
  assert.deepEqual(Object.keys(records[0]), ['id', 'signed', 'marker', 'tag', 'day', 'words', 'fingerprint', 'method', 'vector']);
  assert.deepEqual(Object.keys(records[1]), ['id', 'signed', 'words', 'fingerprint', 'method', 'vector']);
  assert.equal(records[0].method, 'civic-proof/lexical-256/v1');
  assert.ok(cosine(unpack(records[0].vector), vector(LIBRARY)) > 0.99);
  // The text itself is not in the export.
  assert.doesNotMatch(JSON.stringify(records), /library|bibliotek|Havnegade/i);
});

test('the report in plain words, and the command-line tool', () => {
  const text = summarise(analyse(COMMENTS));
  assert.match(text, /^8 comments in 3 groups/);
  assert.match(text, /1\. 5 comments in 4 wordings\n   signed: 3, from 2 people on 2026-12-05\n   not signed: 2\n   copies of an already counted signed post: 1/);
  assert.match(text, /3\. 1 comment in 1 wording\n   signed: 0\n   not signed: 1/);

  const dir = mkdtempSync(join(tmpdir(), 'civic-proof-similar-'));
  const file = join(dir, 'comments.jsonl');
  writeFileSync(file, COMMENTS.map((c) => JSON.stringify(c)).join('\n'));
  const tool = fileURLToPath(new URL('../bin/civic-proof-similar.mjs', import.meta.url));
  assert.equal(execFileSync(process.execPath, [tool, file], { encoding: 'utf8' }).trim(), text);
  assert.equal(JSON.parse(execFileSync(process.execPath, [tool, '--json', file], { encoding: 'utf8' })).groups.length, 3);
  assert.equal(execFileSync(process.execPath, [tool, '--export', file], { encoding: 'utf8' }).trim().split('\n').length, 8);
});
