[CmdletBinding()]
param(
    [string]$OutputDirectory = (Join-Path ([IO.Path]::GetTempPath()) 'SeaowMusic-native-update-tests'),
    [switch]$CheckAndroidApi
)

$ErrorActionPreference = 'Stop'
$androidRoot = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
$cacheRoot = Join-Path $env:USERPROFILE '.gradle/caches/modules-2/files-2.1'
$java = if ($env:JAVA_HOME -and (Test-Path (Join-Path $env:JAVA_HOME 'bin/java.exe'))) {
    Join-Path $env:JAVA_HOME 'bin/java.exe'
} elseif (Get-Command java.exe -ErrorAction SilentlyContinue) {
    (Get-Command java.exe).Source
} else {
    Join-Path $env:USERPROFILE '.jdks/jdk-21/bin/java.exe'
}
if (!(Test-Path -LiteralPath $java)) { throw 'A Java JDK is required.' }

function Get-CachedJar([string]$RelativePath) {
    $jar = Get-ChildItem (Join-Path $cacheRoot $RelativePath) -Recurse -Filter '*.jar' -ErrorAction SilentlyContinue |
        Select-Object -First 1 -ExpandProperty FullName
    if (!$jar) { throw "Missing cached Kotlin dependency: $RelativePath. Initialize Android build dependencies first." }
    return $jar
}

# This is the Kotlin compiler already cached by this project's Android toolchain.
$stdlib = Get-CachedJar 'org.jetbrains.kotlin/kotlin-stdlib/1.9.25'
$compiler = @(
    (Get-CachedJar 'org.jetbrains.kotlin/kotlin-compiler-embeddable/1.9.25'),
    $stdlib,
    (Get-CachedJar 'org.jetbrains.kotlin/kotlin-script-runtime/1.9.25'),
    (Get-CachedJar 'org.jetbrains.kotlin/kotlin-reflect/1.6.10'),
    (Get-CachedJar 'org.jetbrains.intellij.deps/trove4j'),
    (Get-CachedJar 'org.jetbrains/annotations/13.0')
) -join [IO.Path]::PathSeparator
New-Item -ItemType Directory -Path $OutputDirectory -Force | Out-Null
$junit = Join-Path $OutputDirectory 'junit-4.13.2.jar'
$hamcrest = Join-Path $OutputDirectory 'hamcrest-core-1.3.jar'
if (!(Test-Path -LiteralPath $junit)) {
    Invoke-WebRequest -UseBasicParsing -Uri 'https://repo.maven.apache.org/maven2/junit/junit/4.13.2/junit-4.13.2.jar' -OutFile $junit
}
if (!(Test-Path -LiteralPath $hamcrest)) {
    Invoke-WebRequest -UseBasicParsing -Uri 'https://repo.maven.apache.org/maven2/org/hamcrest/hamcrest-core/1.3/hamcrest-core-1.3.jar' -OutFile $hamcrest
}
$sourceRoot = Join-Path $androidRoot 'app/src/main/kotlin/com/seaow/music'
$classes = Join-Path $OutputDirectory 'policy-classes'
& $java -cp $compiler org.jetbrains.kotlin.cli.jvm.K2JVMCompiler -no-stdlib -no-reflect -classpath "$stdlib;$junit" -d $classes `
    (Join-Path $sourceRoot 'AndroidUpdatePolicy.kt') (Join-Path $PSScriptRoot 'AndroidUpdatePolicyTest.kt') `
    (Join-Path $sourceRoot 'AndroidSecurityPolicy.kt') (Join-Path $PSScriptRoot 'AndroidSecurityPolicyTest.kt') `
    (Join-Path $sourceRoot 'AndroidAuthPolicy.kt') (Join-Path $PSScriptRoot 'AndroidAuthPolicyTest.kt') `
    (Join-Path $sourceRoot 'AndroidArtworkPolicy.kt') (Join-Path $PSScriptRoot 'AndroidArtworkPolicyTest.kt') `
    (Join-Path $sourceRoot 'AndroidStoragePaths.kt') (Join-Path $PSScriptRoot 'AndroidStoragePathsTest.kt') `
    (Join-Path $sourceRoot 'AndroidDistributionPolicy.kt') (Join-Path $PSScriptRoot 'AndroidDistributionPolicyTest.kt') `
    (Join-Path $sourceRoot 'AndroidMediaPolicy.kt') (Join-Path $PSScriptRoot 'AndroidMediaPolicyTest.kt') `
    (Join-Path $sourceRoot 'theme/SeaowColors.kt') (Join-Path $sourceRoot 'theme/SeaowTypography.kt') (Join-Path $PSScriptRoot 'SeaowThemeTokensTest.kt') `
    (Join-Path $sourceRoot 'bridge/SeaowCoreBridge.kt') (Join-Path $sourceRoot 'bridge/SeaowCoreUniffiMapper.kt') (Join-Path $sourceRoot 'bridge/SeaowCoreJvmFallback.kt') (Join-Path $sourceRoot 'bridge/SeaowCoreSeaoJvmCrypto.kt') (Join-Path $sourceRoot 'bridge/SeaowCoreConnectJvmJson.kt') (Join-Path $sourceRoot 'bridge/SeaowCoreJsonSupport.kt') (Join-Path $sourceRoot 'bridge/SeaowRuntimeModels.kt') (Join-Path $sourceRoot 'bridge/SeaowRuntimeJson.kt') (Join-Path $sourceRoot 'bridge/SeaowRuntimeGateway.kt') (Join-Path $PSScriptRoot 'SeaowCoreBridgeTest.kt') (Join-Path $PSScriptRoot 'SeaowRuntimeJsonTest.kt') `
    (Join-Path $sourceRoot 'media/SeaowNativePlayerState.kt') (Join-Path $PSScriptRoot 'SeaowNativePlayerStateTest.kt')
