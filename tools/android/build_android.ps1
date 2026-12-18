# Builds the Seaow Music Android app (AAB / APK) via Tauri Mobile.
#
# Flavors:
#   direct  (Default) Direct signed APK build with in-app PackageInstaller + signed Minisign OTA UI updates
#           (Google Play and Samsung Galaxy Store reject unofficial direct YouTube Music clients)
#   store   Opt-in store-compliant build omitting REQUEST_INSTALL_PACKAGES / UPDATE_PACKAGES_WITHOUT_USER_ACTION
#
# Usage:
#   powershell -ExecutionPolicy Bypass -File tools/android/build_android.ps1 -ApkOnly
#   powershell -ExecutionPolicy Bypass -File tools/android/build_android.ps1 -Distribution store
param(
    [ValidateSet('store', 'direct')][string]$Distribution = 'direct',
    [switch]$ApkOnly,
    [switch]$InitOnly,
    [switch]$SkipRust,
    [switch]$NoDeploy
)

$ErrorActionPreference = 'Stop'
$Distribution = $Distribution.ToLowerInvariant()

function Find-AndroidRustLibrary {
    param([string[]]$Candidates, [datetime]$BuiltAfterUtc = [datetime]::MinValue)
    $Candidates | ForEach-Object {
        if (Test-Path -LiteralPath $_ -PathType Leaf) { Get-Item -LiteralPath $_ }
    } | Where-Object { $_.Length -gt 0 -and $_.LastWriteTimeUtc -ge $BuiltAfterUtc } |
        Sort-Object LastWriteTimeUtc -Descending | Select-Object -First 1
}

function Get-AndroidAppVersion {
    param([string]$BaseConfig, [string]$AndroidConfig)
    $base = $BaseConfig | ConvertFrom-Json
    $android = $AndroidConfig | ConvertFrom-Json
    $version = if ($android.version) { [string]$android.version } else { [string]$base.version }
    if ($version -notmatch '^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?$') {
        throw "Invalid Android build version: $version"
    }
    $version
}

function Get-AndroidBuildOverlayJson {
    param([string]$AndroidConfig, [string]$UiDirectory)
    $overlay = $AndroidConfig | ConvertFrom-Json
    if (-not $overlay.build) { $overlay | Add-Member -NotePropertyName build -NotePropertyValue ([pscustomobject]@{}) }
    $hook = [pscustomobject]@{ script = 'pnpm build'; cwd = [IO.Path]::GetFullPath($UiDirectory) }
    $overlay.build | Add-Member -NotePropertyName beforeBuildCommand -NotePropertyValue $hook -Force
    $overlay | ConvertTo-Json -Depth 32
}

function Get-AndroidReleaseApk {
    param([string]$GenAndroid, [string]$AppVersion, [int]$VersionCode)
    $releaseDir = Join-Path $GenAndroid 'app\build\outputs\apk\arm64\release'
    $metadataPath = Join-Path $releaseDir 'output-metadata.json'
    if (-not (Test-Path -LiteralPath $metadataPath -PathType Leaf)) {
        throw "Missing arm64 release APK metadata: $metadataPath"
    }
    $metadata = Get-Content -LiteralPath $metadataPath -Raw | ConvertFrom-Json
    if ($metadata.variantName -ne 'arm64Release' -or $metadata.applicationId -ne 'com.seaow.music' -or @($metadata.elements).Count -ne 1) {
        throw 'APK metadata does not identify a single Seaow Music arm64Release artifact.'
    }
    $element = @($metadata.elements)[0]
    $fileName = [string]$element.outputFile
    if ($element.versionName -ne $AppVersion -or $element.versionCode -ne $VersionCode -or
        [string]::IsNullOrWhiteSpace($fileName) -or [System.IO.Path]::GetFileName($fileName) -ne $fileName -or
        [System.IO.Path]::GetExtension($fileName) -ne '.apk') {
        throw 'APK metadata has the wrong version or an invalid output filename.'
    }
    $apkPath = Join-Path $releaseDir $fileName
    if (-not (Test-Path -LiteralPath $apkPath -PathType Leaf) -or (Get-Item -LiteralPath $apkPath).Length -eq 0) {
        throw "Arm64 release APK was not produced: $apkPath"
    }
    Get-Item -LiteralPath $apkPath
}

$root = (Get-Item $PSScriptRoot).Parent.Parent.FullName
Set-Location $root

$rustupCargoBin = Join-Path $env:USERPROFILE '.cargo\bin'
if (Test-Path $rustupCargoBin) {
    $env:PATH = "$rustupCargoBin;$env:PATH"
}

