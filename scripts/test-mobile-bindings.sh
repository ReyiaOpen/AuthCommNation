#!/usr/bin/env bash
# Checks that the generated bindings really drive the shared core. It writes the
# Swift and Kotlin sources, then runs the same tests in each language on this
# computer: against a stand-in issuer, and against the real issuer and proof store
# started here for the purpose.
#
#   Kotlin: mobile/kotlin, on the JVM. Needs Gradle and, the first time, Maven Central.
#   Swift:  mobile/swift, with `swift test`. Needs a Swift toolchain on the PATH.
#
# This tests the bindings and the wallet. It does not build an app, and it does not
# compile anything for a phone.
set -euo pipefail
cd "$(dirname "$0")/.."
root=$PWD

scripts/build-mobile-bindings.sh >/dev/null
for name in 'func sign(' 'func commentVector(' 'open class Wallet' 'func enrollDemo('; do
  grep -qF "$name" mobile/generated/swift/civic_proof_mobile.swift || { echo "the Swift bindings lack: $name" >&2; exit 1; }
done
cargo build -q -p civic-proof-mobile --example stand_in_issuer
cargo build -q -p civic-proof-issuer -p civic-proof-resolver

servers=()
stop_servers() {
  for pid in "${servers[@]}"; do kill "$pid" 2>/dev/null || true; done
  servers=()
}
trap stop_servers EXIT

free_port() {
  python3 -c 'import socket; s = socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1])'
}

# Starts a fresh issuer and proof store, so that each language meets an issuer that
# has not seen its test identities before.
start_servers() {
  stop_servers
  local issuer_port store_port
  issuer_port=$(free_port)
  store_port=$(free_port)
  target/debug/civic-proof-issuer --listen "127.0.0.1:$issuer_port" >/dev/null 2>&1 &
  servers+=($!)
  target/debug/civic-proof-resolver --listen "127.0.0.1:$store_port" >/dev/null 2>&1 &
  servers+=($!)
  export CIVIC_PROOF_ISSUER_URL="http://127.0.0.1:$issuer_port"
  export CIVIC_PROOF_STORE_URL="http://127.0.0.1:$store_port"
  for url in "$CIVIC_PROOF_ISSUER_URL" "$CIVIC_PROOF_STORE_URL"; do
    for _ in $(seq 100); do
      curl -s -o /dev/null --noproxy '*' "$url" && continue 2
      python3 -c 'import time; time.sleep(0.05)'
    done
    echo "a server did not start at $url" >&2
    exit 1
  done
}

export CIVIC_PROOF_LIB_DIR="$root/target/debug"
export CIVIC_PROOF_ISSUER="$root/target/debug/examples/stand_in_issuer"
export CIVIC_PROOF_POLICY="$root/config/demo-trust-policy.json"

if command -v gradle >/dev/null; then
  start_servers
  (cd mobile/kotlin && gradle --quiet --console=plain test)
  echo "Kotlin: bindings compiled and run against the core, the issuer and the proof store"
else
  echo "Kotlin: bindings written, NOT compiled or run (gradle is not installed)" >&2
fi

if command -v swift >/dev/null; then
  start_servers
  (cd mobile/swift && LD_LIBRARY_PATH="$CIVIC_PROOF_LIB_DIR${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}" DYLD_LIBRARY_PATH="$CIVIC_PROOF_LIB_DIR" swift test 2>&1 | grep -E "Executed [0-9]+ tests|error:" | tail -n 1)
  echo "Swift: bindings compiled and run against the core, the issuer and the proof store"
else
  echo "Swift: bindings written, NOT compiled or run (no swift on the PATH)" >&2
fi