if ($LASTEXITCODE -ne 0) { throw 'Kotlin policy and Tier B domain compilation failed.' }
& $java -cp "$classes;$stdlib;$junit;$hamcrest" org.junit.runner.JUnitCore `
    com.seaow.music.AndroidUpdatePolicyTest `
    com.seaow.music.AndroidSecurityPolicyTest `
    com.seaow.music.AndroidAuthPolicyTest `
    com.seaow.music.AndroidArtworkPolicyTest `
    com.seaow.music.AndroidStoragePathsTest `
    com.seaow.music.AndroidDistributionPolicyTest `
    com.seaow.music.AndroidMediaPolicyTest `
    com.seaow.music.theme.SeaowThemeTokensTest `
    com.seaow.music.bridge.SeaowCoreBridgeTest `
    com.seaow.music.bridge.SeaowRuntimeJsonTest `
    com.seaow.music.media.SeaowNativePlayerStateTest
if ($LASTEXITCODE -ne 0) { throw 'Native Android policy and Tier B domain tests failed.' }

if ($CheckAndroidApi) {
    $sdkRoot = if ($env:ANDROID_HOME) { $env:ANDROID_HOME } elseif ($env:ANDROID_SDK_ROOT) { $env:ANDROID_SDK_ROOT } else { Join-Path $env:LOCALAPPDATA 'Android/Sdk' }
    $android = Join-Path $sdkRoot 'platforms/android-36/android.jar'
    if (!(Test-Path -LiteralPath $android)) { throw 'Android SDK platform 36 is required for the API compilation check.' }
    $stub = Join-Path $OutputDirectory 'MainActivity.kt'
    [IO.File]::WriteAllText($stub, @'
package com.seaow.music
import android.app.Activity
object R { object drawable { const val ic_stat_seaow: Int = 0 } }
class MainActivity : Activity() { companion object { fun dispatchAndroidUpdate(payload: String) { payload.length } } }
'@, [Text.UTF8Encoding]::new($false))
    & $java -cp $compiler org.jetbrains.kotlin.cli.jvm.K2JVMCompiler -no-stdlib -no-reflect -classpath "$stdlib;$android" -d (Join-Path $OutputDirectory 'android-api-classes') `
        $stub (Join-Path $sourceRoot 'AndroidUpdatePolicy.kt') (Join-Path $sourceRoot 'AndroidUpdateController.kt') (Join-Path $sourceRoot 'AndroidUpdateReceiver.kt') `
        (Join-Path $sourceRoot 'AndroidSecurityPolicy.kt') (Join-Path $sourceRoot 'AndroidAuthPolicy.kt') (Join-Path $sourceRoot 'AndroidArtworkPolicy.kt') `
        (Join-Path $sourceRoot 'AndroidStoragePaths.kt') (Join-Path $sourceRoot 'AndroidDistributionPolicy.kt') `
        (Join-Path $sourceRoot 'AndroidMediaPolicy.kt') `
        (Join-Path $sourceRoot 'theme/SeaowColors.kt') (Join-Path $sourceRoot 'theme/SeaowTypography.kt') `
        (Join-Path $sourceRoot 'bridge/SeaowCoreBridge.kt') (Join-Path $sourceRoot 'bridge/SeaowCoreUniffiMapper.kt') (Join-Path $sourceRoot 'bridge/SeaowCoreJvmFallback.kt') (Join-Path $sourceRoot 'bridge/SeaowCoreSeaoJvmCrypto.kt') (Join-Path $sourceRoot 'bridge/SeaowCoreConnectJvmJson.kt') (Join-Path $sourceRoot 'bridge/SeaowCoreJsonSupport.kt') `
        (Join-Path $sourceRoot 'media/SeaowNativePlayerState.kt')
    if ($LASTEXITCODE -ne 0) { throw 'Native updater and Tier B Android API compilation failed.' }
    Write-Output 'Android API compilation passed (updater controller/receiver, distribution, storage, security policies, and Tier B theme/bridge/media domain models with Activity stub, no APK built).'
}
