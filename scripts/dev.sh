#!/usr/bin/env bash
# Builds everything and runs the local demo: mock issuer, resolver and the two
# fictional platforms. Stop with Ctrl-C.
#
#   scripts/dev.sh            build, then run
#   scripts/dev.sh --no-build run what is already built
set -euo pipefail
cd "$(dirname "$0")/.."

if [ "${1:-}" != "--no-build" ]; then
  cargo build
  scripts/build-wasm.sh >/dev/null
  (cd extension && { [ -d node_modules ] || npm ci; } && node build.mjs)
fi

pids=()
trap 'kill "${pids[@]}" 2>/dev/null || true' EXIT INT TERM
mkdir -p .data
target/debug/civic-proof-issuer & pids+=($!)
target/debug/civic-proof-resolver --data-file .data/resolver.jsonl & pids+=($!)
target/debug/civic-proof-demo & pids+=($!)

cat <<MSG

  Civic Proof demo is running. Everything here is a mock: no real identities.

    Chirp (microblog)       http://localhost:8801
    Torvet (forum)          http://localhost:8802
    Mock issuer             http://localhost:8787
    Resolver                http://localhost:8788

  Load the extension: open chrome://extensions, turn on Developer mode,
  choose "Load unpacked" and select  $(pwd)/extension/dist

  Then click the extension's icon and choose "Get a demo credential".

MSG
wait
