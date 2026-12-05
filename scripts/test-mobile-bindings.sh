#!/usr/bin/env bash
# Checks that the generated bindings really call the shared core: writes the Swift
# and Kotlin sources, compiles the Kotlin ones and runs them on this computer's
# JVM (mobile/kotlin). This tests the bindings. It does not build an app, and it
# does not compile anything for a phone.
#
# Needs Gradle and, the first time, a connection to Maven Central.
set -euo pipefail
cd "$(dirname "$0")/.."

scripts/build-mobile-bindings.sh >/dev/null
for name in 'func sign(' 'func verify(' 'func commentVector(' 'func beginEnrollment('; do
  grep -qF "$name" mobile/generated/swift/civic_proof_mobile.swift || { echo "the Swift bindings lack: $name" >&2; exit 1; }
done
echo "Swift bindings written (not compiled: that needs a Swift compiler)"

cargo build -q -p civic-proof-mobile --example stand_in_issuer
if ! command -v gradle >/dev/null; then
  echo "Kotlin bindings written, NOT compiled or run: gradle is not installed" >&2
  exit 0
fi
(cd mobile/kotlin && gradle --quiet --console=plain test)
echo "Kotlin bindings compiled and run against the core"
