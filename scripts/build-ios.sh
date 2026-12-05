#!/usr/bin/env bash
# Builds the iPhone app (mobile/ios). Needs a Mac with Xcode, Rust's iOS targets
# (rustup target add aarch64-apple-ios aarch64-apple-ios-sim x86_64-apple-ios) and
# XcodeGen (brew install xcodegen).
#
#   scripts/build-ios.sh              the shared core as a framework, the Xcode project,
#                                     and a build of the app for the simulator
#   scripts/build-ios.sh --no-build   stop after the framework and the Xcode project
#
# The Xcode project it writes is mobile/ios/CivicProof.xcodeproj. Open that to run
# the app on a phone.
set -euo pipefail
cd "$(dirname "$0")/.."

[ "$(uname -s)" = Darwin ] || { echo "The iPhone app can only be built on a Mac with Xcode." >&2; exit 1; }

scripts/build-mobile-bindings.sh >/dev/null

# The shared core for iPhones, and for the simulator on both kinds of Mac.
export IPHONEOS_DEPLOYMENT_TARGET=17.0
for target in aarch64-apple-ios aarch64-apple-ios-sim x86_64-apple-ios; do
  cargo build -p civic-proof-mobile --release --target "$target"
done

work=target/ios-framework
framework=mobile/swift/CivicProofFFI.xcframework
rm -rf "$work" "$framework"
mkdir -p "$work/headers" "$work/simulator"
cp mobile/generated/swift/civic_proof_mobileFFI.h "$work/headers/"
cp mobile/generated/swift/civic_proof_mobileFFI.modulemap "$work/headers/module.modulemap"
lipo -create \
  target/aarch64-apple-ios-sim/release/libcivic_proof_mobile.a \
  target/x86_64-apple-ios/release/libcivic_proof_mobile.a \
  -output "$work/simulator/libcivic_proof_mobile.a"
xcodebuild -create-xcframework \
  -library target/aarch64-apple-ios/release/libcivic_proof_mobile.a -headers "$work/headers" \
  -library "$work/simulator/libcivic_proof_mobile.a" -headers "$work/headers" \
  -output "$framework"

(cd mobile/ios && xcodegen generate --quiet)
echo "Wrote $framework and mobile/ios/CivicProof.xcodeproj"

if [ "${1:-}" != "--no-build" ]; then
  # A build for the simulator needs no Apple account and no signing.
  xcodebuild -project mobile/ios/CivicProof.xcodeproj -scheme CivicProof \
    -sdk iphonesimulator -destination 'generic/platform=iOS Simulator' \
    -derivedDataPath target/ios-build CODE_SIGNING_ALLOWED=NO build
  echo "Built the iPhone app for the simulator"
fi
