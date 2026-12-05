import assert from 'node:assert/strict';
import { test } from 'node:test';

import { createGrouper } from '../src/live.mjs';

const M1 = '[cp1:DK:7kF9mX2pQ8vL4sT6zR2AQA]', M2 = '[cp1:DK:AAAAAAAAAAAAAAAAAAAAAA]';
const LIBRARY = 'I strongly oppose the plan to close the local library. It serves our children and our elderly.';
const REWORDED = 'I firmly oppose the proposal to close the local library. It serves our kids and our elderly.';
const LANES = 'The new bicycle lanes on Havnegade are a great improvement for commuters.';

function setup(options = {}) {
  const kept = new Map();
  const clock = { now: Date.UTC(2026, 11, 5, 12) };
  const records = { get: async (name) => structuredClone(kept.get(name)), set: async (name, value) => void kept.set(name, structuredClone(value)) };
  return { kept, clock, grouper: createGrouper({ records, now: () => clock.now, ...options }) };
}

test('each comment is told at once how many like it there are, and how many people signed them', async () => {
  const { grouper } = setup();
  const first = await grouper.add('town', { id: 'c1', text: LIBRARY });
  assert.deepEqual({ ...first, ref: undefined }, { size: 1, wordings: 1, signed: 0, unsigned: 1, repeats: 0, people: 0, crossed: false, ref: undefined });
  await grouper.add('town', { id: 'c2', text: REWORDED });
  await grouper.add('town', { id: 'c3', text: `${LIBRARY}\n\n${M1}`, signed: true, marker: M1, tag: 'anna', day: '2026-12-05' });
  // The same signed post, pasted again by another account.
  await grouper.add('town', { id: 'c4', text: `${LIBRARY}\n\n${M1}`, signed: true, marker: M1, tag: 'anna', day: '2026-12-05' });
  const fifth = await grouper.add('town', { id: 'c5', text: `${REWORDED} ${M2}`, signed: true, marker: M2, tag: 'dana', day: '2026-12-05' });
  assert.deepEqual(
    { size: fifth.size, wordings: fifth.wordings, signed: fifth.signed, unsigned: fifth.unsigned, repeats: fifth.repeats, people: fifth.people },
    { size: 5, wordings: 2, signed: 3, unsigned: 2, repeats: 1, people: 2 },
  );
  // Another subject starts its own group, and another place never shares one.
  assert.equal((await grouper.add('town', { id: 'c6', text: LANES })).size, 1);
  assert.equal((await grouper.add('elsewhere', { id: 'c7', text: LIBRARY })).size, 1);
  assert.equal(await grouper.add('town', { id: 'c8', text: ' … ' }), null, 'nothing to compare');
});

test('a comment handled twice counts once, and an edited one moves', async () => {
  const { grouper } = setup();
  const first = await grouper.add('town', { id: 'c1', text: LIBRARY });
  await grouper.add('town', { id: 'c2', text: REWORDED });
  // Checked again, now with its signature confirmed.
  const again = await grouper.add('town', { id: 'c1', text: LIBRARY, signed: true, marker: M1, tag: 'anna', day: '2026-12-05' }, first.ref);
  assert.deepEqual([again.size, again.signed, again.people], [2, 1, 1]);
  // Edited into something else: it leaves the old group.
  const moved = await grouper.add('town', { id: 'c1', text: LANES }, again.ref);
  assert.equal(moved.size, 1);
  assert.notEqual(moved.ref.g, again.ref.g);
  assert.equal((await grouper.add('town', { id: 'c3', text: LIBRARY })).size, 2, 'c2 and c3 remain');
});

test('an alert is raised when a group reaches the size asked for, and again when it doubles', async () => {
  const { grouper } = setup({ alertAt: 3 });
  const crossed = [];
  for (let i = 1; i <= 13; i += 1) {
    const seen = await grouper.add('town', { id: `c${i}`, text: i % 2 ? LIBRARY : REWORDED });
    if (seen.crossed) crossed.push(seen.size);
  }
  assert.deepEqual(crossed, [3, 6, 12]);
});

test('groups nobody adds to are forgotten after the window', async () => {
  const { grouper, clock, kept } = setup({ hours: 24 });
  const early = await grouper.add('town', { id: 'c1', text: LIBRARY });
  clock.now += 23 * 3_600_000;
  assert.equal((await grouper.add('town', { id: 'c2', text: REWORDED })).size, 2, 'still within the window');
  clock.now += 25 * 3_600_000;
  const late = await grouper.add('town', { id: 'c3', text: LIBRARY });
  assert.equal(late.size, 1);
  assert.notEqual(late.ref.g, early.ref.g);
  assert.deepEqual(kept.get(`sim:town:${early.ref.g}`), {}, 'the old group holds nothing any more');
});

test('what is remembered holds no text and no author', async () => {
  const { grouper, kept } = setup();
  await grouper.add('town', { id: 'c1', text: `${LIBRARY}\n\n${M1}`, signed: true, marker: M1, tag: 'anna', day: '2026-12-05', author: 'someone' });
  const stored = JSON.stringify([...kept]);
  assert.doesNotMatch(stored, /library|oppose|children|someone|cp1:/i);
  assert.match(stored, /"t":"anna","d":"2026-12-05"/);
});
