/*
 * Top-level Gradle build configuration for Seaow Music Native Android (Tier B).
 * Coordinates Android Application, Kotlin Android, and Jetpack Compose compiler plugins.
 */
plugins {
    id("com.android.application") version "8.11.0" apply false
    id("org.jetbrains.kotlin.android") version "2.0.21" apply false
    id("org.jetbrains.kotlin.plugin.compose") version "2.0.21" apply false
}
