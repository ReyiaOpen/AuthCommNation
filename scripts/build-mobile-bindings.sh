#!/usr/bin/env bash
# Writes the Swift and Kotlin sources through which iOS and Android apps call the
# shared core (crates/civic-proof-mobile), into mobile/generated/.
#
# This runs on any machine with Rust. Building the library for a phone needs more:
#   iOS:      a Mac with Xcode, and the targets aarch64-apple-ios and aarch64-apple-ios-sim
#   Android:  the Android NDK, and the targets aarch64-linux-android and x86_64-linux-android
# See docs/mobile-apps.md.
set -euo pipefail
cd "$(dirname "$0")/.."

cargo build -p civic-proof-mobile
case "$(uname -s)" in
  Darwin) lib=target/debug/libcivic_proof_mobile.dylib ;;
  *) lib=target/debug/libcivic_proof_mobile.so ;;
esac

# The generator reads crates/civic-proof-mobile/uniffi.toml by itself.
rm -rf mobile/generated
mkdir -p mobile/generated/swift mobile/generated/kotlin
for language in swift kotlin; do
  cargo run -q -p civic-proof-mobile --features bindgen --bin uniffi-bindgen -- \
    generate --library "$lib" --language "$language" --no-format --out-dir "mobile/generated/$language"
done

# The Swift package (mobile/swift) is built from these sources. Its own folder has
# to hold them, so they are copied there. The copies are not kept in the repository.
ffi=mobile/swift/Sources/civic_proof_mobileFFI
rm -rf "$ffi" mobile/swift/Sources/CivicProofCore
mkdir -p "$ffi" mobile/swift/Sources/CivicProofCore
cp mobile/generated/swift/civic_proof_mobileFFI.h "$ffi/"
cp mobile/generated/swift/civic_proof_mobileFFI.modulemap "$ffi/module.modulemap"
cp mobile/generated/swift/civic_proof_mobile.swift mobile/swift/Sources/CivicProofCore/

find mobile/generated -type f | sort
