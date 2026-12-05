// Drives the self-contained playground page in a real Chromium: the monthly
// credential, one pseudonym at a time and three a year, lasting tags for a dating
// profile and a review, and a proof that still checks out ten years later.
//
// Prerequisite: `scripts/build-playground.sh`.

import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { createRequire } from 'node:module';
import { dirname, extname, join } from 'node:path';
import { after, before, test } from 'node:test';
import { fileURLToPath } from 'node:url';

const { chromium } = createRequire(import.meta.url)('playwright');

const dist = join(dirname(fileURLToPath(import.meta.url)), '..', 'playground', 'dist');
const TYPES = { '.html': 'text/html; charset=utf-8', '.js': 'text/javascript; charset=utf-8' };

let server, browser, page, origin;

before(async () => {
  assert.ok(existsSync(join(dist, 'index.html')), 'run scripts/build-playground.sh first');
  server = createServer((request, response) => {
    const name = request.url === '/' ? 'index.html' : request.url.slice(1);
    const file = join(dist, name);
    if (!/^[\w.-]+$/.test(name) || !existsSync(file)) return response.writeHead(404).end();
    response.writeHead(200, { 'content-type': TYPES[extname(name)] ?? 'application/octet-stream' }).end(readFileSync(file));
  });
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  origin = `http://127.0.0.1:${server.address().port}`;
  browser = await chromium.launch();
});

after(async () => {
  await browser?.close();
  server?.close();
});

/** A fresh page in its opening state: Anna enrolled, one public message signed. */
async function open() {
  await page?.close();
  page = await browser.newPage();
  // The page loads web fonts; nothing in the test depends on them.
  await page.route(/fonts\.(googleapis|gstatic)\.com/, (route) => route.abort());
  const errors = [];
  page.on('pageerror', (error) => errors.push(String(error)));
  await page.goto(origin);
  await page.locator('#results .result[data-status="verified"]').waitFor();
  return errors;
}

const reasons = () => page.locator('#results .result').evaluateAll((cards) => cards.map((card) => card.dataset.reason));
const firstReason = async () => (await reasons())[0];
const profileTag = () => page.locator('#profile-tag').textContent();
const pageDate = async () => (await page.locator('#clock').textContent()).replace('Page date: ', '');
const tagNote = () => page.locator('#results .result [data-ordinal]').first().evaluate((note) => ({ ...note.dataset, text: note.textContent }));

async function signMessage(text, setting = 'public') {
  await page.locator('#compose').fill(text);
  await page.locator('#setting').selectOption(setting);
  await page.locator('#sign').click();
  await page.locator('#approve').click();
  await page.locator('#sign-status', { hasText: 'Signed.' }).waitFor();
}

async function skipMonth({ change = false } = {}) {
  if (change) await page.locator('#change').click();
  await page.locator('#skip').click();
}

test('opens with a verified message; an edit breaks it and spacing does not', async () => {
  const errors = await open();
  assert.equal(await firstReason(), 'ok');
  assert.deepEqual({ ...(await tagNote()), text: undefined, tag: undefined }, { ordinal: '1', over: 'false', text: undefined, tag: undefined });
  await page.locator('[data-try="word"]').click();
  assert.equal(await firstReason(), 'content_mismatch');
  assert.equal(await page.locator('#results [data-ordinal]').count(), 0, 'no pseudonym is reported for text that does not match');
  await page.locator('[data-try="reflow"]').click();
  assert.equal(await firstReason(), 'content_mismatch', 'still the edited text');
  await page.locator('[data-try="restore"]').click();
  await page.locator('[data-try="reflow"]').click();
  assert.equal(await firstReason(), 'ok');
  await page.locator('[data-try="move"]').click();
  assert.equal(await firstReason(), 'content_mismatch');
  await page.locator('[data-try="strip"]').click();
  assert.equal(await firstReason(), 'no_marker');
  assert.deepEqual(errors, []);
});

test('a platform counts one pseudonym’s messages for the day', async () => {
  await open();
  for (const n of [2, 3, 4]) await signMessage(`Public message number ${n}.`);
  const note = await tagNote();
  assert.equal(note.ordinal, '4');
  assert.equal(note.over, 'true');
  assert.match(note.text, /over the limit of 3 a day/);
});

test('the credential renews each month and the pseudonym carries on', async () => {
  await open();
  const tag = await profileTag();
  const before = await pageDate();
  await skipMonth();
  const now = await pageDate();
  assert.ok(now > before && now.endsWith('-01'), `${before} -> ${now}`);
  assert.match(await page.locator('#enroll-result').textContent(), /renewed with the issuer, without a sign-in\. Same pseudonym/);
  assert.match(await page.locator('#wallet').textContent(), new RegExp(`Valid ${now} to ${now.slice(0, 8)}(28|29|30|31)`));
  assert.equal(await profileTag(), tag, 'same lasting tag on the dating site');
  // Last month's message: its credential has expired, the store's receipt carries it.
  assert.equal(await firstReason(), 'ok_historical');
  // The new month's credential signs.
  await signMessage('A message in the new month.');
  assert.equal(await firstReason(), 'ok');
});

