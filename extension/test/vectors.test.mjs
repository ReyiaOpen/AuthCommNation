// Runs the published test vectors against the WebAssembly build of the core: the
// exact module the browser extension ships. Together with the native run in
// crates/civic-proof-core/tests/vectors.rs this shows that both builds agree.
//
// Prerequisite: scripts/build-wasm.sh

import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';

import * as core from '../wasm/civic_proof.js';

const here = dirname(fileURLToPath(import.meta.url));
core.initSync({ module: readFileSync(join(here, '..', 'wasm', 'civic_proof_bg.wasm')) });

const load = (name) => JSON.parse(readFileSync(join(here, '..', '..', 'test-vectors', name), 'utf8'));
const base64url = (hex) => Buffer.from(hex, 'hex').toString('base64url');

test('text-v1 canonicalization vectors', () => {
  const vectors = load('canonicalization.json');
  assert.ok(vectors.cases.length >= 30);
  for (const c of vectors.cases) {
    assert.equal(core.canonicalize(c.input), c.canonical, c.name);
    assert.equal(core.digest(c.input), c.digest, c.name);
    assert.equal(core.digest(c.input), base64url(c.digest_hex), c.name);
  }
  for (const pair of vectors.distinct) {
    assert.notEqual(core.digest(pair.a), core.digest(pair.b), pair.name);
  }
});

test('marker vectors', () => {
  const vectors = load('markers.json');
  for (const c of vectors.valid) {
    assert.equal(core.lookup_id(c.marker), c.lookup_id, c.marker);
    const [segment] = JSON.parse(core.signed_segments(`text ${c.marker}`));
    assert.deepEqual(
      { marker: segment.marker, hint: segment.hint, content: segment.content },
      { marker: c.marker, hint: c.hint, content: 'text ' },
    );
  }
  for (const c of vectors.invalid) {
    assert.throws(() => core.lookup_id(c.marker), undefined, `${JSON.stringify(c.marker)} (${c.why})`);
  }
  for (const c of vectors.segmentation) {
    const segments = JSON.parse(core.signed_segments(c.text)).map(({ marker, content }) => ({ marker, content }));
    assert.deepEqual(segments, c.segments, c.name);
    assert.equal(core.unsigned_tail(c.text), c.unsigned_tail, c.name);
  }
});

// Compares a verification result with a vector's `expect` object.
function check(name, result, expect) {
  for (const [key, expected] of Object.entries(expect)) {
    if (key === 'warning_count') assert.equal(result.warnings.length, expected, `${name}: warnings ${JSON.stringify(result.warnings)}`);
    else assert.deepEqual(result[key], expected, `${name}: ${key}`);
  }
  if (!result.integrity) {
    for (const key of ['claim', 'claim_label', 'issuer', 'issuer_name', 'jurisdiction', 'signed_on', 'valid_until', 'pseudonym', 'pseudonym_scope']) {
      assert.equal(result[key], undefined, `${name}: ${key} reported without integrity`);
    }
    assert.equal(result.demo_issuer, false, name);
  }
}

test('sealed proofs open only under their own marker', () => {
  // The WebAssembly interface has no "open" call; a sealed blob that is not a proof
  // object must come back as unreadable, whether or not it opens.
  const vectors = load('sealing.json');
  const policy = JSON.stringify({ version: 1, issuers: [], resolvers: [] });
  for (const c of [...vectors.cases, ...vectors.must_fail]) {
    const result = JSON.parse(core.verify('text', c.marker, 'found', c.sealed, policy, '2026-12-04', undefined, undefined));
    check(c.name, result, { status: 'unavailable', reason: 'proof_unreadable', integrity: false });
  }
  for (const c of vectors.cases) assert.equal(core.lookup_id(c.marker), c.lookup_id);
});

test('proof vectors', () => {
  const vectors = load('proofs.json');
  const policy = JSON.stringify(vectors.policy);
  const verify = (content, marker, source, c) => {
    const sealed = vectors.resolver[core.lookup_id(marker)];
    const kind = source === 'resolver' ? (sealed ? 'found' : 'not_found') : source;
    return JSON.parse(core.verify(content, marker, kind, kind === 'found' ? sealed : undefined, policy, c.today, c.stored_on, c.expected_context));
  };

  assert.ok(vectors.cases.length >= 50);
  for (const c of vectors.cases) check(c.name, verify(c.content, c.marker, c.source, c), c.expect);
  // A day tag is shared within a day, a lasting tag within a context, across months.
  const tag = (name) => vectors.cases.find((c) => c.name === name).expect.pseudonym;
  assert.equal(tag('verified'), tag('pseudonym-same-day'));
  assert.notEqual(tag('verified'), tag('pseudonym-next-day'));
  assert.equal(tag('lasting-tag'), tag('lasting-tag-next-month'));
  assert.notEqual(tag('lasting-tag'), tag('lasting-tag-other-context'));

  for (const doc of vectors.documents) {
    const segments = JSON.parse(core.signed_segments(doc.text));
    assert.equal(segments.length, doc.expect.length, doc.name);
    segments.forEach((segment, i) => check(`${doc.name}[${i}]`, verify(segment.content, segment.marker, 'resolver', doc), doc.expect[i]));
    assert.equal(core.unsigned_tail(doc.text), doc.unsigned_tail, doc.name);
  }

  for (const c of vectors.exported) {
    const run = () => JSON.parse(core.verify_exported(c.content, JSON.stringify(c.proof), policy, c.today, c.stored_on, c.expected_context));
    if (c.expect_error) assert.throws(run, undefined, c.name);
    else check(c.name, run(), c.expect);
  }
});

test('storage receipt vectors', () => {
  const vectors = load('proofs.json');
  const policy = JSON.stringify(vectors.policy);
  assert.ok(vectors.receipts.length >= 10);
  for (const c of vectors.receipts) {
    // A malformed receipt and one that counts for nothing both yield no date.
    const day = core.receipt_date(JSON.stringify(c.receipt), c.lookup_id, c.sealed, policy);
    assert.equal(day ?? null, c.expect_stored_on, c.name);
  }
  // The date a receipt yields is what carries a proof past its credential's month.
  const [receipt] = vectors.receipts;
  const main = vectors.cases.find((c) => c.name === 'ten-years-later');
  const sealed = vectors.resolver[core.lookup_id(main.marker)];
  assert.equal(sealed, receipt.sealed);
  const storedOn = core.receipt_date(JSON.stringify(receipt.receipt), receipt.lookup_id, sealed, policy);
  const verify = (day) => JSON.parse(core.verify(main.content, main.marker, 'found', sealed, policy, main.today, day, undefined));
  assert.equal(verify(storedOn).reason, 'ok_historical');
  assert.equal(verify(undefined).reason, 'credential_expired');
});

test('enrollment starts with a fresh commitment each time', () => {
  // The vectors pin verification. Signing needs an issuer, which does not exist in
  // WebAssembly, so the full loop is covered by the end-to-end test; here only the
  // holder's first step is checked.
  const { request, state } = JSON.parse(core.begin_issuance());
  assert.match(request.commitment, /^[A-Za-z0-9_-]{192}$/);
  assert.deepEqual(Object.keys(state).sort(), ['prover_blind', 'prover_nym']);
  const again = JSON.parse(core.begin_issuance());
  assert.notEqual(again.request.commitment, request.commitment);
  assert.notEqual(again.state.prover_nym, state.prover_nym);
  assert.equal(core.protocol_version(), 1);
});
