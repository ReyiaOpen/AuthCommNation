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
        unitTests.all {
            // The tests of the app's model run on this computer and load the core built for it.
            it.systemProperty("jna.library.path", repository.resolve("target/debug").path)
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
}
