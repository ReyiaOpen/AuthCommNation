// swift-tools-version:5.9
import Foundation
import PackageDescription

// The Civic Proof core for Swift.
//
// CivicProofCore is the generated Swift that calls the shared Rust core. Its
// sources are written into Sources/ by scripts/build-mobile-bindings.sh and are
// not kept in the repository. CivicProofKit is the app's model, written by hand:
// everything the iPhone app does except its screens.
//
// The compiled core reaches the package in one of two ways:
//   * For an iPhone app: as CivicProofFFI.xcframework in this folder, made by
//     scripts/build-ios-framework.sh on a Mac.
//   * On a computer, for the tests: as the library in the folder that
//     CIVIC_PROOF_LIB_DIR names (scripts/test-mobile-bindings.sh sets it).

let framework = "CivicProofFFI.xcframework"
let hasFramework = FileManager.default.fileExists(atPath: Context.packageDirectory + "/" + framework)
let libraryDirectory = ProcessInfo.processInfo.environment["CIVIC_PROOF_LIB_DIR"]

let ffi: Target = hasFramework
    ? .binaryTarget(name: "civic_proof_mobileFFI", path: framework)
    : .systemLibrary(name: "civic_proof_mobileFFI", path: "Sources/civic_proof_mobileFFI")

var linking: [LinkerSetting] = []
if hasFramework {
    // What the core, as a static library, needs from the system on Apple platforms.
    linking += [.linkedLibrary("resolv"), .linkedFramework("Security"), .linkedFramework("SystemConfiguration")]
} else {
    // Find the library when linking, and again when the tests run.
    if let libraryDirectory { linking.append(.unsafeFlags(["-L" + libraryDirectory, "-Xlinker", "-rpath", "-Xlinker", libraryDirectory])) }
    linking.append(.linkedLibrary("civic_proof_mobile"))
}

let package = Package(
    name: "CivicProof",
    platforms: [.iOS(.v17), .macOS(.v14)],
    products: [
        .library(name: "CivicProofCore", targets: ["CivicProofCore"]),
        .library(name: "CivicProofKit", targets: ["CivicProofKit"]),
    ],
    targets: [
        ffi,
        .target(name: "CivicProofCore", dependencies: ["civic_proof_mobileFFI"], linkerSettings: linking),
        .target(name: "CivicProofKit", dependencies: ["CivicProofCore"]),
        .testTarget(name: "CivicProofCoreTests", dependencies: ["CivicProofCore"]),
        .testTarget(name: "CivicProofKitTests", dependencies: ["CivicProofKit"]),
    ]
)
