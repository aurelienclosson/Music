/*
 * Module Gradle build script for Seaow Music Native Android Tier B (:app, com.seaow.music).
 *
 * Enforces Seaow platform and security invariants:
 * - compileSdk = 36, minSdk = 26, targetSdk = 35, Kotlin + Jetpack Compose (Material 3) + Media3 + JNA.
 * - Preserves `direct` (self-hosted default) and `store` (Samsung Galaxy Store / Google Play) product
 *   flavors aligned with `src/direct/AndroidManifest.xml` and `src/store/AndroidManifest.xml`.
 * - Sources signing credentials strictly from environment variables outside the repository.
 * - Generates `uniffi.seaowcore` Kotlin bindings (`generateSeaowCoreUniffiKotlin`) via `seaowcore_bindgen`
 *   and stages `libseaowcore.so` (`arm64-v8a`, `x86_64`) with 16 KB page alignment for Android 15+.
 */
import java.io.File

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("org.jetbrains.kotlin.plugin.compose")
}

data class TauriAndroidVersion(val versionName: String, val versionCode: Int)

fun resolveSeaowAndroidVersion(projectDir: File): TauriAndroidVersion {
    val confFile = File(projectDir, "../../desktop/shell/tauri.android.conf.json")
    if (!confFile.isFile) return TauriAndroidVersion("1.0.12", 1_000_012)
    val raw = confFile.readText(Charsets.UTF_8)
    val versionMatch = Regex(""""version"\s*:\s*"([^"]+)"""").find(raw)
    val codeMatch = Regex(""""versionCode"\s*:\s*(\d+)""").find(raw)
    val vName = versionMatch?.groupValues?.getOrNull(1)?.takeIf { it.isNotBlank() } ?: "1.0.12"
    val vCode = codeMatch?.groupValues?.getOrNull(1)?.toIntOrNull() ?: 1_000_012
    return TauriAndroidVersion(vName, vCode)
}

val seaowVersion = resolveSeaowAndroidVersion(projectDir)
val generatedJniLibsDir = layout.buildDirectory.dir("generated/jniLibs")
val generatedUniffiKotlinDir = layout.buildDirectory.dir("generated/source/uniffi/kotlin")

android {
    namespace = "com.seaow.music"
    compileSdk = 36

    defaultConfig {
        applicationId = "com.seaow.music"
        minSdk = 26
        targetSdk = 35
        versionCode = seaowVersion.versionCode
        versionName = seaowVersion.versionName

        ndk {
            abiFilters += listOf("arm64-v8a", "x86_64")
        }

        vectorDrawables {
            useSupportLibrary = true
        }
    }

    signingConfigs {
        create("releaseEnv") {
            val ksPath = System.getenv("SEAOW_ANDROID_KEYSTORE_PATH")?.takeIf { it.isNotBlank() }
            if (ksPath != null && File(ksPath).isFile) {
                storeFile = File(ksPath)
                storePassword = System.getenv("SEAOW_ANDROID_KEYSTORE_PASS")
                keyAlias = System.getenv("SEAOW_ANDROID_KEY_ALIAS")?.takeIf { it.isNotBlank() } ?: "seaow-music"
                keyPassword = System.getenv("SEAOW_ANDROID_KEY_PASS")
                enableV1Signing = false
                enableV2Signing = true
                enableV3Signing = true
            }
        }
    }

    flavorDimensions += "distribution"
    productFlavors {
        create("direct") {
            dimension = "distribution"
            isDefault = true
            buildConfigField("String", "SEAOW_DISTRIBUTION", "\"direct\"")
        }
        create("store") {
            dimension = "distribution"
            buildConfigField("String", "SEAOW_DISTRIBUTION", "\"store\"")
        }
    }

    buildTypes {
        debug {
            isMinifyEnabled = false
        }
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            val envSigning = signingConfigs.findByName("releaseEnv")
            if (envSigning?.storeFile != null) {
                signingConfig = envSigning
            }
            proguardFiles(
                getDefaultProguardFile("proguard-android-optimize.txt"),
                "proguard.pro"
            )
        }
    }

    sourceSets {
        getByName("main") {
            java.srcDirs("src/main/kotlin", "src/tierb/kotlin", generatedUniffiKotlinDir)
            res.srcDirs("src/main/res", "src/tierb/res")
            jniLibs.srcDirs(generatedJniLibsDir, "src/main/jniLibs")
        }
        getByName("direct") {
            manifest.srcFile("src/direct/AndroidManifest.xml")
        }
        getByName("store") {
            manifest.srcFile("src/store/AndroidManifest.xml")
        }
        getByName("test") {
            java.srcDir("../tests")
        }
    }

    buildFeatures {
        compose = true
        buildConfig = true
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    kotlinOptions {
        jvmTarget = "17"
    }

    testOptions {
        unitTests.all {
            val workspaceTarget = File(projectDir, "../../../target")
            val libDirs = listOf(
                File(workspaceTarget, "debug"),
                File(workspaceTarget, "release")
            ).filter { it.isDirectory }.map { it.absolutePath }
            if (libDirs.isNotEmpty()) {
                it.systemProperty("jna.library.path", libDirs.joinToString(File.pathSeparator))
            }
        }
    }

    packaging {
        jniLibs {
            useLegacyPackaging = false
        }
        resources {
            excludes += "/META-INF/{AL2.0,LGPL2.1}"
        }
    }
}

val generateSeaowCoreUniffiKotlin by tasks.registering {
    group = "seaow"
    description = "Generates uniffi.seaowcore Kotlin bindings from compiled seaowcore cdylib via seaowcore_bindgen."
    val coreManifest = File(projectDir, "../../../core/Cargo.toml")
    val workspaceTarget = File(projectDir, "../../../target")
    outputs.dir(generatedUniffiKotlinDir)

    doLast {
        val outDir = generatedUniffiKotlinDir.get().asFile
        outDir.mkdirs()
        if (!coreManifest.isFile) return@doLast

        val candidateLibs = listOf(
            File(workspaceTarget, "aarch64-linux-android/release/libseaowcore.so"),
            File(workspaceTarget, "release/libseaowcore.so"),
            File(workspaceTarget, "release/seaowcore.dll"),
            File(workspaceTarget, "release/libseaowcore.dylib"),
            File(workspaceTarget, "debug/libseaowcore.so"),
            File(workspaceTarget, "debug/seaowcore.dll"),
            File(workspaceTarget, "debug/libseaowcore.dylib")
        )
        var builtLib = candidateLibs.firstOrNull { it.isFile }
        if (builtLib == null) {
            val buildProc = ProcessBuilder(
                "cargo",
                "build",
                "--manifest-path",
                coreManifest.absolutePath,
                "--lib"
            ).apply {
                directory(coreManifest.parentFile)
                inheritIO()
            }.start()
            val buildExit = buildProc.waitFor()
            check(buildExit == 0) { "cargo build -p seaowcore --lib failed with exit code $buildExit" }
            builtLib = candidateLibs.firstOrNull { it.isFile }
                ?: error("Unable to locate compiled seaowcore cdylib under ${workspaceTarget.absolutePath}")
        }

        val bindgenProc = ProcessBuilder(
            "cargo",
            "run",
            "--manifest-path",
            coreManifest.absolutePath,
            "--features",
            "bindgen",
            "--bin",
            "seaowcore_bindgen",
            "--",
            "generate",
            "--library",
            builtLib.absolutePath,
            "--language",
            "kotlin",
            "--no-format",
            "--out-dir",
            outDir.absolutePath
        ).apply {
            directory(coreManifest.parentFile)
            inheritIO()
        }.start()
        val bindgenExit = bindgenProc.waitFor()
        check(bindgenExit == 0) { "seaowcore_bindgen failed with exit code $bindgenExit" }
    }
}

val buildSeaowCoreJniLibs by tasks.registering {
    group = "seaow"
    description = "Cross-compiles Rust seaowcore cdylib for arm64-v8a and x86_64 with 16 KB page alignment."
    val coreManifest = File(projectDir, "../../../core/Cargo.toml")
    outputs.dir(generatedJniLibsDir)

    doLast {
        if (!coreManifest.isFile) return@doLast
        val targets = listOf(
            "aarch64-linux-android" to "arm64-v8a",
            "x86_64-linux-android" to "x86_64"
        )
        for ((rustTarget, abi) in targets) {
            val proc = ProcessBuilder(
                "cargo",
                "build",
                "--manifest-path",
                coreManifest.absolutePath,
                "--release",
                "--target",
                rustTarget
            ).apply {
                directory(coreManifest.parentFile)
                environment()["RUSTFLAGS"] = "-C link-arg=-Wl,-z,max-page-size=16384"
                inheritIO()
            }.start()
            val exitCode = proc.waitFor()
            check(exitCode == 0) { "cargo build for $rustTarget failed with exit code $exitCode" }
            val builtSo = File(projectDir, "../../../target/$rustTarget/release/libseaowcore.so")
            if (builtSo.isFile) {
                val destDir = generatedJniLibsDir.get().asFile.resolve(abi)
                destDir.mkdirs()
                builtSo.copyTo(destDir.resolve("libseaowcore.so"), overwrite = true)
            }
        }
    }
}

tasks.matching { it.name.startsWith("compile") && it.name.endsWith("Kotlin") }.configureEach {
    dependsOn(generateSeaowCoreUniffiKotlin)
}

dependencies {
    val composeBom = platform("androidx.compose:compose-bom:2024.12.01")
    implementation(composeBom)
    androidTestImplementation(composeBom)

    implementation("androidx.core:core-ktx:1.15.0")
    implementation("androidx.appcompat:appcompat:1.7.0")
    implementation("androidx.activity:activity-compose:1.9.3")
    implementation("androidx.lifecycle:lifecycle-runtime-ktx:2.8.7")
    implementation("androidx.lifecycle:lifecycle-runtime-compose:2.8.7")
    implementation("androidx.lifecycle:lifecycle-viewmodel-compose:2.8.7")
    implementation("androidx.webkit:webkit:1.12.1")

    // Jetpack Compose + Material 3 (Seaow Nocturne & Daylight tokens)
    implementation("androidx.compose.ui:ui")
    implementation("androidx.compose.ui:ui-graphics")
    implementation("androidx.compose.ui:ui-tooling-preview")
    implementation("androidx.compose.foundation:foundation")
    implementation("androidx.compose.material3:material3")
    debugImplementation("androidx.compose.ui:ui-tooling")

    // AndroidX Media3 (ExoPlayer, MediaSession, .seao v2 DataSource, UI)
    val media3Version = "1.5.1"
    implementation("androidx.media3:media3-exoplayer:$media3Version")
    implementation("androidx.media3:media3-session:$media3Version")
    implementation("androidx.media3:media3-ui:$media3Version")
    implementation("androidx.media3:media3-datasource:$media3Version")
    implementation("androidx.media3:media3-common:$media3Version")

    // JNA runtime for UniFFI libseaowcore.so bindings
    implementation("net.java.dev.jna:jna:5.14.0@aar")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.9.0")

    testImplementation("junit:junit:4.13.2")
    testImplementation("net.java.dev.jna:jna:5.14.0")
    testImplementation("org.jetbrains.kotlinx:kotlinx-coroutines-test:1.9.0")
}
