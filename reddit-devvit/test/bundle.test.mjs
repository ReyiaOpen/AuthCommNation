// The built server bundle, started the way Devvit starts it.
//
// Outside Reddit's runtime the Devvit clients have nothing to talk to, so this only
// shows that the single-file bundle loads, routes requests and can start the
// embedded WebAssembly core. Prerequisite: `npm run build`.

import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { existsSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { after, before, test } from 'node:test';
import { fileURLToPath } from 'node:url';

const bundle = join(dirname(fileURLToPath(import.meta.url)), '..', 'dist', 'server', 'index.cjs');
const URL_BASE = 'http://127.0.0.1:18896';
// The context headers Devvit attaches to every request.
const headers = { 'content-type': 'application/json', 'devvit-subreddit': 't5_test', 'devvit-subreddit-name': 'test', 'devvit-app-name': 'civic-proof-check' };
let server;

before(async () => {
  assert.ok(existsSync(bundle), 'run `npm run build` first');
  server = spawn(process.execPath, [bundle], { env: { ...process.env, WEBBIT_PORT: '18896' }, stdio: 'ignore' });
  for (let i = 0; i < 100; i++) {
    try {
      await fetch(`${URL_BASE}/`, { method: 'POST', headers, body: '{}' });
      return;
    } catch {
      await new Promise((resolve) => setTimeout(resolve, 50));
    }
  }
  throw new Error('the bundle did not start');
});
after(() => server?.kill());

test('the bundle starts, routes, and runs the embedded core', async () => {
  const check = await fetch(`${URL_BASE}/internal/menu/self-check`, { method: 'POST', headers, body: '{}' });
  assert.equal(check.status, 200);
  const { showToast } = await check.json();
  assert.match(showToast.text, /^Core: running \(protocol 1\)\./, 'WebAssembly starts from inside the CommonJS bundle');
  assert.match(showToast.text, /Settings: could not be read/, 'as expected outside Reddit');

  assert.equal((await fetch(`${URL_BASE}/internal/nothing-here`, { method: 'POST', headers, body: '{}' })).status, 404);
  // A trigger whose handling fails is still answered, so that it is not redelivered in a loop.
  const trigger = await fetch(`${URL_BASE}/internal/triggers/comment`, {
    method: 'POST', headers,
    body: JSON.stringify({ type: 'CommentCreate', comment: { id: 't1_x', body: 'hello [cp1:DK:7kF9mX2pQ8vL4sT6zR2AQA]', author: 'someone', deleted: false, spam: false, lastModifiedAt: 0 } }),
  });
  assert.deepEqual([trigger.status, await trigger.json()], [200, {}]);
});
