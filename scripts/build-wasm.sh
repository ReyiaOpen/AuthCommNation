#!/usr/bin/env bash
# Builds civic-proof-core to WebAssembly and generates the JS bindings used by the
# browser extension and the Node tests (output: extension/wasm/).
set -euo pipefail
cd "$(dirname "$0")/.."

need="$(grep -A1 '^name = "wasm-bindgen"$' Cargo.lock | sed -n 's/^version = "\(.*\)"/\1/p')"
have="$(wasm-bindgen --version 2>/dev/null | awk '{print $2}' || true)"
if [ "$have" != "$need" ]; then
  echo "wasm-bindgen-cli $need is required (found: ${have:-none})." >&2
  echo "Install it with: cargo install wasm-bindgen-cli --version $need --locked" >&2
  exit 1
fi

cargo build -p civic-proof-wasm --target wasm32-unknown-unknown --profile wasm-release
rm -rf extension/wasm
wasm-bindgen --target web --out-dir extension/wasm --out-name civic_proof \
  target/wasm32-unknown-unknown/wasm-release/civic_proof_wasm.wasm
ls -l extension/wasm
