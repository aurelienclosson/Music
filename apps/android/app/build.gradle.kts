/*
 * Module Gradle build script for Seaow Music Pure Native Android (:app, com.seaow.music).
 *
 * Enforces Seaow platform and security invariants:
 * - compileSdk = 36, minSdk = 26, targetSdk = 35, Kotlin + Jetpack Compose (Material 3) + Media3 + Coil 3 + JNA.
 * - Zero Tauri and zero androidx.webkit dependencies (ephemeral auth uses framework android.webkit.WebView only).
 * - Preserves `direct` (self-hosted default) and `store` (Samsung Galaxy Store / Google Play) product
 *   flavors aligned with `src/direct/AndroidManifest.xml` and `src/store/AndroidManifest.xml`.
 * - Sources signing credentials strictly from environment variables outside the repository.
 * - Generates `uniffi.seaowcore` Kotlin bindings (`generateSeaowCoreUniffiKotlin`) via `seaowcore_bindgen`
 *   and stages `libseaowcore.so` (`arm64-v8a` default; optional `x86_64`) with 16 KB ELF page alignment.
 */
import java.io.File

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("org.jetbrains.kotlin.plugin.compose")
}

data class SeaowAndroidVersion(val versionName: String, val versionCode: Int)

fun resolveSeaowAndroidVersion(projectDir: File): SeaowAndroidVersion {
    val candidates = listOf(
        File(projectDir, "../version.json"),
        File(projectDir, "../../desktop/shell/tauri.android.conf.json")
    )
    val confFile = candidates.firstOrNull { it.isFile }
        ?: return SeaowAndroidVersion("2.4.10", 2_041_000)
    val raw = confFile.readText(Charsets.UTF_8)
    val versionMatch = Regex(""""version"\s*:\s*"([^"]+)"""").find(raw)
    val codeMatch = Regex(""""versionCode"\s*:\s*(\d+)""").find(raw)
    val vName = versionMatch?.groupValues?.getOrNull(1)?.takeIf { it.isNotBlank() } ?: "2.4.10"
    val vCode = codeMatch?.groupValues?.getOrNull(1)?.toIntOrNull() ?: 2_041_000
    return SeaowAndroidVersion(vName, vCode)
}

fun resolveCargoTargetDir(projectDir: File): File {
    val envTarget = System.getenv("CARGO_TARGET_DIR")?.trim()?.takeIf { it.isNotEmpty() }
    return if (envTarget != null) File(envTarget) else File(projectDir, "../../../target")
}

fun resolveAndroidNdkDir(): File? {
    val explicit = listOf(
        System.getenv("NDK_HOME"),
        System.getenv("ANDROID_NDK_HOME"),
        System.getenv("ANDROID_NDK_ROOT")
    ).firstOrNull { !it.isNullOrBlank() && File(it).isDirectory }
    if (explicit != null) return File(explicit)
    val sdkRoot = listOf(
        System.getenv("ANDROID_HOME"),
        System.getenv("ANDROID_SDK_ROOT"),
        "/opt/android-sdk"
    ).firstOrNull { !it.isNullOrBlank() && File(it, "ndk").isDirectory } ?: return null
    return File(sdkRoot, "ndk").listFiles()
        ?.filter { it.isDirectory }
        ?.maxByOrNull { it.name }
}

fun resolveLibclangPath(): String? {
    val explicit = System.getenv("LIBCLANG_PATH")?.trim()?.takeIf { it.isNotEmpty() && File(it).exists() }
    if (explicit != null) return explicit
    val candidates = listOf(
        "/usr/lib/llvm-18/lib",
        "/usr/lib/llvm-17/lib",
        "/usr/lib/llvm-16/lib",
        "/usr/lib/x86_64-linux-gnu"
    )
    return candidates.firstOrNull { File(it).isDirectory }
}

val seaowVersion = resolveSeaowAndroidVersion(projectDir)
val configuredAbis: List<String> = (
    (findProperty("seaowAbis") as? String)
        ?: System.getenv("SEAOW_ANDROID_ABIS")
        ?: "arm64-v8a"
).split(",").map { it.trim() }.filter { it in setOf("arm64-v8a", "x86_64") }.ifEmpty { listOf("arm64-v8a") }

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
            abiFilters += configuredAbis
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

    flavorDimensions += listOf("distribution", "channel")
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
        create("prod") {
            dimension = "channel"
            isDefault = true
            applicationIdSuffix = ""
            buildConfigField("String", "SEAOW_CHANNEL", "\"release\"")
        }
        create("beta") {
            dimension = "channel"
            applicationIdSuffix = ".beta"
            buildConfigField("String", "SEAOW_CHANNEL", "\"beta\"")
        }
        create("nightly") {
            dimension = "channel"
            applicationIdSuffix = ".nightly"
            buildConfigField("String", "SEAOW_CHANNEL", "\"nightly\"")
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
            java.srcDirs("src/main/kotlin", generatedUniffiKotlinDir)
            res.srcDirs("src/main/res")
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
            val cargoTarget = resolveCargoTargetDir(projectDir)
            val fallbackTarget = File(projectDir, "../../../target")
            val libDirs = listOf(
                File(cargoTarget, "debug"),
                File(cargoTarget, "release"),
                File(fallbackTarget, "debug"),
                File(fallbackTarget, "release")
            ).filter { it.isDirectory }.map { it.absolutePath }.distinct()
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

val buildSeaowCoreJniLibs by tasks.registering {
    group = "seaow"
    description = "Cross-compiles Rust seaowcore cdylib for configured ABIs with 16 KB ELF page alignment."
    val coreManifest = File(projectDir, "../../../core/Cargo.toml")
    outputs.dir(generatedJniLibsDir)

    doLast {
        if (!coreManifest.isFile) return@doLast
        val cargoTarget = resolveCargoTargetDir(projectDir)
        val ndkDir = resolveAndroidNdkDir()
            ?: error("Android NDK not found. Set NDK_HOME or ANDROID_NDK_HOME.")
        val hostTag = when {
            System.getProperty("os.name").lowercase().contains("mac") -> "darwin-x86_64"
            System.getProperty("os.name").lowercase().contains("win") -> "windows-x86_64"
            else -> "linux-x86_64"
        }
        val toolchain = File(ndkDir, "toolchains/llvm/prebuilt/$hostTag")
        val binDir = File(toolchain, "bin")
        val sysroot = File(toolchain, "sysroot")
        val libclang = resolveLibclangPath()

        val abiToTriple = mapOf(
            "arm64-v8a" to "aarch64-linux-android",
            "x86_64" to "x86_64-linux-android"
        )
        for (abi in configuredAbis) {
            val rustTarget = abiToTriple[abi] ?: continue
            val envTargetKey = rustTarget.replace('-', '_')
            val envTargetUpper = envTargetKey.uppercase()
            val clang = File(binDir, "${rustTarget}26-clang").absolutePath
            val clangxx = File(binDir, "${rustTarget}26-clang++").absolutePath
            val llvmAr = File(binDir, "llvm-ar").absolutePath

            val proc = ProcessBuilder(
                "cargo",
                "build",
                "--manifest-path",
                coreManifest.absolutePath,
                "--lib",
                "--release",
                "--target",
                rustTarget
            ).apply {
                directory(coreManifest.parentFile)
                val env = environment()
                env["CARGO_TARGET_DIR"] = cargoTarget.absolutePath
                env["NDK_HOME"] = ndkDir.absolutePath
                env["CC_$envTargetKey"] = clang
                env["CXX_$envTargetKey"] = clangxx
                env["AR_$envTargetKey"] = llvmAr
                env["CARGO_TARGET_${envTargetUpper}_LINKER"] = clang
                if (libclang != null) {
                    env["LIBCLANG_PATH"] = libclang
                }
                env["BINDGEN_EXTRA_CLANG_ARGS"] = "--target=${rustTarget}26 --sysroot=${sysroot.absolutePath}"
                env["RUSTFLAGS"] = "-C link-arg=-Wl,-z,max-page-size=16384"
                inheritIO()
            }.start()
            val exitCode = proc.waitFor()
            check(exitCode == 0) { "cargo build for $rustTarget failed with exit code $exitCode" }

            val builtSo = File(cargoTarget, "$rustTarget/release/libseaowcore.so")
            check(builtSo.isFile) { "Missing built libseaowcore.so at ${builtSo.absolutePath}" }
            val destDir = generatedJniLibsDir.get().asFile.resolve(abi)
            destDir.mkdirs()
            builtSo.copyTo(destDir.resolve("libseaowcore.so"), overwrite = true)
        }
    }
}

val generateSeaowCoreUniffiKotlin by tasks.registering {
    group = "seaow"
    description = "Generates uniffi.seaowcore Kotlin bindings from an up-to-date unstripped seaowcore cdylib via seaowcore_bindgen."
    val coreManifest = File(projectDir, "../../../core/Cargo.toml")
    val coreSrcDir = File(coreManifest.parentFile, "src")
    inputs.file(coreManifest)
    inputs.dir(coreSrcDir)
    outputs.dir(generatedUniffiKotlinDir)

    doLast {
        val outDir = generatedUniffiKotlinDir.get().asFile
        outDir.mkdirs()
        if (!coreManifest.isFile) return@doLast

        val cargoTarget = resolveCargoTargetDir(projectDir)
        val workspaceTarget = File(projectDir, "../../../target")

        val buildProc = ProcessBuilder(
            "cargo",
            "build",
            "--manifest-path",
            coreManifest.absolutePath,
            "--lib"
        ).apply {
            directory(coreManifest.parentFile)
            val env = environment()
            env["CARGO_TARGET_DIR"] = cargoTarget.absolutePath
            env.remove("RUSTFLAGS")
            env.remove("BINDGEN_EXTRA_CLANG_ARGS")
            inheritIO()
        }.start()
        val buildExit = buildProc.waitFor()
        check(buildExit == 0) { "cargo build -p seaowcore --lib failed with exit code $buildExit" }

        val candidateLibs = listOf(
            File(cargoTarget, "debug/libseaowcore.so"),
            File(workspaceTarget, "debug/libseaowcore.so"),
            File(cargoTarget, "debug/libseaowcore.dylib"),
            File(workspaceTarget, "debug/libseaowcore.dylib"),
            File(cargoTarget, "debug/seaowcore.dll"),
            File(workspaceTarget, "debug/seaowcore.dll")
        )
        val builtLib = candidateLibs.firstOrNull { it.isFile }
            ?: error("Unable to locate fresh unstripped seaowcore cdylib under ${cargoTarget.absolutePath}")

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
            val env = environment()
            env["CARGO_TARGET_DIR"] = cargoTarget.absolutePath
            env.remove("RUSTFLAGS")
            env.remove("BINDGEN_EXTRA_CLANG_ARGS")
            inheritIO()
        }.start()
        val bindgenExit = bindgenProc.waitFor()
        check(bindgenExit == 0) { "seaowcore_bindgen failed with exit code $bindgenExit" }
    }
}

tasks.matching { it.name.startsWith("compile") && it.name.endsWith("Kotlin") }.configureEach {
    dependsOn(generateSeaowCoreUniffiKotlin)
}

if (!project.hasProperty("skipJniBuild")) {
    tasks.matching { it.name.startsWith("merge") && it.name.endsWith("JniLibFolders") }.configureEach {
        dependsOn(buildSeaowCoreJniLibs)
    }
}

dependencies {
    val composeBom = platform("androidx.compose:compose-bom:2025.12.01")
    implementation(composeBom)
    androidTestImplementation(composeBom)

    implementation("androidx.core:core-ktx:1.15.0")
    implementation("androidx.appcompat:appcompat:1.7.0")
    implementation("androidx.activity:activity-compose:1.9.3")
    implementation("androidx.lifecycle:lifecycle-runtime-ktx:2.8.7")
    implementation("androidx.lifecycle:lifecycle-runtime-compose:2.8.7")
    implementation("androidx.lifecycle:lifecycle-viewmodel-compose:2.8.7")
    implementation("androidx.palette:palette-ktx:1.0.0")

    // Coil 3 GPU artwork loader (HTTPS + RAM-only .seao v2 encrypted cover fetcher)
    implementation("io.coil-kt.coil3:coil-compose:3.1.0")
    implementation("io.coil-kt.coil3:coil-network-okhttp:3.1.0")

    // Jetpack Compose + Material 3 Expressive 1.4.0 (Espresso Dark & Crema Light tokens)
    implementation("androidx.compose.ui:ui")
    implementation("androidx.compose.ui:ui-graphics")
    implementation("androidx.compose.ui:ui-tooling-preview")
    implementation("androidx.compose.foundation:foundation")
    implementation("androidx.compose.material3:material3")
    debugImplementation("androidx.compose.ui:ui-tooling")

    // AndroidX Media3 (ExoPlayer, MediaLibraryService, MediaSession, .seao v2 DataSource, Video PlayerView)
    val media3Version = "1.5.1"
    implementation("androidx.media3:media3-exoplayer:$media3Version")
    implementation("androidx.media3:media3-session:$media3Version")
    implementation("androidx.media3:media3-ui:$media3Version")
    implementation("androidx.media3:media3-datasource:$media3Version")
    implementation("androidx.media3:media3-common:$media3Version")

    // JNA runtime for UniFFI libseaowcore.so bindings + Kotlin coroutines
    implementation("net.java.dev.jna:jna:5.14.0@aar")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.9.0")

    testImplementation("junit:junit:4.13.2")
    testImplementation("net.java.dev.jna:jna:5.14.0")
    testImplementation("org.jetbrains.kotlinx:kotlinx-coroutines-test:1.9.0")
}
