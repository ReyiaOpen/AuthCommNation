// End-to-end test of the Stage 1 demonstrator, in a real Chromium with the real
// extension, issuer, resolver and two demo platforms.
//
// It walks through the prototype acceptance criteria of the concept paper:
//   1. a test credential holder authorizes a message through a browser client;
//   2. a second independent client verifies it and detects an alteration;
//   3. copying text and marker to a second platform preserves verification;
//   4. a copied marker on different text does not validate;
//   5. valid, invalid, unavailable and unsigned content are told apart;
//   6. no legal identity or raw CPR number appears in public proofs.
//
// Prerequisites: `cargo build`, `scripts/build-wasm.sh`, `npm run build` in extension/.

import assert from 'node:assert/strict';
import { execFile, spawn } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { after, before, test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { promisify } from 'node:util';

// createRequire so that a globally installed Playwright (NODE_PATH) is found too.
const { chromium } = createRequire(import.meta.url)('playwright');

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const bin = (name) => join(root, 'target', 'debug', name);
const extensionDir = join(root, 'extension', 'dist');
const artifacts = join(root, 'e2e', 'artifacts');
const scale = Number(process.env.SCREENSHOT_SCALE ?? 1);

const CHIRP = 'http://localhost:8801';
const TORVET = 'http://localhost:8802';
const RESOLVER = 'http://localhost:8788';
const MARKER = /\[cp1:DK:[A-Za-z0-9]{22}\]/;
const STATEMENT = 'I think Denmark needs a broader discussion about digital sovereignty.';
const FORUM_STATEMENT = ['Open standards are public infrastructure.', 'They should be governed like roads and bridges: in the open, and for everyone.'];

const servers = [];
let context;
let extensionId;
let workdir;
let signedPost; // text + marker as published on Chirp
let bundlePath; // the archive bundle of that post
let forumMarker;

function start(name, args = []) {
  const child = spawn(bin(name), args, { stdio: ['ignore', 'ignore', 'pipe'] });
  let log = '';
  child.stderr.on('data', (chunk) => (log += chunk));
  child.on('exit', (code) => {
    if (code) console.error(`${name} exited with ${code}:\n${log}`);
  });
  servers.push(child);
}

async function waitFor(url) {
  for (let i = 0; i < 100; i++) {
    try {
      await fetch(url);
      return;
    } catch {
      await new Promise((resolve) => setTimeout(resolve, 100));
    }
  }
  throw new Error(`${url} did not come up`);
}

const shot = (page, name) => page.screenshot({ path: join(artifacts, `${name}.png`) });
const extensionPage = (path) => `chrome-extension://${extensionId}/${path}`;
const badge = (scope, status) => scope.locator(`[data-civic-proof-ui="badge"]${status ? `[data-status="${status}"]` : ''}`);

/** Clicks the extension's Sign control, which lives in a closed shadow root. */
async function clickSign(page) {
  const host = page.locator('[data-civic-proof-ui="composer"]');
  await host.waitFor({ state: 'visible' });
  const box = await host.boundingBox();
  await page.mouse.click(box.x + box.width - 20, box.y + box.height / 2);
}

/** Approves (or cancels) the signing request in the extension's approval window. */
async function decide(trigger, { approve = true, expectText } = {}) {
  const [approval] = await Promise.all([context.waitForEvent('page'), trigger()]);
  await approval.waitForLoadState();
  assert.match(approval.url(), /approve\.html/);
  await approval.locator('#content').waitFor({ state: 'visible' });
  if (expectText !== undefined) assert.equal(await approval.locator('#text').textContent(), expectText);
  if (approve) {
    await approval.locator('#approve:not([disabled])').waitFor();
    await shot(approval, 'approve-window');
  }
  await Promise.all([approval.waitForEvent('close'), approval.locator(approve ? '#approve' : '#cancel').click()]);
}

async function postOnChirp(page, text) {
  await page.locator('#compose').fill(text);
  await page.locator('#post').click();
  return page.locator('article.post').first();
}

async function postOnTorvet(page, paragraphs) {
  const editor = page.locator('#editor');
  await editor.click();
  for (const [i, paragraph] of paragraphs.entries()) {
    // A blank line between blocks, so Torvet renders each as its own <p>.
    if (i) await page.keyboard.press('Enter').then(() => page.keyboard.press('Enter'));
    await page.keyboard.insertText(paragraph);
  }
  await page.locator('#post').click();
  return page.locator('article.post').first();
}

/** The text the extension marks as covered by a proof, within one post. */
const highlighted = (post) =>
  post.evaluate((element) => [...(CSS.highlights.get('civic-proof-signed') ?? [])].filter((range) => element.contains(range.commonAncestorContainer)).map((range) => range.toString()));

before(async () => {
  mkdirSync(artifacts, { recursive: true });
  workdir = mkdtempSync(join(tmpdir(), 'civic-proof-e2e-'));
  start('civic-proof-issuer');
  start('civic-proof-resolver');
  start('civic-proof-demo');
  await Promise.all(['http://localhost:8787', RESOLVER, CHIRP, TORVET].map(waitFor));

  context = await chromium.launchPersistentContext(join(workdir, 'profile'), {
    channel: 'chromium',
    headless: true,
    viewport: { width: 1100, height: 800 },
    deviceScaleFactor: scale,
    args: [`--disable-extensions-except=${extensionDir}`, `--load-extension=${extensionDir}`],
  });
  const worker = context.serviceWorkers()[0] ?? (await context.waitForEvent('serviceworker'));
  extensionId = new URL(worker.url()).host;
});

after(async () => {
  await context?.close();
  for (const server of servers) server.kill();
  if (workdir) rmSync(workdir, { recursive: true, force: true });
});

test('enrollment refuses an identity without a CPR number', async () => {
  const page = await context.newPage();
  await page.goto(extensionPage('enroll.html'));
  await page.locator('#start').click();
  await page.waitForURL(/localhost:8787\/authorize/);
  assert.match(await page.locator('.banner').textContent(), /MOCK identity broker/);
  await page.locator('input[value="chris"]').check();
  await page.locator('button[type="submit"]').click();
  await page.locator('#step-error').waitFor({ state: 'visible' });
  assert.match(await page.locator('#error-text').textContent(), /did not attest a registered CPR number/);
  await page.close();
});

test('enrollment issues a demo credential to an eligible test identity', async () => {
  const page = await context.newPage();
  await page.goto(extensionPage('enroll.html'));
  await shot(page, 'enroll-start');
  await page.locator('#start').click();
  await page.waitForURL(/localhost:8787\/authorize/);
  await shot(page, 'mock-broker');
  await page.locator('input[value="anna"]').check();
  await page.locator('button[type="submit"]').click();
  await page.locator('#step-done').waitFor({ state: 'visible' });
  assert.equal(await page.locator('#claim-label').textContent(), 'Danish civil registration verified');
  assert.equal(await page.locator('#demo-tag').isVisible(), true);
  // The one-time code does not linger in the address bar.
  assert.equal(new URL(page.url()).search, '');
  await shot(page, 'enroll-done');
  await page.close();
});

test('unsigned posts get no badge', async () => {
  const page = await context.newPage();
  await page.goto(CHIRP);
  await page.locator('article.post').first().waitFor();
  await page.waitForTimeout(600);
  assert.equal(await badge(page).count(), 0);
  await page.close();
});

test('cancelling the approval signs nothing', async () => {
  const page = await context.newPage();
  await page.goto(CHIRP);
  await page.locator('#compose').fill('A draft I decide not to sign.');
  await decide(() => clickSign(page), { approve: false });
  await page.waitForTimeout(300);
  assert.equal(await page.locator('#compose').inputValue(), 'A draft I decide not to sign.');
  await page.close();
});

test('a holder signs a message on Chirp and it verifies there', async () => {
  const page = await context.newPage();
  await page.goto(CHIRP);
  // Extra white space is part of what the person typed; the approval shows the canonical text.
  await page.locator('#compose').fill(`  ${STATEMENT.replace('needs a', 'needs  a')}  `);
  await shot(page, 'chirp-compose');
  await decide(() => clickSign(page), { expectText: STATEMENT });

  await page.waitForFunction(() => /\[cp1:DK:/.test(document.querySelector('#compose').value));
  signedPost = await page.locator('#compose').inputValue();
  assert.match(signedPost, MARKER);
  await shot(page, 'chirp-marker-added');

  await page.locator('#post').click();
  const post = page.locator('article.post').first();
  await badge(post, 'verified').waitFor();
  assert.equal(await badge(post).getAttribute('data-reason'), 'ok');
  // Exactly the signed statement is marked as covered by the proof.
  assert.deepEqual(await highlighted(post), [STATEMENT.replace('needs a', 'needs  a')]);

  await badge(post).click();
  await shot(page, 'chirp-verified');
  await page.close();
});

test('the published proof is sealed and reveals no identity', async () => {
  const marker = signedPost.match(MARKER)[0];
  const { stdout: exported } = await promisify(execFile)(bin('civic-proof'), ['export', marker], { cwd: root });
  // The archive bundle: the sealed proof, the resolver's signed receipt for the day it
  // was stored, and the proof in readable form.
  const bundle = JSON.parse(exported);
  assert.deepEqual(Object.keys(bundle).sort(), ['marker', 'proof', 'receipt', 'sealed']);
  const { proof } = bundle;
  assert.deepEqual(Object.keys(proof).sort(), ['canon', 'claim', 'digest', 'issuer', 'kid', 'nym', 'proof', 'signed_on', 'v', 'valid_from', 'valid_until']);
  assert.deepEqual(Object.keys(bundle.receipt).sort(), ['kid', 'lookup', 'sealed_sha256', 'sig', 'stored_on', 'v']);
  // Nothing readable in it names the person. (Random base64 is left out of the search:
  // by chance it spells short words now and then.)
  const readable = JSON.stringify({
    proof: { ...proof, proof: undefined, nym: undefined, digest: undefined },
    receipt: { ...bundle.receipt, sig: undefined, sealed_sha256: undefined, lookup: undefined },
  });
  assert.doesNotMatch(readable, /anna|testesen|mock-sub|cpr[^_]|\d{6}-?\d{4}/i);
  // And the opaque values have exactly the size of what they are, with no room for more.
  const size = (value) => Buffer.from(value, 'base64url').length;
  assert.deepEqual([size(proof.proof), size(proof.nym), size(proof.digest), size(bundle.receipt.sig)], [344, 48, 32, 64]);
  bundlePath = join(workdir, 'bundle.json');
  writeFileSync(bundlePath, exported);

  // What the resolver holds is ciphertext: none of the proof's fields are readable.
  const worker = context.serviceWorkers()[0];
  const lookupId = await worker.evaluate(async (m) => {
    const bytes = Uint8Array.from(atob(m.slice(8, 30).replace(/-/g, '+').replace(/_/g, '/')), (c) => c.charCodeAt(0));
    const key = await crypto.subtle.importKey('raw', bytes, 'HKDF', false, ['deriveBits']);
    const params = { name: 'HKDF', hash: 'SHA-256', salt: new TextEncoder().encode('civic-proof/v1'), info: new TextEncoder().encode('lookup') };
    const out = new Uint8Array(await crypto.subtle.deriveBits(params, key, 128));
    return btoa(String.fromCharCode(...out)).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
  }, marker);
  const stored = Buffer.from(await (await fetch(`${RESOLVER}/v1/proofs/${lookupId}`)).arrayBuffer()).toString('latin1');
  for (const field of ['DK_CPR_REGISTERED', 'demo-issuer', proof.digest, 'valid_until']) assert.equal(stored.includes(field), false, field);
});

test('ten years on, the archived bundle still verifies with no service running', async () => {
  // The credential behind the post is valid for one month. What carries it across the
  // years is the resolver's receipt in the bundle. No resolver or issuer is asked here:
  // the CLI is pointed at an address where nothing listens.
  const tenYearsOn = `${new Date().getUTCFullYear() + 10}-06-15`;
  const check = (text, file = bundlePath) =>
    new Promise((resolve) => {
      const child = execFile(bin('civic-proof'), ['--resolver', 'http://127.0.0.1:9', 'verify-exported', '--bundle', file, '--today', tenYearsOn], { cwd: root },
        (error, stdout) => resolve({ code: error ? error.code : 0, stdout }));
      child.stdin.end(text);
    });
  const intact = await check(STATEMENT);
  assert.equal(intact.code, 0, intact.stdout);
  assert.match(intact.stdout, /^VERIFIED: Danish civil registration verified.*the proof was recorded on \d{4}-\d{2}-\d{2}, while its credential/);
  assert.equal((await check(STATEMENT.replace('broader', 'narrower'))).code, 1);
  // The message as it was posted, marker and all, is accepted just the same.
  assert.equal((await check(signedPost)).code, 0);
  assert.equal((await check(signedPost.replace('broader', 'narrower'))).code, 1);

  // Without the receipt, or with its date changed, the old proof is only "expired".
  const bundle = JSON.parse(readFileSync(bundlePath, 'utf8'));
  for (const [name, receipt] of [['no-receipt', null], ['redated', { ...bundle.receipt, stored_on: '2020-01-01' }]]) {
    const file = join(workdir, `bundle-${name}.json`);
    writeFileSync(file, JSON.stringify({ ...bundle, receipt }));
    const result = await check(STATEMENT, file);
    assert.equal(result.code, 1, name);
    assert.match(result.stdout, /^EXPIRED/, name);
  }
});

test('a second, independent client (the CLI) verifies the message and detects an alteration', async () => {
  const run = async (text) => {
    const file = join(workdir, 'message.txt');
    writeFileSync(file, text);
    try {
      const { stdout } = await promisify(execFile)(bin('civic-proof'), ['verify', '--json', file], { cwd: root });
      return JSON.parse(stdout)[0].result;
    } catch (error) {
      return JSON.parse(error.stdout)[0].result; // non-zero exit for anything but "verified"
    }
  };
  assert.equal((await run(signedPost)).status, 'verified');
  const altered = await run(signedPost.replace('broader', 'narrower'));
  assert.deepEqual([altered.status, altered.reason], ['invalid', 'content_mismatch']);
});

test('text and marker copied to a second platform still verify', async () => {
  const page = await context.newPage();
  await page.goto(TORVET);
  const marker = signedPost.match(MARKER)[0];
  // Torvet re-renders the text as paragraphs; the marker ends up in its own <p>.
  const post = await postOnTorvet(page, [STATEMENT, marker]);
  await badge(post, 'verified').waitFor();
  assert.deepEqual(await highlighted(post), [STATEMENT]);
  await shot(page, 'torvet-copied-verified');
  await page.close();
});

test('a copied marker on different text does not validate', async () => {
  const page = await context.newPage();
  await page.goto(TORVET);
  const marker = signedPost.match(MARKER)[0];
  const post = await postOnTorvet(page, ['Denmark should leave every international standards body.', marker]);
  await badge(post, 'invalid').waitFor();
  assert.equal(await badge(post).getAttribute('data-reason'), 'content_mismatch');
  assert.deepEqual(await highlighted(post), []);
  await badge(post).click();
  await shot(page, 'torvet-copied-marker-invalid');
  await page.close();
});

test('an unsigned preface in front of a signed statement is not covered by the proof', async () => {
  const page = await context.newPage();
  await page.goto(TORVET);
  const marker = signedPost.match(MARKER)[0];
  // Marker in its own paragraph: the whole post body is the statement, so it fails.
  let post = await postOnTorvet(page, ['BREAKING: she finally admits it.', STATEMENT, marker]);
  await badge(post, 'invalid').waitFor();
  // Marker directly after the signed paragraph: that paragraph verifies, and only
  // that paragraph is marked as signed.
  post = await postOnTorvet(page, ['BREAKING: she finally admits it.', `${STATEMENT} ${marker}`]);
  await badge(post, 'verified').waitFor();
  assert.deepEqual(await highlighted(post), [STATEMENT]);
  await shot(page, 'torvet-preface');
  await page.close();
});

test('editing a signed post after publication is detected', async () => {
  const page = await context.newPage();
  await page.goto(CHIRP);
  const post = page.locator('article.post').first();
  await badge(post, 'verified').waitFor();
  await post.getByRole('button', { name: 'Edit' }).click();
  const box = post.locator('textarea');
  await box.fill((await box.inputValue()).replace('broader', 'narrower'));
  await post.getByRole('button', { name: 'Save edit' }).click();
  await badge(page.locator('article.post').first(), 'invalid').waitFor();
  await shot(page, 'chirp-edited-invalid');

  // Restoring the original wording restores verification.
  await page.locator('article.post').first().getByRole('button', { name: 'Edit' }).click();
  await page.locator('article.post').first().locator('textarea').fill(signedPost);
  await page.locator('article.post').first().getByRole('button', { name: 'Save edit' }).click();
  await badge(page.locator('article.post').first(), 'verified').waitFor();
  await page.close();
});

test('a marker without a stored proof is unavailable, not invalid', async () => {
  const page = await context.newPage();
  await page.goto(CHIRP);
  const post = await postOnChirp(page, 'Just words with a made-up marker.\n\n[cp1:DK:7kF9mX2pQ8vL4sT6zR2AQA]');
  await badge(post, 'unavailable').waitFor();
  assert.equal(await badge(post).getAttribute('data-reason'), 'proof_not_found');
  await badge(post).click();
  await shot(page, 'chirp-unavailable');
  await page.close();
});

test('signing in a rich-text editor, and quoting a signed post', async () => {
  const page = await context.newPage();
  await page.goto(TORVET);
  const editor = page.locator('#editor');
  await editor.click();
  await page.keyboard.insertText(FORUM_STATEMENT[0]);
  await page.keyboard.press('Enter');
  await page.keyboard.press('Enter');
  await page.keyboard.insertText(FORUM_STATEMENT[1]);
  await decide(() => clickSign(page), { expectText: FORUM_STATEMENT.join('\n') });
  await page.waitForFunction(() => /\[cp1:DK:/.test(document.querySelector('#editor').innerText));
  forumMarker = (await editor.innerText()).match(MARKER)[0];
  await page.locator('#post').click();
  const post = page.locator('article.post').first();
  await badge(post, 'verified').waitFor();
  await shot(page, 'torvet-signed');

  // Someone else quotes it and adds an unsigned comment: the quoted statement keeps
  // its proof, the comment has none.
  await post.getByRole('button', { name: 'Quote' }).click();
  await page.locator('#author').fill('Ræven bag øret');
  await editor.click();
  await page.keyboard.insertText('Worth reading, though I only half agree.');
  await page.locator('#post').click();
  const quoting = page.locator('article.post').first();
  await badge(quoting.locator('blockquote'), 'verified').waitFor();
  assert.equal(await badge(quoting.locator('.body')).count(), 0);
  await badge(quoting.locator('blockquote')).click();
  await shot(page, 'torvet-quote');
  await page.close();
});

test('a message signed with the CLI verifies in the browser', async () => {
  const cli = (args, input) =>
    new Promise((resolve, reject) => {
      const child = execFile(bin('civic-proof'), ['--wallet', join(workdir, 'cli-wallet.json'), ...args], { cwd: root }, (error, stdout) => (error ? reject(error) : resolve(stdout)));
      child.stdin.end(input ?? '');
    });
  await cli(['enroll', '--identity', 'dana']);
  const signed = await cli(['sign'], 'Signed from a terminal, read in a browser.');
  const page = await context.newPage();
  await page.goto(CHIRP);
  const post = await postOnChirp(page, signed);
  await badge(post, 'verified').waitFor();
  await page.close();
});

test('a wallet renews without a sign-in, changes pseudonym from next month, and keeps it across a sign-in', async () => {
  const run = (wallet, args, input) =>
    new Promise((resolve) => {
      const child = execFile(bin('civic-proof'), ['--wallet', join(workdir, wallet), ...args], { cwd: root }, (error, stdout, stderr) =>
        resolve({ code: error ? error.code : 0, stdout, stderr }));
      child.stdin.end(input ?? '');
    });
  const cli = (args, input) => run('erik-wallet.json', args, input);
  const SITE = 'meet.example';
  const tagOnSite = async (text) => {
    const signed = await cli(['sign', '--context', SITE, '--lasting'], text);
    assert.equal(signed.code, 0, signed.stderr);
    const [{ result }] = JSON.parse((await cli(['verify', '--context', SITE, '--json'], signed.stdout)).stdout);
    assert.deepEqual([result.status, result.pseudonym_scope], ['verified', 'context']);
    return result.pseudonym;
  };
  const now = new Date();
  const firstOf = (monthsAhead) => new Date(Date.UTC(now.getUTCFullYear(), now.getUTCMonth() + monthsAhead, 1)).toISOString().slice(0, 10);

  assert.equal((await cli(['enroll', '--identity', 'erik'])).code, 0);
  // Next month's credential, asked for with a new pseudonym. No sign-in is involved.
  // (Done before anything is signed: late in a month, signing fetches it unasked.)
  const renewed = await cli(['renew', '--change-pseudonym']);
  assert.equal(renewed.code, 0, renewed.stderr);
  assert.match(renewed.stdout, new RegExp(`Credential for ${firstOf(1)} to \\d{4}-\\d\\d-\\d\\d stored`));
  assert.match(renewed.stdout, /starts a new pseudonym/);
  const status = (await cli(['status'])).stdout;
  assert.equal(status.match(/^credential: /gm).length, 2, status);
  // In December the new pseudonym is next year's first; otherwise it is this year's second.
  assert.match(status, new RegExp(`pseudonym: ${now.getUTCMonth() === 11 ? 1 : 2} of the 3`));
  // Nothing further is issued ahead of time.
  const again = await cli(['renew']);
  assert.notEqual(again.code, 0);
  assert.match(again.stderr, /already been issued/);

  // This month the wallet is still one member of the site, post after post.
  const profile = await tagOnSite('Hello from my profile.');
  assert.equal(await tagOnSite('A second post on the same site.'), profile);

  // Signing in again from the same wallet issues nothing and keeps the pseudonym.
  const signedIn = await cli(['enroll', '--identity', 'erik']);
  assert.match(signedIn.stdout, /Your pseudonym carries on/);
  assert.equal(await tagOnSite('Signed in again, same member.'), profile);

  // A sign-in from another device starts a new pseudonym, after the months already
  // issued, and retires the first wallet's token.
  const other = await run('erik-second-device.json', ['enroll', '--identity', 'erik']);
  assert.match(other.stdout, new RegExp(`the new one starts on ${firstOf(2)}`));
  const retired = await cli(['renew']);
  assert.notEqual(retired.code, 0);
  assert.match(retired.stderr, /later sign-in replaced it/);
  // What the first wallet already holds still signs until it runs out.
  assert.equal(await tagOnSite('The old device, for the rest of the month.'), profile);
});

test('click-to-check mode performs no lookup until asked', async () => {
  const popup = await context.newPage();
  await popup.goto(extensionPage('popup.html'));
  await popup.locator('#auto-verify').uncheck();

  const page = await context.newPage();
  await page.goto(TORVET);
  const first = page.locator('article.post').first();
  await badge(first.locator('blockquote'), 'idle').waitFor();
  await badge(first.locator('blockquote')).click();
  await badge(first.locator('blockquote'), 'verified').waitFor();
  await page.close();

  await popup.locator('#auto-verify').check();
  await popup.close();
});

test('the popup shows the wallet, checks pasted text, and withdraws a proof', async () => {
  const popup = await context.newPage();
  await popup.setViewportSize({ width: 380, height: 900 });
  await popup.goto(extensionPage('popup.html'));
  await popup.locator('#credential-some').waitFor({ state: 'visible' });
  assert.equal(await popup.locator('#history li').count(), 2);

  await popup.locator('#manual-text').fill(signedPost);
  await popup.locator('#manual-verify').click();
  await popup.locator('#manual-results .result').waitFor();
  assert.match(await popup.locator('#manual-results').textContent(), /Danish civil registration verified/);
  await shot(popup, 'popup');

  // Withdraw the forum statement (most recent entry).
  await popup.locator('#history li').first().getByRole('button', { name: 'Withdraw' }).click();
  await popup.waitForFunction(() => document.querySelectorAll('#history li').length === 1);
  await popup.close();

  const page = await context.newPage();
  await page.goto(TORVET);
  const withdrawn = page.locator('article.post').nth(1);
  await badge(withdrawn, 'unavailable').waitFor();
  assert.equal(await badge(withdrawn).getAttribute('data-reason'), 'proof_withdrawn');
  assert.ok(forumMarker);
  await page.close();
});
