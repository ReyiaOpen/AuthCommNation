// Declarations for files that exist only after a build.

declare module '*/generated/core-wasm.mjs' {
  const base64: string;
  export default base64;
}

declare module '*/generated/demo-policy.mjs' {
  const policy: object;
  export default policy;
}

declare module '*/extension/wasm/civic_proof.js' {
  export function initSync(input: { module: BufferSource | WebAssembly.Module }): unknown;
}