$jdk21 = Join-Path $env:USERPROFILE '.jdks\jdk-21'
if (Test-Path (Join-Path $jdk21 'bin\java.exe')) {
    $env:JAVA_HOME = $jdk21
    $env:PATH = "$(Join-Path $jdk21 'bin');$env:PATH"
} elseif (-not $env:JAVA_HOME) {
    $jbr = 'C:\Program Files\Android\Android Studio\jbr'
    if (Test-Path $jbr) {
        $env:JAVA_HOME = $jbr
        $env:PATH = "$(Join-Path $jbr 'bin');$env:PATH"
    }
}

if (-not $env:ANDROID_HOME -and -not $env:ANDROID_SDK_ROOT) {
    $defaultSdk = Join-Path $env:LOCALAPPDATA 'Android\Sdk'
    if (Test-Path $defaultSdk) {
        $env:ANDROID_HOME = $defaultSdk
        $env:ANDROID_SDK_ROOT = $defaultSdk
    } else {
        Write-Warning "ANDROID_HOME is not set and $defaultSdk was not found. Ensure the Android SDK + NDK are installed."
    }
}

if ($env:ANDROID_HOME -and -not $env:NDK_HOME) {
    $ndkRoot = Join-Path $env:ANDROID_HOME 'ndk'
    if (Test-Path $ndkRoot) {
        $latestNdk = Get-ChildItem $ndkRoot -Directory | Sort-Object Name -Descending | Select-Object -First 1
        if ($latestNdk) {
            $env:NDK_HOME = $latestNdk.FullName
        }
    }
}

# Ensure 16 KB page alignment for Android 15+ compatibility
$env:RUSTFLAGS = "-C link-arg=-Wl,-z,max-page-size=16384"
$env:CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS = "-C link-arg=-Wl,-z,max-page-size=16384"
$env:CARGO_TARGET_X86_64_LINUX_ANDROID_RUSTFLAGS = "-C link-arg=-Wl,-z,max-page-size=16384"

$shellRoot = Join-Path $root 'apps\desktop\shell'
$tauriConfPath = Join-Path $shellRoot 'tauri.conf.json'
$androidTauriConfPath = Join-Path $shellRoot 'tauri.android.conf.json'
$originalTauriConf = [System.IO.File]::ReadAllText($tauriConfPath, [System.Text.Encoding]::UTF8)
$androidTauriConf = [System.IO.File]::ReadAllText($androidTauriConfPath, [System.Text.Encoding]::UTF8)
$alignedApk = $null
$signedApk = $null
$buildOverlayPath = $null

