// AGP 9 compiles Kotlin itself (built-in Kotlin), so no module applies
// org.jetbrains.kotlin.android. Declaring the Compose compiler plugin here
// lines the Kotlin Gradle plugin up with its version (libs.versions.toml).
plugins {
    alias(libs.plugins.android.application) apply false
    alias(libs.plugins.kotlin.compose) apply false
}
