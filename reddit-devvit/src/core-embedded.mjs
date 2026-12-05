// Starts the protocol core from the copy embedded in the bundle by build.mjs.

import * as core from '../../extension/wasm/civic_proof.js';
import wasm from './generated/core-wasm.mjs';

let started = false;

/** Returns the started core. Throws if this runtime cannot run WebAssembly. */
export function loadCore() {
  if (!started) {
    if (typeof WebAssembly === 'undefined') throw new Error('this runtime has no WebAssembly');
    core.initSync({ module: Buffer.from(wasm, 'base64') });
    started = true;
  }
  return core;
}
