#!/usr/bin/env bash
# Runs every test suite: Rust (unit, protocol, vectors, properties), the Python
# reference check of the vectors, the WebAssembly vector test, the Reddit bot and
# Devvit app, the bindings for phone apps, and the browser tests of the demo and
# of the playground page.
#
#   scripts/test.sh            everything
#   scripts/test.sh --no-e2e   skip the browser tests (they need Playwright and Chromium)
set -euo pipefail
cd "$(dirname "$0")/.."

echo "== Rust =="
cargo test --workspace

echo "== Test vectors, independent Python reference =="
python3 test-vectors/reference.py check

echo "== WebAssembly build against the vectors =="
scripts/build-wasm.sh >/dev/null
(cd extension && { [ -d node_modules ] || npm ci; } && npm run --silent typecheck && npm test --silent)

echo "== Reddit bot, against a stand-in for Reddit's API =="
cargo build
(cd reddit-bot && npm test --silent)

echo "== Similar-comment analysis =="
(cd analysis && npm test --silent)

echo "== Devvit app: type-check against the SDK, build, tests with stand-ins =="
(cd reddit-devvit && { [ -d node_modules ] || npm ci; } && npm run --silent build && npm run --silent typecheck && npm test --silent)

echo "== Bindings for phone apps: written for Swift and Kotlin, Kotlin run on the JVM =="
scripts/test-mobile-bindings.sh

if [ "${1:-}" != "--no-e2e" ]; then
  echo "== Browser end-to-end =="
  cargo build
  (cd extension && node build.mjs)
  (cd e2e && node --test --test-timeout=120000 demo.test.mjs)

  echo "== Playground page, in a browser =="
  scripts/build-playground.sh >/dev/null
  (cd e2e && node --test --test-timeout=180000 playground.test.mjs)
fi
