#!/usr/bin/env bash
# Builds the self-contained playground page into playground/dist/: the core as
# WebAssembly with an in-page mock issuer, its JS bindings, and index.html.
# The result is three static files that can be opened from any web server.
set -euo pipefail
cd "$(dirname "$0")/.."

need="$(grep -A1 '^name = "wasm-bindgen"$' Cargo.lock | sed -n 's/^version = "\(.*\)"/\1/p')"
have="$(wasm-bindgen --version 2>/dev/null | awk '{print $2}' || true)"
if [ "$have" != "$need" ]; then
  echo "wasm-bindgen-cli $need is required (found: ${have:-none})." >&2
  echo "Install it with: cargo install wasm-bindgen-cli --version $need --locked" >&2
  exit 1
fi

# A separate target directory keeps this feature set apart from the extension's build.
cargo build -p civic-proof-wasm --features playground --target wasm32-unknown-unknown \
  --profile wasm-release --target-dir target/playground
out=playground/dist
rm -rf "$out" && mkdir -p "$out"
tmp="$(mktemp -d)"
wasm-bindgen --target web --no-typescript --out-dir "$tmp" --out-name civic_proof \
  target/playground/wasm32-unknown-unknown/wasm-release/civic_proof_wasm.wasm
cp "$tmp/civic_proof.js" "$out/civic_proof.js"
# The module travels as text so the page needs nothing but static .html and .js files.
{ printf 'export default "'; base64 -w0 "$tmp/civic_proof_bg.wasm"; printf '";\n'; } > "$out/civic_proof_wasm.js"
cp playground/index.html "$out/index.html"
rm -rf "$tmp"
ls -l "$out"
