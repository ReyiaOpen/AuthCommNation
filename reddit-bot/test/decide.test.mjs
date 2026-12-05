import assert from 'node:assert/strict';
import { test } from 'node:test';

import { classify, decide, replyText, requiredNotice, withDefaults } from '../src/decide.mjs';

const verified = { status: 'verified', reason: 'ok', integrity: true, claim_label: 'Danish civil registration verified', demo_issuer: true };
const segment = (result, extra = {}) => ({ marker: '[cp1:DK:7kF9mX2pQ8vL4sT6zR2AQA]', words: 9, result, unconfirmed: false, unclear: false, ...extra });
const mismatch = { status: 'invalid', reason: 'content_mismatch', integrity: false, demo_issuer: false };
const unreachable = { status: 'unavailable', reason: 'resolver_unreachable', integrity: false, demo_issuer: false };
const notFound = { status: 'unavailable', reason: 'proof_not_found', integrity: false, demo_issuer: false };
const settings = withDefaults({ subreddits: ['test'] });
const run = (segments, options = {}) => decide({ check: { segments, unsignedWords: options.unsignedWords ?? 0 }, settings: options.settings ?? settings, required: options.required ?? false, previous: options.previous });

test('results are sorted into what they mean for moderation', () => {
  assert.equal(classify(segment(verified)), 'verified');
  assert.equal(classify(segment(mismatch)), 'mismatch');
  assert.equal(classify(segment({ status: 'invalid', reason: 'bad_proof' })), 'mismatch');
  assert.equal(classify(segment({ status: 'expired', reason: 'credential_expired' })), 'lapsed');
  assert.equal(classify(segment({ status: 'revoked', reason: 'key_revoked' })), 'lapsed');
  assert.equal(classify(segment(unreachable)), 'retry');
  assert.equal(classify(segment(notFound)), 'unavailable');
  assert.equal(classify(segment({ status: 'unavailable', reason: 'unknown_issuer' })), 'unavailable');
});

test('a verified marker gets a reply and nothing else', () => {
  const d = run([segment(verified)]);
  assert.match(d.replyText, /\*\*Verified:\*\* Danish civil registration verified \(demo issuer\)\. The 9 words before the marker/);
  assert.match(d.replyText, /does not show who posted the text, or that it is true/);
  assert.match(d.replyText, /Demo credentials prove nothing about a real person/);
  assert.deepEqual([d.report, d.remove, d.retry], [null, false, false]);
});

test('an older message is verified from the record of when its proof was stored', () => {
  // Credentials last a month, so this is the usual result for anything older.
  const older = { ...verified, reason: 'ok_historical', stored_on: '2026-11-20', valid_until: '2026-11-30' };
  const d = run([segment(older)]);
  assert.match(d.replyText, /\*\*Verified:\*\*/);
  assert.match(d.replyText, /The proof was recorded on 2026-11-20, while its credential was valid\./);
  assert.deepEqual([d.report, d.remove, d.retry], [null, false, false]);
  // Without such a record there is nothing to show the proof existed in time.
  const expired = replyText({ segments: [segment({ status: 'expired', reason: 'credential_expired', integrity: true })], unsignedWords: 0 }, settings);
  assert.match(expired, /\*\*Expired\.\*\* .* no record shows that the proof existed in time/);
});

test('a marker that does not match is reported, not removed, and explained without blame', () => {
  const d = run([segment(mismatch)]);
  assert.match(d.replyText, /\*\*Does not match\.\*\*/);
  assert.match(d.replyText, /cannot tell which, or by whom/);
  assert.doesNotMatch(d.replyText, /fake|forg|fraud|lie|liar|scam/i);
  assert.match(d.report, /does not match/);
  assert.ok(d.report.length <= 100);
  assert.equal(d.remove, false);
  assert.equal(run([segment(mismatch)], { settings: withDefaults({ subreddits: ['t'], remove: { mismatch: true } }) }).remove, true);
});

test('a signature that matches formatted text is explained, not called verified and not reported', () => {
  const d = run([segment(mismatch, { unconfirmed: true })]);
  assert.equal(classify(segment(mismatch, { unconfirmed: true })), 'unconfirmed');
  assert.match(d.replyText, /Not confirmed as displayed/);
  assert.match(d.replyText, /Signing plain paragraphs/);
  assert.doesNotMatch(d.replyText, /Verified|Danish/);
  assert.deepEqual([d.report, d.remove], [null, false]);
});

test('formatted text that matches nothing goes to the moderators without a verdict', () => {
  const d = run([segment(mismatch, { unclear: true })]);
  assert.equal(classify(segment(mismatch, { unclear: true })), 'unclear');
  assert.match(d.replyText, /Could not be matched/);
  assert.match(d.replyText, /not a finding that the text was altered/);
  assert.match(d.report, /could not be matched to formatted text/);
  assert.equal(d.remove, false);
  assert.equal(run([segment(mismatch, { unclear: true })], { settings: withDefaults({ subreddits: ['t'], remove: { mismatch: true } }) }).remove, false);
});

test('unavailable proofs lead to no public statement and no report', () => {
  for (const result of [unreachable, notFound, { status: 'unavailable', reason: 'proof_withdrawn' }, { status: 'unavailable', reason: 'unknown_issuer' }]) {
    const d = run([segment(result)]);
    assert.deepEqual([d.replyText, d.report, d.remove], [null, null, false], result.reason);
  }
  assert.equal(run([segment(unreachable)]).retry, true);
  assert.equal(run([segment(notFound)]).retry, false);
});

