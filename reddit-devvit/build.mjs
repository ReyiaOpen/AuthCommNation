// Builds the app's server into one self-contained CommonJS file, as Devvit requires.
//
// The protocol core is WebAssembly. A Devvit server cannot read files next to its
// bundle, so the module is embedded in the bundle as text.
//
// Prerequisite: scripts/build-wasm.sh (from the repository root).

import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

import { build } from 'esbuild';

const here = dirname(fileURLToPath(import.meta.url));
const wasm = join(here, '..', 'extension', 'wasm', 'civic_proof_bg.wasm');
if (!existsSync(wasm)) {
  console.error('The protocol core has not been built. Run scripts/build-wasm.sh from the repository root first.');
  process.exit(1);
}
mkdirSync(join(here, 'src', 'generated'), { recursive: true });
writeFileSync(join(here, 'src', 'generated', 'core-wasm.mjs'), `export default "${readFileSync(wasm).toString('base64')}";\n`);
writeFileSync(
  join(here, 'src', 'generated', 'demo-policy.mjs'),
  `export default ${JSON.stringify(JSON.parse(readFileSync(join(here, '..', 'config', 'demo-trust-policy.json'), 'utf8')))};\n`,
);

await build({
  entryPoints: [join(here, 'src', 'server', 'index.mjs')],
  outfile: join(here, 'dist', 'server', 'index.cjs'),
  bundle: true,
  platform: 'node',
  format: 'cjs',
  target: 'node22',
  // The core's generated loader mentions import.meta only on a path this app never takes.
  logOverride: { 'empty-import-meta': 'silent' },
});
console.log('built dist/server/index.cjs');
