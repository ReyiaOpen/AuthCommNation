// Builds the extension into dist/. Run scripts/build-wasm.sh first.
import { build } from 'esbuild';
import { cpSync, existsSync, mkdirSync, rmSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = dirname(fileURLToPath(import.meta.url));
const dist = join(root, 'dist');
const wasm = join(root, 'wasm', 'civic_proof_bg.wasm');
if (!existsSync(wasm)) {
  console.error('extension/wasm is missing. Run scripts/build-wasm.sh first.');
  process.exit(1);
}

rmSync(dist, { recursive: true, force: true });
mkdirSync(dist);

const common = { bundle: true, target: 'chrome116', logLevel: 'info', legalComments: 'none', absWorkingDir: root };

// Extension pages and the service worker are ES modules.
await build({
  ...common,
  entryPoints: ['src/background.ts', 'src/popup.ts', 'src/enroll.ts', 'src/approve.ts'],
  outdir: dist,
  format: 'esm',
});
// Content scripts cannot be modules: bundle as a single classic script.
await build({ ...common, entryPoints: ['src/content.ts'], outdir: dist, format: 'iife' });

cpSync(join(root, 'static'), dist, { recursive: true });
cpSync(wasm, join(dist, 'civic_proof_bg.wasm'));
console.log('extension built in', dist);
