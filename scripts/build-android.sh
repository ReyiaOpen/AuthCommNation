#!/usr/bin/env bash
# Builds the Android app (mobile/android): compiles the shared core for Android,
# writes the Kotlin that calls it, runs the app model's tests on this computer and
# puts the app together.
#
# Needs: the Android SDK (ANDROID_HOME) with an NDK, Rust's Android targets
# (rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android)
# and cargo-ndk (cargo install cargo-ndk).
#
#   scripts/build-android.sh            a debug app
#   scripts/build-android.sh --release  a release app, unsigned
set -euo pipefail
cd "$(dirname "$0")/.."

: "${ANDROID_HOME:?set ANDROID_HOME to the Android SDK}"
if [ -z "${ANDROID_NDK_HOME:-}" ]; then
  ANDROID_NDK_HOME=$(find "$ANDROID_HOME/ndk" -mindepth 1 -maxdepth 1 -type d | sort -V | tail -n 1)
  export ANDROID_NDK_HOME
fi

scripts/build-mobile-bindings.sh >/dev/null

# The core for phones (arm64), older phones (armv7) and emulators on a computer (x86_64).
jni=mobile/android/app/src/main/jniLibs
rm -rf "$jni"
cargo ndk --platform 26 -t arm64-v8a -t armeabi-v7a -t x86_64 -o "$jni" build -p civic-proof-mobile --release

variant=Debug
[ "${1:-}" = "--release" ] && variant=Release
(cd mobile/android && ./gradlew --console=plain "testDebugUnitTest" "lint$variant" "assemble$variant")
find mobile/android/app/build/outputs/apk -name '*.apk'
