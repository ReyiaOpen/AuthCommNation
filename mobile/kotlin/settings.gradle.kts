// Google's mirror of Maven Central is asked first, for plugins and for libraries:
// Maven Central itself limits how much one address may fetch, and build machines
// run into that.
pluginManagement {
    repositories {
        maven("https://maven-central.storage-download.googleapis.com/maven2/")
        gradlePluginPortal()
        mavenCentral()
    }
}

rootProject.name = "civic-proof-kotlin-bindings"
