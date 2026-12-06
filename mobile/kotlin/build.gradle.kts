// Compiles the generated Kotlin bindings and runs them against the shared core on
// this computer's JVM. It checks the bindings, not an Android app: there is none
// yet. Run it through scripts/test-mobile-bindings.sh, which builds the core and
// writes the bindings first.

plugins {
    kotlin("jvm") version "2.2.20"
}

repositories {
    maven("https://maven-central.storage-download.googleapis.com/maven2/")
    mavenCentral()
}

dependencies {
    // The generated code calls the core through JNA. An Android app uses the same
    // library in its Android packaging ("net.java.dev.jna:jna:<version>@aar").
    implementation("net.java.dev.jna:jna:5.17.0")
    testImplementation(kotlin("test"))
    testImplementation("org.jetbrains.kotlinx:kotlinx-serialization-json:1.9.0")
}

kotlin.sourceSets["main"].kotlin.srcDir("../generated/kotlin")

val repository = rootDir.resolve("../..").canonicalFile

tasks.test {
    useJUnitPlatform()
    systemProperty("jna.library.path", repository.resolve("target/debug").path)
    systemProperty("civicproof.issuer", repository.resolve("target/debug/examples/stand_in_issuer").path)
    // A running issuer and proof store, started by scripts/test-mobile-bindings.sh.
    systemProperty("civicproof.issuerUrl", System.getenv("CIVIC_PROOF_ISSUER_URL") ?: "")
    systemProperty("civicproof.storeUrl", System.getenv("CIVIC_PROOF_STORE_URL") ?: "")
    systemProperty("civicproof.policy", repository.resolve("config/demo-trust-policy.json").path)
    // The core is rebuilt outside Gradle, so never reuse an earlier result.
    outputs.upToDateWhen { false }
    testLogging {
        events("passed", "failed", "skipped")
        showStandardStreams = true
    }
}