try {
    $genAndroid = Join-Path $shellRoot 'gen\android'
    if (-not (Test-Path $genAndroid)) {
        Write-Host "Initializing Tauri Android project in apps/desktop/shell/gen/android ..." -ForegroundColor Cyan
        Push-Location $shellRoot
        try {
            cmd /c "tauri.cmd android init --ci --config `"$androidTauriConfPath`" < NUL"
            $initExit = $LASTEXITCODE
        } finally {
            Pop-Location
        }
        if ($initExit -ne 0) {
            throw "tauri android init failed (exit code $initExit)."
        }
    }

    # Overlay Seaow Music's base Android Manifest + flavor overlay (store vs direct)
    $manifestSrc = Join-Path $root 'apps\android\app\src\main\AndroidManifest.xml'
    $manifestDst = Join-Path $genAndroid 'app\src\main\AndroidManifest.xml'
    if ((Test-Path $manifestSrc) -and (Test-Path (Split-Path $manifestDst -Parent))) {
        Copy-Item -Path $manifestSrc -Destination $manifestDst -Force
        Write-Host "Applied custom AndroidManifest.xml (foregroundServiceType=mediaPlayback)" -ForegroundColor Green
    }

    $flavorManifestSrc = Join-Path $root "apps\android\app\src\$Distribution\AndroidManifest.xml"
    $flavorManifestDstDir = Join-Path $genAndroid 'app\src\release'
    if (Test-Path $flavorManifestSrc) {
        New-Item -ItemType Directory -Path $flavorManifestDstDir -Force | Out-Null
        Copy-Item -Path $flavorManifestSrc -Destination (Join-Path $flavorManifestDstDir 'AndroidManifest.xml') -Force
        Write-Host "Applied Android distribution flavor manifest: $Distribution" -ForegroundColor Green
    }

    $kotlinSrcDir = Join-Path $root 'apps\android\app\src\main\kotlin\com\seaow\music'
    $kotlinDstDir = Join-Path $genAndroid 'app\src\main\java\com\seaow\music'
    if (Test-Path $kotlinSrcDir) {
        New-Item -ItemType Directory -Path $kotlinDstDir -Force | Out-Null
        Copy-Item -Path (Join-Path $kotlinSrcDir '*.kt') -Destination $kotlinDstDir -Force
        Write-Host "Applied MainActivity.kt & SeaowMediaService.kt into Android project" -ForegroundColor Green
    }

    # Overlay custom Android launcher icons (safe-zone adaptive icons) and resources
    $resDir = Join-Path $genAndroid 'app\src\main\res'
    $customResSrc = Join-Path $root 'apps\android\app\src\main\res'
    if ((Test-Path $customResSrc) -and (Test-Path $resDir)) {
        Copy-Item -Path (Join-Path $customResSrc '*') -Destination $resDir -Recurse -Force
        Write-Host "Applied custom Android adaptive launcher icons & resources" -ForegroundColor Green
    }

    # Replace default purple status bar in generated Android themes.xml / colors.xml with Seaow Nocturne (#07070B)
    if (Test-Path $resDir) {
        Get-ChildItem -Path $resDir -Recurse -Include 'themes.xml', 'colors.xml' | ForEach-Object {
            $xml = [System.IO.File]::ReadAllText($_.FullName, [System.Text.Encoding]::UTF8)
            $xml = $xml -replace '#3700B3', '#07070B' -replace '#6200EE', '#07070B' -replace '#BB86FC', '#07070B'
            [System.IO.File]::WriteAllText($_.FullName, $xml, (New-Object System.Text.UTF8Encoding($false)))
        }
    }

    $appVer = Get-AndroidAppVersion -BaseConfig $originalTauriConf -AndroidConfig $androidTauriConf
    $verCode = 1000000
    if ($appVer -match '^(\d+)\.(\d+)\.(\d+)') {
        $verCode = ([int]$Matches[1] * 1000000) + ([int]$Matches[2] * 1000) + ([int]$Matches[3])
    }
    $tauriPropsPath = Join-Path $genAndroid 'app\tauri.properties'
    if (Test-Path (Split-Path $tauriPropsPath -Parent)) {
        $propsContent = "// THIS IS AN AUTOGENERATED FILE. DO NOT EDIT THIS FILE DIRECTLY.`ntauri.android.versionName=$appVer`ntauri.android.versionCode=$verCode`n"
        [System.IO.File]::WriteAllText($tauriPropsPath, $propsContent, (New-Object System.Text.UTF8Encoding($false)))
    }

    # Fix Tauri 2 Windows npm-global wrapper quirk where generated BuildTask.kt invokes `node tauri ...`
    $buildTaskPath = Join-Path $genAndroid 'buildSrc\src\main\java\com\seaow\music\kotlin\BuildTask.kt'
    if (Test-Path -LiteralPath $buildTaskPath -PathType Leaf) {
        $bt = [System.IO.File]::ReadAllText($buildTaskPath, [System.Text.Encoding]::UTF8)
        if ($bt.Contains('val executable = """node""";') -and $bt.Contains('listOf("tauri", "android", "android-studio-script")')) {
            $bt = $bt.Replace('val executable = """node""";', 'val executable = """tauri""";')
            $bt = $bt.Replace('listOf("tauri", "android", "android-studio-script")', 'listOf("android", "android-studio-script")')
            [System.IO.File]::WriteAllText($buildTaskPath, $bt, (New-Object System.Text.UTF8Encoding($false)))
            Write-Host "Patched generated BuildTask.kt (node -> tauri CLI)" -ForegroundColor Green
        }
    }

    if ($InitOnly) {
        Write-Host "Android project initialized and patched ($Distribution)." -ForegroundColor Cyan
        exit 0
    }

    $buildOverlayPath = Join-Path ([IO.Path]::GetTempPath()) ('seaow-android-build-' + [guid]::NewGuid().ToString('N') + '.json')
    $overlayJson = Get-AndroidBuildOverlayJson -AndroidConfig $androidTauriConf -UiDirectory (Join-Path $root 'apps\desktop\web')
    [IO.File]::WriteAllText($buildOverlayPath, $overlayJson, (New-Object Text.UTF8Encoding($false)))
    $buildArgs = @('android', 'build', '--config', ('"' + $buildOverlayPath + '"'), '--target', 'aarch64', '--split-per-abi')
    if ($ApkOnly) {
        $buildArgs += '--apk'
    }

    Write-Host "Building Seaow Music for Android (aarch64, distribution=$Distribution) ..." -ForegroundColor Cyan
    $jniArm64Dir = Join-Path $genAndroid 'app\src\main\jniLibs\arm64-v8a'
    $jniSoDst = Join-Path $jniArm64Dir 'libseaow_music_lib.so'
    $rustCandidates = @(
        (Join-Path $root 'target\aarch64-linux-android\release\libseaow_music_lib.so'),
        (Join-Path $shellRoot 'target\aarch64-linux-android\release\libseaow_music_lib.so')
    )
    if ($SkipRust) {
        $builtSo = Find-AndroidRustLibrary -Candidates $rustCandidates
        if (-not $builtSo) { throw '-SkipRust requires an existing arm64 release Rust library.' }
        $tauriExit = 1
    } else {
        if (Test-Path $jniSoDst) {
            Remove-Item $jniSoDst -Force -ErrorAction SilentlyContinue
        }
        $argStr = $buildArgs -join ' '
        $rustBuildStartedUtc = [datetime]::UtcNow
        Push-Location $shellRoot
        try {
            cmd /c "tauri.cmd $argStr 2>&1 < NUL" | Tee-Object -Variable tauriOutput
            $tauriExit = $LASTEXITCODE
        } finally {
            Pop-Location
        }
        if ($tauriExit -ne 0) {
            if (($tauriOutput -join "`n") -notmatch '(?i)(symlink|symbolic link|os error 1314|required privilege)') {
                throw "tauri android build failed (exit code $tauriExit); refusing to package an earlier Rust library."
            }
            $builtSo = Find-AndroidRustLibrary -Candidates $rustCandidates -BuiltAfterUtc $rustBuildStartedUtc
            if (-not $builtSo -and ($tauriOutput -join "`n") -match 'Finished[^\r\n]*release[^\r\n]*target\(s\)') {
                $builtSo = Find-AndroidRustLibrary -Candidates $rustCandidates
            }
            if (-not $builtSo) {
                throw "tauri android build failed (exit code $tauriExit) without a freshly compiled arm64 Rust library."
            }
        }
    }
    if ($tauriExit -ne 0) {
        if ($builtSo) {
            Write-Host "Copying validated Rust JNI library and running Gradle (SkipRust=$SkipRust) ..." -ForegroundColor Yellow
            New-Item -ItemType Directory -Path $jniArm64Dir -Force | Out-Null
            Copy-Item -LiteralPath $builtSo.FullName -Destination $jniSoDst -Force
            if ($env:NDK_HOME) {
                $libcxx = Join-Path $env:NDK_HOME 'toolchains\llvm\prebuilt\windows-x86_64\sysroot\usr\lib\aarch64-linux-android\libc++_shared.so'
                if (Test-Path $libcxx) {
                    Copy-Item -Path $libcxx -Destination (Join-Path $jniArm64Dir 'libc++_shared.so') -Force
                }
            }
            Push-Location $genAndroid
            try {
                cmd /c "gradlew.bat assembleArm64Release < NUL"
                if ($LASTEXITCODE -ne 0) {
                    throw "gradlew.bat assembleArm64Release failed (exit code $LASTEXITCODE)."
                }
            } finally {
                Pop-Location
            }
        } else {
            throw "tauri android build failed (exit code $tauriExit) without a validated Rust library."
        }
    }

    $apkOutDir = Join-Path $root (Join-Path 'apps\android\out' $Distribution)
    New-Item -ItemType Directory -Path $apkOutDir -Force | Out-Null
    $builtApk = Get-AndroidReleaseApk -GenAndroid $genAndroid -AppVersion $appVer -VersionCode $verCode

    Write-Host "Found raw APK: $($builtApk.FullName)" -ForegroundColor Cyan

    # Sign APK using operator-managed keystore and environment credentials (zero hardcoded passwords)
    $signingDir = Join-Path $env:USERPROFILE '.seaow\Seaow Music\signing'
    $signingEnvFile = Join-Path $signingDir 'android-keystore.env'
    if (Test-Path -LiteralPath $signingEnvFile -PathType Leaf) {
        foreach ($line in [System.IO.File]::ReadAllLines($signingEnvFile)) {
            if ($line -match '^\s*(?:export\s+)?(SEAOW_ANDROID_(?:KEYSTORE_PATH|KEY_ALIAS|KEYSTORE_PASS|KEY_PASS))\s*=\s*(.+?)\s*$') {
                $k = $Matches[1]
                $v = $Matches[2].Trim()
                if (($v.StartsWith('"') -and $v.EndsWith('"')) -or ($v.StartsWith("'") -and $v.EndsWith("'"))) {
                    $v = $v.Substring(1, $v.Length - 2)
                }
                if (-not [Environment]::GetEnvironmentVariable($k)) {
                    [Environment]::SetEnvironmentVariable($k, $v, 'Process')
                }
            }
        }
    }
    $keystore = if ($env:SEAOW_ANDROID_KEYSTORE_PATH) { $env:SEAOW_ANDROID_KEYSTORE_PATH } else { Join-Path $signingDir 'seaow-music-android.jks' }
    $keyAlias = if ($env:SEAOW_ANDROID_KEY_ALIAS) { $env:SEAOW_ANDROID_KEY_ALIAS } else { 'seaow-music' }
    if (-not $env:SEAOW_ANDROID_KEYSTORE_PASS -or -not $env:SEAOW_ANDROID_KEY_PASS) {
        throw 'SEAOW_ANDROID_KEYSTORE_PASS and SEAOW_ANDROID_KEY_PASS must be set in environment (no hardcoded keystore secrets).'
    }
    if (-not (Test-Path -LiteralPath $keystore -PathType Leaf)) {
        throw "Android release keystore missing at $keystore. Generate or provision your release keystore outside the repository first."
    }

    $buildToolsDir = Get-ChildItem (Join-Path $env:ANDROID_HOME 'build-tools') -Directory | Sort-Object Name -Descending | Select-Object -First 1
    if (-not $buildToolsDir) { throw 'No Android SDK build-tools installation was found.' }
    $zipalign = Join-Path $buildToolsDir.FullName 'zipalign.exe'
    $apksigner = Join-Path $buildToolsDir.FullName 'apksigner.bat'

    $signingId = [guid]::NewGuid().ToString('N')
    $alignedApk = Join-Path $env:TEMP "seaow-music-aligned-$signingId.apk"
    $signedApk = Join-Path $apkOutDir ".seaow-music-signed-$signingId.apk"

    & $zipalign -p -f 4 $builtApk.FullName $alignedApk
    if ($LASTEXITCODE -ne 0 -or -not (Test-Path -LiteralPath $alignedApk -PathType Leaf)) {
        throw "APK alignment failed (exit code $LASTEXITCODE)."
    }
    $finalApk = Join-Path $apkOutDir 'SeaowMusic_latest_arm64.apk'
    $altApk = Join-Path $apkOutDir 'seaow-music-android-arm64.apk'

    & $apksigner sign `
        --ks $keystore `
        --ks-key-alias $keyAlias `
        --ks-pass env:SEAOW_ANDROID_KEYSTORE_PASS `
        --key-pass env:SEAOW_ANDROID_KEY_PASS `
        --out $signedApk `
        $alignedApk
    if ($LASTEXITCODE -ne 0 -or -not (Test-Path -LiteralPath $signedApk -PathType Leaf)) {
        throw "APK signing failed (exit code $LASTEXITCODE)."
    }
    & $apksigner verify --verbose $signedApk
    if ($LASTEXITCODE -ne 0) { throw "APK signature verification failed (exit code $LASTEXITCODE)." }

    Move-Item -LiteralPath $signedApk -Destination $finalApk -Force
    Copy-Item $finalApk $altApk -Force

    Write-Host "Seaow Music Android signed APK ($Distribution) ready at: $finalApk" -ForegroundColor Green

    $deployScript = Join-Path $PSScriptRoot 'deploy_android.ps1'
    if ($Distribution -eq 'direct' -and (Test-Path $deployScript)) {
        if ($NoDeploy) {
            & $deployScript -Distribution $Distribution -ManifestOnly -ExpectedVersion $appVer -ApkPath $finalApk
        } else {
            try {
                & $deployScript -Distribution $Distribution -ExpectedVersion $appVer -ApkPath $finalApk
            } catch {
                Write-Warning "Publication R2 automatique ignorée ou échouée : $_"
            }
        }
    } elseif ($Distribution -eq 'store') {
        Write-Host 'Store-compliant build complete: upload the signed AAB/APK to Samsung Galaxy Store & Google Play.' -ForegroundColor Cyan
    }
} finally {
    if ($buildOverlayPath -and (Test-Path -LiteralPath $buildOverlayPath -PathType Leaf)) {
        Remove-Item -LiteralPath $buildOverlayPath -Force -ErrorAction SilentlyContinue
    }
    foreach ($temporaryApk in @($alignedApk, $signedApk)) {
        if ($temporaryApk -and (Test-Path -LiteralPath $temporaryApk -PathType Leaf)) {
            Remove-Item -LiteralPath $temporaryApk -Force -ErrorAction SilentlyContinue
        }
    }
}
