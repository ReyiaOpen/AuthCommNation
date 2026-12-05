// Loads the protocol core (the same WebAssembly module the browser extension ships).

import { readFileSync } from 'node:fs';

const DEFAULT_DIR = new URL('../../extension/wasm/', import.meta.url);

/** Loads and starts the core. Build it first with scripts/build-wasm.sh. */
export async function loadCore(dir = process.env.CIVIC_PROOF_WASM_DIR ? new URL(`file://${process.env.CIVIC_PROOF_WASM_DIR}/`) : DEFAULT_DIR) {
  let core;
  try {
    core = await import(new URL('civic_proof.js', dir).href);
    core.initSync({ module: readFileSync(new URL('civic_proof_bg.wasm', dir)) });
  } catch (error) {
    throw new Error(`Could not load the protocol core from ${dir.href}. Run scripts/build-wasm.sh first. (${error.message})`);
  }
  return core;
}