test('an existing reply is kept truthful when the outcome changes', () => {
  const previous = { replyName: 't1_bot1', replyText: 'old' };
  assert.match(run([segment({ status: 'unavailable', reason: 'proof_withdrawn' })], { previous }).replyText, /\*\*Withdrawn\.\*\*.*says nothing against the text/);
  assert.match(run([segment(unreachable)], { previous }).replyText, /Could not be checked/);
  // No markers left: nothing to say, so the old reply goes.
  assert.equal(run([], { previous }).replyText, null);
});

test('several markers are listed in order, with the uncovered remainder', () => {
  const text = replyText({ segments: [segment(verified, { words: 1 }), segment(mismatch)], unsignedWords: 4 }, settings);
  assert.match(text, /2 markers checked/);
  assert.match(text, /1\. \*\*Verified:\*\*.*The 1 word before the first marker/);
  assert.match(text, /2\. \*\*Does not match\.\*\* The text before the second marker/);
  assert.match(text, /The 4 words after the last marker are not covered by any proof/);
});

test('replies never repeat anything a user wrote', () => {
  // Everything the bot knows about the text is a word count, so there is nothing
  // of the user's to leak into a moderator-distinguished comment.
  const hostile = { ...verified, claim_label: 'Danish civil registration verified' };
  const text = replyText({ segments: [segment(hostile, { marker: '[cp1:DK:7kF9mX2pQ8vL4sT6zR2AQA]' })], unsignedWords: 2 }, withDefaults({ subreddits: ['t'], infoUrl: 'https://example.org/how' }));
  assert.doesNotMatch(text, /cp1:/);
  assert.match(text, /\[How this works\]\(https:\/\/example\.org\/how\)$/);
  assert.equal((text.match(/\]\(/g) ?? []).length, 1);
});

test('signed-only threads: what counts, what is set aside, and what waits', () => {
  const require = { postFlair: 'Verified only' };
  const strict = withDefaults({ subreddits: ['t'], require });
  const at = (segments, unsignedWords = 0) => run(segments, { settings: strict, required: true, unsignedWords });

  assert.deepEqual([at([segment(verified)]).remove, at([segment(verified)]).report], [false, null]);
  for (const [name, d] of Object.entries({
    unsigned: at([]),
    'unsigned remainder': at([segment(verified)], 3),
    mismatch: at([segment(mismatch)]),
    'no proof': at([segment(notFound)]),
    expired: at([segment({ status: 'expired', reason: 'credential_expired', integrity: true })]),
  })) {
    assert.equal(d.remove, true, name);
    assert.equal(d.replyText, requiredNotice(strict), name);
  }
  // An outage is not the commenter's fault: leave the comment and look again later.
  const waiting = at([segment(unreachable)]);
  assert.deepEqual([waiting.remove, waiting.report, waiting.replyText, waiting.retry], [false, null, null, true]);

  const lenient = withDefaults({ subreddits: ['t'], require: { ...require, action: 'report', reply: false } });
  const reported = run([], { settings: lenient, required: true });
  assert.deepEqual([reported.remove, reported.replyText], [false, null]);
  assert.match(reported.report, /signed-only thread/);
  assert.doesNotMatch(requiredNotice(strict), /fake|suspicious|untrusted/i);
});

test('the outcome signature changes when the outcome does', () => {
  assert.equal(run([segment(verified)]).signature, run([segment(verified)]).signature);
  assert.notEqual(run([segment(verified)]).signature, run([segment(mismatch)]).signature);
  assert.notEqual(run([segment(verified)]).signature, run([segment(verified)], { unsignedWords: 1 }).signature);
});

test('the pseudonym\'s count for the day is worded and acted on', () => {
  const counted = (ordinal, extra = {}) => segment({ ...verified, signed_on: '2026-12-04', pseudonym: 'tag' }, { ordinal, ...extra });
  const limited = withDefaults({ subreddits: ['t'], dailyLimit: 3 });
  const text = (seg, s = limited) => replyText({ segments: [seg], unsignedWords: 0 }, s);

  for (const [n, word] of [[1, '1st'], [2, '2nd'], [3, '3rd'], [4, '4th'], [11, '11th'], [12, '12th'], [13, '13th'], [21, '21st'], [22, '22nd'], [101, '101st'], [111, '111th']]) {
    assert.match(text(counted(n)), new RegExp(`It is this pseudonym's ${word} signed message here today\\.`));
  }
  assert.doesNotMatch(text(counted(1), settings), /signed message here today/, 'the first is not remarked on unless a limit is set');
  assert.match(text(counted(4, { overLimit: true })), /4th signed message here today\. That is over this community's limit of 3 a day\./);
  assert.match(text(counted(undefined, { staleDate: true })), /It was signed on 2026-12-04, not on the day it was posted, so it does not count as one of today's\./);

  const over = run([counted(4, { overLimit: true })], { settings: limited });
  assert.deepEqual([over.report, over.remove], ['Civic Proof: pseudonym over the daily limit of 3 signed messages', false]);
  assert.equal(run([counted(4, { overLimit: true })], { settings: withDefaults({ subreddits: ['t'], dailyLimit: 3, overLimit: 'remove' }) }).remove, true);
  const stale = run([counted(undefined, { staleDate: true })], { settings: limited });
  assert.deepEqual([stale.report, stale.remove], [null, false]);

  // In a signed-only thread a comment has to be signed today, by a pseudonym within its limit.
  const strict = withDefaults({ subreddits: ['t'], dailyLimit: 3, require: { postFlair: 'x' } });
  assert.equal(run([counted(2)], { settings: strict, required: true }).remove, false);
  assert.equal(run([counted(4, { overLimit: true })], { settings: strict, required: true }).remove, true);
  assert.equal(run([counted(undefined, { staleDate: true })], { settings: strict, required: true }).remove, true);
  assert.notEqual(run([counted(1)]).signature, run([counted(2)]).signature);
});
