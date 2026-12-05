import assert from 'node:assert/strict';
import { test } from 'node:test';

import { DIMS, cosine, distance, fingerprint, pack, unpack, vector, words } from '../src/vectorize.mjs';

const LIBRARY = 'I strongly oppose the plan to close the local library. It serves our children and our elderly.';
const REWORDED = 'I firmly oppose the proposal to close the local library. It serves our kids and our elderly.';
const LANES = 'The new bicycle lanes on Havnegade are a great improvement for commuters.';
const alike = (a, b) => cosine(vector(a), vector(b));

test('words: markers, case and punctuation are set aside, letters of any alphabet are kept', () => {
  assert.deepEqual(words('Rødgrød med FLØDE! [cp1:DK:7kF9mX2pQ8vL4sT6zR2AQA]'), ['rødgrød', 'med', 'fløde']);
  assert.deepEqual(words('  “Quoted”,\ttabbed\nand full‑width ＡＢＣ 123 '), ['quoted', 'tabbed', 'and', 'full', 'width', 'abc', '123']);
  assert.deepEqual(words(''), []);
});

test('the same text gives the same vector and fingerprint everywhere', () => {
  // Pinned values: another implementation of the method has to reproduce them.
  assert.equal(fingerprint('I strongly oppose the plan to close the local library.'), '84ef29158501c0f0');
  assert.ok(pack(vector('I strongly oppose the plan to close the local library.')).startsWith('FgAAAAAAAAAAAAAAABYAAPAAAOrqAAAAAAAAAAAQAAAA'));
  assert.equal(fingerprint('Rødgrød med fløde på rådhuset.'), '08c57f7d13c83b19');
  assert.ok(pack(vector('Rødgrød med fløde på rådhuset.')).startsWith('AAAAIAAAAAAAACDgAAAAAAAAAAAA4AAA4AAAAAAA6hYg'));
});

test('layout, case and a marker do not change the vector', () => {
  const plain = vector(LIBRARY);
  const dressed = vector(`  ${LIBRARY.toUpperCase().replace(/ /g, '   ')}\n\n[cp1:DK:7kF9mX2pQ8vL4sT6zR2AQA]`);
  assert.deepEqual(Array.from(dressed), Array.from(plain));
  assert.equal(vector(LIBRARY).length, DIMS);
});

test('reworded copies are alike, other subjects are not', () => {
  assert.ok(alike(LIBRARY, REWORDED) > 0.65, String(alike(LIBRARY, REWORDED)));
  assert.ok(alike(LIBRARY, LIBRARY) > 0.999);
  assert.ok(alike(LIBRARY, LANES) < 0.25, String(alike(LIBRARY, LANES)));
  // The same holds in Danish.
  const a = 'Jeg er stærkt imod planen om at lukke det lokale bibliotek. Det tjener vores børn og vores ældre.';
  const b = 'Jeg er kraftigt imod forslaget om at lukke det lokale bibliotek. Det tjener vores børn og de ældre.';
  assert.ok(alike(a, b) > 0.65, String(alike(a, b)));
  assert.ok(alike(a, LIBRARY) < 0.25, 'the word vector does not see across languages');
});

test('the word vector does not see meaning: a true paraphrase scores low', () => {
  // Stated as a test so that nobody mistakes this method for a language model.
  assert.ok(alike(LIBRARY, 'Closing the library would hurt families. Please keep it open.') < 0.4);
});

test('a vector survives packing into 256 bytes', () => {
  const original = vector(LIBRARY);
  const packed = pack(original);
  assert.equal(Buffer.from(packed, 'base64').length, DIMS);
  assert.ok(cosine(original, unpack(packed)) > 0.99);
  assert.equal(cosine(vector(''), vector(LIBRARY)), 0, 'an empty text is like nothing');
});

test('fingerprints of nearly the same text differ in few bits', () => {
  const long = `${LIBRARY} The council should think again before the vote next week, because many families depend on it every day.`;
  assert.ok(distance(fingerprint(long), fingerprint(long.replace('strongly', 'firmly'))) <= 8);
  assert.ok(distance(fingerprint(LIBRARY), fingerprint(LANES)) >= 20);
  assert.equal(distance(fingerprint(LIBRARY), fingerprint(LIBRARY)), 0);
  assert.match(fingerprint(LIBRARY), /^[0-9a-f]{16}$/);
});
