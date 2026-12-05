import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("org.jetbrains.kotlin.plugin.compose")
}

val repository = rootDir.resolve("../..").canonicalFile

android {
    namespace = "io.github.reyiaopen.civicproof"
    compileSdk = 36

    defaultConfig {
        applicationId = "io.github.reyiaopen.civicproof"
        minSdk = 26
        targetSdk = 36
        versionCode = 1
        versionName = "0.1.0"
    }

    buildTypes {
        release {
            isMinifyEnabled = false
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    buildFeatures {
        compose = true
    }

    sourceSets["main"].apply {
        // The Kotlin that calls the shared core, written by scripts/build-mobile-bindings.sh.
        java.srcDir(repository.resolve("mobile/generated/kotlin"))
        // The trust policy of the demo issuer and proof store, for a wallet that connects to them.
        assets.srcDir(repository.resolve("config"))
        // The shared core compiled for Android goes to src/main/jniLibs (scripts/build-android.sh).
    }

    testOptions {
        // The screens are tested on this computer too, which needs the app's resources.
        unitTests.isIncludeAndroidResources = true
        unitTests.all {
            // The tests run on this computer and load the core built for it.
            it.systemProperty("jna.library.path", repository.resolve("target/debug").path)
            // Where the test of the screens saves its pictures.
            it.systemProperty("civicproof.screens", layout.buildDirectory.dir("screens").get().asFile.path)
            it.systemProperty("roborazzi.test.record", "true")
            // The test of the screens fetches a copy of Android to draw with, from the same mirror.
            it.systemProperty("robolectric.dependency.repo.url", "https://maven-central.storage-download.googleapis.com/maven2")
            it.outputs.upToDateWhen { false }
            it.testLogging { events("passed", "failed", "skipped") }
        }
    }

    lint {
        abortOnError = true
        // The versions below are a set that builds with this version of the Android
        // plugin. Raising them is a task of its own, not a finding.
        disable += setOf("GradleDependency", "NewerVersionAvailable", "AndroidGradlePluginVersion")
    }
}

kotlin {
    compilerOptions {
        jvmTarget.set(JvmTarget.JVM_17)
    }
}

dependencies {
    // The generated code reaches the core through JNA, in its Android packaging.
    implementation("net.java.dev.jna:jna:5.17.0@aar")
    implementation(platform("androidx.compose:compose-bom:2025.10.00"))
    implementation("androidx.compose.ui:ui")
    implementation("androidx.compose.material3:material3")
    implementation("androidx.activity:activity-compose:1.11.0")
    implementation("androidx.core:core-ktx:1.17.0")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.10.2")

    testImplementation(kotlin("test"))
    testImplementation("org.jetbrains.kotlinx:kotlinx-coroutines-test:1.10.2")
    // JNA with the libraries for this computer, for the tests.
    testImplementation("net.java.dev.jna:jna:5.17.0")
    // The screens, drawn and driven on this computer without a phone or an emulator.
    testImplementation("junit:junit:4.13.2")
    testImplementation("org.robolectric:robolectric:4.16")
    testImplementation("io.github.takahirom.roborazzi:roborazzi:1.50.0")
    testImplementation("io.github.takahirom.roborazzi:roborazzi-compose:1.50.0")
    testImplementation(platform("androidx.compose:compose-bom:2025.10.00"))
    testImplementation("androidx.compose.ui:ui-test-junit4")
    debugImplementation("androidx.compose.ui:ui-test-manifest")
}
