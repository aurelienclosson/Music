/*
 * Module Gradle build script for Seaow Music Unified Flutter Android Host (:app, com.seaow.music).
 *
 * Enforces Seaow platform and security invariants:
 * - compileSdk = 36, minSdk = 26, targetSdk = 35, NDK 27.2.12479018, Java/Kotlin 17.
 * - Preserves `direct` (self-hosted default) and `store` (Galaxy Store / Google Play) product
 *   flavors aligned with `src/direct/AndroidManifest.xml` and `src/store/AndroidManifest.xml`.
 * - Sources signing credentials strictly from environment variables outside the repository
 *   (falling back to debug signing only for unsigned local verification builds).
 * - Cross-compiles Rust `seaowcore` (`../../../../core/Cargo.toml`) with 16 KB ELF page alignment
 *   (`-C link-arg=-Wl,-z,max-page-size=16384`) containing BOTH C-ABI (`seaow_c_*`) AND UniFFI
 *   symbols in the same `libseaowcore.so`, plus generates `uniffi.seaowcore` Kotlin bindings.
 */
import java.io.File

plugins {
    id("com.android.application")
    // The Flutter Gradle Plugin must be applied after the Android and Kotlin Gradle plugins.
    id("dev.flutter.flutter-gradle-plugin")
}

fun resolveCargoExecutable(): String {
    val explicit = System.getenv("CARGO")?.trim()?.takeIf { it.isNotEmpty() && File(it).isFile }
    if (explicit != null) return explicit
    val candidates = listOf(
        "/opt/cargo/bin/cargo",
        "${System.getProperty("user.home")}/.cargo/bin/cargo"
    )
    return candidates.firstOrNull { File(it).isFile } ?: "cargo"
}

fun resolveCargoTargetDir(projectDir: File): File {
    val envTarget = System.getenv("CARGO_TARGET_DIR")?.trim()?.takeIf { it.isNotEmpty() }
    return if (envTarget != null) File(envTarget) else File(projectDir, "../../../../target").canonicalFile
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
    val pinned = File(sdkRoot, "ndk/27.2.12479018")
    if (pinned.isDirectory) return pinned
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

val configuredAbis: List<String> = (
    (findProperty("seaowAbis") as? String)
        ?: System.getenv("SEAOW_ANDROID_ABIS")
        ?: "arm64-v8a"
).split(",").map { it.trim() }.filter { it in setOf("arm64-v8a", "x86_64") }.ifEmpty { listOf("arm64-v8a") }

val generatedJniLibsDir: File = layout.buildDirectory.dir("generated/jniLibs").get().asFile
val generatedUniffiKotlinDir: File = layout.buildDirectory.dir("generated/source/uniffi/kotlin").get().asFile

android {
    namespace = "com.seaow.music"
    compileSdk = 36
    ndkVersion = "27.2.12479018"

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    defaultConfig {
        applicationId = "com.seaow.music"
        minSdk = 26
        targetSdk = 35
        versionCode = 2_041_000
        versionName = "2.4.10"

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
            // Keep R8 Full Mode disabled under AGP 9 + Flutter 3.50 + Media3 + JNA so
            // Flutter embedding, Coroutines ServiceLoader, Media3, and UniFFI stay intact.
            isMinifyEnabled = false
            isShrinkResources = false
            val envSigning = signingConfigs.findByName("releaseEnv")
            signingConfig = if (envSigning?.storeFile != null) {
                envSigning
            } else {
                signingConfigs.getByName("debug")
            }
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
    }

    buildFeatures {
        buildConfig = true
    }

    packaging {
        jniLibs {
            useLegacyPackaging = false
            excludes += listOf(
                "lib/armeabi-v7a/**",
                "lib/x86/**",
                "lib/x86_64/**"
            ).filterNot { pattern ->
                configuredAbis.any { abi -> pattern == "lib/$abi/**" }
            }
        }
        resources {
            excludes += "/META-INF/{AL2.0,LGPL2.1}"
        }
    }
}

kotlin {
    compilerOptions {
        jvmTarget = org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17
    }
}

flutter {
    source = "../.."
}

val buildSeaowCoreJniLibs by tasks.registering {
    group = "seaow"
    description = "Cross-compiles Rust seaowcore cdylib for configured ABIs with 16 KB ELF page alignment."
    val coreManifest = File(projectDir, "../../../../core/Cargo.toml").canonicalFile
    val coreSrcDir = File(coreManifest.parentFile, "src")
    inputs.file(coreManifest)
    inputs.dir(coreSrcDir)
    inputs.property("configuredAbis", configuredAbis.joinToString(","))
    outputs.dir(generatedJniLibsDir)

    doLast {
        check(coreManifest.isFile) { "Missing Rust core manifest at ${coreManifest.absolutePath}" }
        val cargoExe = resolveCargoExecutable()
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
                cargoExe,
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
            val destDir = generatedJniLibsDir.resolve(abi)
            destDir.mkdirs()
            builtSo.copyTo(destDir.resolve("libseaowcore.so"), overwrite = true)
        }
    }
}

val generateSeaowCoreUniffiKotlin by tasks.registering {
    group = "seaow"
    description = "Generates uniffi.seaowcore Kotlin bindings from an up-to-date unstripped seaowcore cdylib via seaowcore_bindgen."
    val coreManifest = File(projectDir, "../../../../core/Cargo.toml").canonicalFile
    val coreSrcDir = File(coreManifest.parentFile, "src")
    inputs.file(coreManifest)
    inputs.dir(coreSrcDir)
    outputs.dir(generatedUniffiKotlinDir)

    doLast {
        val outDir = generatedUniffiKotlinDir
        outDir.mkdirs()
        check(coreManifest.isFile) { "Missing Rust core manifest at ${coreManifest.absolutePath}" }

        val cargoExe = resolveCargoExecutable()
        val cargoTarget = resolveCargoTargetDir(projectDir)
        val workspaceTarget = File(projectDir, "../../../../target").canonicalFile

        // Always run incremental `cargo build --lib` (unstripped debug profile) so UniFFI
        // metadata symbols and API checksums match the exact current `core/src/` tree.
        val buildProc = ProcessBuilder(
            cargoExe,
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
            cargoExe,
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
        val generatedFile = File(outDir, "uniffi/seaowcore/seaowcore.kt")
        check(generatedFile.isFile) {
            "seaowcore_bindgen produced no Kotlin bindings at ${generatedFile.absolutePath} (library=${builtLib.absolutePath})"
        }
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
    implementation("androidx.core:core-ktx:1.15.0")
    implementation("androidx.appcompat:appcompat:1.7.0")
    implementation("androidx.lifecycle:lifecycle-runtime-ktx:2.8.7")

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
}
