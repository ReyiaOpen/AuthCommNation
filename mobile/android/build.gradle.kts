// The Civic Proof app for Android. Build it with scripts/build-android.sh, which
// first compiles the shared core for Android and writes the Kotlin that calls it.

plugins {
    id("com.android.application") version "8.13.2" apply false
    id("org.jetbrains.kotlin.android") version "2.2.20" apply false
    id("org.jetbrains.kotlin.plugin.compose") version "2.2.20" apply false
}