test('a change of pseudonym starts next month, three a year at most', async () => {
  await open();
  const months = []; // { year, tag } for every month the wallet could sign in
  let refused = 0;
  for (let i = 0; i < 16; i += 1) {
    const before = await profileTag().catch(() => null);
    await page.locator('#change').click();
    assert.match(await page.locator('#wallet').textContent(), /A new pseudonym starts on \d{4}-\d\d-01\. Until then this one stays in use/);
    assert.equal(await profileTag(), before, 'asking changes nothing this month');
    await page.locator('#skip').click();
    if (await page.locator('#wallet', { hasText: 'No credential for' }).count()) {
      // The enrollment period ran out: sign in again. That alone starts no new pseudonym.
      await page.locator('#people .person').first().click();
      assert.match(await page.locator('#enroll-result').textContent(), /A sign-in does not start a new pseudonym/);
    }
    const message = await page.locator('#enroll-result').textContent();
    if (/No new pseudonym/.test(message)) {
      refused += 1;
      assert.equal(await profileTag(), before, 'a refused change leaves the pseudonym as it was');
    }
    months.push({ year: (await pageDate()).slice(0, 4), tag: await profileTag() });
  }
  assert.ok(refused > 0, 'the yearly limit was reached');
  const byYear = Map.groupBy(months, (month) => month.year);
  for (const [year, list] of byYear) {
    const distinct = new Set(list.map((month) => month.tag)).size;
    assert.ok(distinct <= 3, `${year}: ${distinct} pseudonyms`);
    if (list.length === 12) assert.equal(distinct, 3, `${year}: a full year of asking gets exactly three`);
  }
  assert.match(await page.locator('#hold-issuer').textContent(), /3 of 3 started in/);
});

test('signing in again after the enrollment period keeps the pseudonym', async () => {
  await open();
  const tag = await profileTag();
  let lapsed = false;
  for (let i = 0; i < 16 && !lapsed; i += 1) {
    await skipMonth();
    lapsed = (await page.locator('#wallet', { hasText: 'No credential for' }).count()) > 0;
  }
  assert.ok(lapsed, 'the enrollment period ends');
  assert.ok((await pageDate()).endsWith('-04-01'), 'on the first of April');
  await page.locator('#sign').click();
  assert.match(await page.locator('#sign-status').textContent(), /no credential for this month/);
  await page.locator('#people .person').first().click();
  assert.equal(await profileTag(), tag);
  await signMessage('Back after signing in again.');
  assert.equal(await firstReason(), 'ok');
});

test('ten years later the proof still checks out, from the store or from a kept copy', async () => {
  await open();
  await page.locator('#when').selectOption('10');
  assert.equal(await firstReason(), 'ok_historical');
  assert.match(await page.locator('#results .result').textContent(), /signed receipt shows this proof was stored on \d{4}-\d\d-\d\d, while the credential was valid/);
  await page.locator('[data-try="word"]').click();
  assert.equal(await firstReason(), 'content_mismatch', 'and an edit is still caught');
  await page.locator('[data-try="restore"]').click();

  // Without a copy, the reader depends on the store.
  await page.locator('#online').uncheck();
  assert.equal(await firstReason(), 'resolver_unreachable');
  assert.ok(await page.locator('#keep').isDisabled(), 'nothing to copy while the store is away');
  await page.locator('#online').check();
  await page.locator('#keep').click();
  await page.locator('#online').uncheck();
  assert.equal(await firstReason(), 'ok_historical');
  assert.equal(await page.locator('#results [data-from-copy]').getAttribute('data-from-copy'), 'unreachable');
  // A withdrawal empties the store. The reader's copy is the reader's.
  await page.locator('#online').check();
  await page.locator('#withdraw').click();
  assert.equal(await firstReason(), 'ok_historical');
  assert.equal(await page.locator('#results [data-from-copy]').getAttribute('data-from-copy'), 'withdrawn');
  assert.match(await page.locator('#hold-store').textContent(), /withdrawn/);
});

test('a withdrawn proof nobody kept is gone', async () => {
  await open();
  await page.locator('#withdraw').click();
  assert.equal(await firstReason(), 'proof_withdrawn');
});

test('a review is bound to its product: one per pseudonym, and it counts nowhere else', async () => {
  await open();
  await signMessage('Good coffee, slow service.', 'review');
  assert.equal(await page.locator('#checker').inputValue(), 'review');
  const first = await tagNote();
  assert.equal(first.over, 'false');
  assert.match(first.text, /first review of Café Norden/);
  await signMessage('Actually it was terrible.', 'review');
  const second = await tagNote();
  assert.equal(second.over, 'true');
  assert.equal(second.tag, first.tag, 'the same pseudonym shows the same tag for the same product');
  assert.match(second.text, /2nd review of Café Norden\. This site allows one/);
  // Shown as a public post, or to the dating site, the proof does not count.
  for (const elsewhere of ['public', 'dating']) {
    await page.locator('#checker').selectOption(elsewhere);
    assert.equal(await firstReason(), 'context_mismatch');
    assert.equal(await page.locator('#results [data-ordinal]').count(), 0);
  }
});

test('a dating profile keeps one tag from month to month, unlike public posts', async () => {
  await open();
  const publicTag = (await tagNote()).tag;
  await signMessage('Hello, I am new here.', 'dating');
  const member = await tagNote();
  assert.match(member.text, /first message from this member/);
  assert.notEqual(member.tag, publicTag);
  assert.ok(member.tag.startsWith((await profileTag()).replace('…', '')), 'the tag the wallet shows for this site');
  await skipMonth();
  await signMessage('Still here a month later.', 'dating');
  const later = await tagNote();
  assert.equal(later.tag, member.tag);
  assert.match(later.text, /same member as 1 earlier message/);
  // After a change of pseudonym the site sees a new member.
  await skipMonth({ change: true });
  await signMessage('A fresh start.', 'dating');
  const fresh = await tagNote();
  assert.notEqual(fresh.tag, member.tag);
  assert.match(fresh.text, /first message from this member/);
});
