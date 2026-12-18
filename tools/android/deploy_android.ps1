# Déploiement automatisé de l'APK Android Seaow Music et de son manifeste OTA vers GCP seaow (/opt/seaow/updates)
param(
    [ValidateSet('direct', 'store')][string]$Distribution = 'direct',
    [string]$Notes = "Mise $([char]0x00E0) jour mobile et am$([char]0x00E9)liorations de performance.",
    [switch]$ManifestOnly,
    [string]$ExpectedVersion,
    [string]$ApkPath
)

$ErrorActionPreference = 'Stop'
$root = (Get-Item $PSScriptRoot).Parent.Parent.FullName
Set-Location $root

function Get-AndroidApkVersion {
    param([string]$ApkPath, [string]$Aapt2)
    $badging = & $Aapt2 dump badging $ApkPath
    if ($LASTEXITCODE -ne 0) { throw "Cannot read APK metadata (exit code $LASTEXITCODE)." }
    $packageLine = @($badging | Where-Object { $_ -match '^package: ' })
    if ($packageLine.Count -ne 1 -or $packageLine[0] -cnotmatch "^package: name='com\.seaow\.music' .*?\bversionName='([^']+)'") {
        throw 'APK metadata does not identify Seaow Music and its version.'
    }
    $Matches[1]
}

$deployUser = $env:SEAOW_DEPLOY_USER
$deployHost = $env:SEAOW_DEPLOY_HOST
$deployDir = if ($env:SEAOW_DEPLOY_DIR) { $env:SEAOW_DEPLOY_DIR.TrimEnd('/') } else { '/opt/seaow/updates' }
$publicOrigin = if ($env:SEAOW_PUBLIC_ORIGIN) { $env:SEAOW_PUBLIC_ORIGIN.TrimEnd('/') } else { 'https://cdn.seaow.com' }

function Publish-R2Object(
    [string]$Key,
    [string]$FilePath,
    [string]$ContentType = 'application/octet-stream',
    [string]$CacheControl = 'public,max-age=31536000,immutable'
) {
    $invalidSegments = @($Key.Split('/') | Where-Object { $_ -in @('', '.', '..') }).Count -gt 0
    if (-not $Key.StartsWith('updates/android/', [StringComparison]::Ordinal) -or $Key.Contains('\') -or $invalidSegments) {
        throw "Mobile publication cannot write outside updates/android/: $Key"
    }
    $rel = $Key.Substring('updates/'.Length)
    $remotePath = "$deployDir/$rel"
    $remoteDir = $remotePath.Substring(0, $remotePath.LastIndexOf('/'))
    $tmpPath = "$remotePath.part.$PID.$([guid]::NewGuid().ToString('N').Substring(0, 8))"
    if ([string]::IsNullOrWhiteSpace($deployUser) -or [string]::IsNullOrWhiteSpace($deployHost)) {
        throw 'SEAOW_DEPLOY_USER and SEAOW_DEPLOY_HOST must be set before publishing.'
    }
    $target = "${deployUser}@${deployHost}"

    Write-Host "Téléversement SSH atomique : $Key -> ${target}:${remotePath} ..." -ForegroundColor Cyan
    & ssh.exe -o BatchMode=yes -o ConnectTimeout=15 $target "mkdir -p '$remoteDir'"
    if ($LASTEXITCODE -ne 0) { throw "Échec SSH mkdir pour $Key" }
    & scp.exe -q -o BatchMode=yes -o ConnectTimeout=15 $FilePath "${target}:${tmpPath}"
    if ($LASTEXITCODE -ne 0) { throw "Échec du téléversement SSH/SCP pour $Key" }
    & ssh.exe -o BatchMode=yes -o ConnectTimeout=15 $target "chmod 0664 '$tmpPath' && mv -f '$tmpPath' '$remotePath'"
    if ($LASTEXITCODE -ne 0) { throw "Échec du remplacement atomique SSH pour $Key" }
}

function Assert-PublicApk([string]$Url, [string]$LocalPath, [string]$DownloadPath) {
    & curl.exe --fail --silent --show-error --location --proto '=https' --proto-redir '=https' --max-time 120 --retry 2 --output $DownloadPath $Url
    if ($LASTEXITCODE -ne 0) { throw 'Public APK download failed; Android manifest was not published.' }
    if ((Get-Item -LiteralPath $DownloadPath).Length -ne (Get-Item -LiteralPath $LocalPath).Length -or
        (Get-FileHash -LiteralPath $DownloadPath -Algorithm SHA256).Hash -ne (Get-FileHash -LiteralPath $LocalPath -Algorithm SHA256).Hash) {
        throw 'Public APK differs from signed local APK; Android manifest was not published.'
    }
    Write-Host 'APK public téléchargé : taille et SHA-256 identiques au fichier signé.' -ForegroundColor Green
}

function Publish-AndroidRelease([string]$ApkKey, [string]$LocalApk, [string]$ManifestPath, [string]$DownloadUrl, [string]$DownloadPath) {
    Publish-R2Object $ApkKey $LocalApk 'application/vnd.android.package-archive'
    Assert-PublicApk $DownloadUrl $LocalApk $DownloadPath
    Publish-R2Object 'updates/android/latest.json' $ManifestPath 'application/json' 'no-cache,no-store,max-age=0,must-revalidate'
}

$apkOutDir = Join-Path $root (Join-Path 'apps\android\out' $Distribution)
if (-not $ApkPath) { $ApkPath = Join-Path $apkOutDir 'SeaowMusic_latest_arm64.apk' }

# Validate and upload the same private snapshot
if (-not (Test-Path -LiteralPath $ApkPath -PathType Leaf)) {
    throw "Aucun APK signé trouvé : $ApkPath. Compilez d'abord avec tools/android/build_android.ps1 -Distribution $Distribution -ApkOnly"
}

$publicationDir = Join-Path ([IO.Path]::GetTempPath()) ('seaow-android-publication-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $publicationDir | Out-Null
$signedSnapshot = Join-Path $publicationDir 'signed.apk'
$publicSnapshot = Join-Path $publicationDir 'public.apk'
$manifestSnapshot = Join-Path $publicationDir 'latest.json'
try {
    Copy-Item -LiteralPath $ApkPath -Destination $signedSnapshot

    $sdkRoot = if ($env:ANDROID_HOME) { $env:ANDROID_HOME } elseif ($env:ANDROID_SDK_ROOT) { $env:ANDROID_SDK_ROOT } else { Join-Path $env:LOCALAPPDATA 'Android\Sdk' }
    $aapt2 = Get-ChildItem -LiteralPath (Join-Path $sdkRoot 'build-tools') -Directory | Sort-Object Name -Descending |
        ForEach-Object { Join-Path $_.FullName 'aapt2.exe' } | Where-Object { Test-Path -LiteralPath $_ -PathType Leaf } | Select-Object -First 1
    if (-not $aapt2) { throw 'Android SDK aapt2 is required to read the signed APK version.' }
    $version = Get-AndroidApkVersion -ApkPath $signedSnapshot -Aapt2 $aapt2
    if ($ExpectedVersion -and $version -ne $ExpectedVersion) { throw "Signed APK version $version differs from build version $ExpectedVersion." }
    if ($version -notmatch '^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?$') { throw 'Invalid Android release version.' }
    $apksigner = Join-Path (Split-Path $aapt2 -Parent) 'apksigner.bat'
    & $apksigner verify --verbose --print-certs $signedSnapshot
    if ($LASTEXITCODE -ne 0) { throw 'Android APK signature verification failed.' }

    $apkItem = Get-Item -LiteralPath $signedSnapshot
    $apkSize = [int64]$apkItem.Length
    $apkSha256 = (Get-FileHash -LiteralPath $signedSnapshot -Algorithm SHA256).Hash.ToLowerInvariant()
    $shortSha = $apkSha256.Substring(0, 12)
    $apkKey = "updates/android/$version/SeaowMusic_arm64-$shortSha.apk"
    $downloadUrl = "$publicOrigin/$apkKey"
    $pubDate = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')

    $manifest = [ordered]@{
        version   = $version
        notes     = $Notes
        pub_date  = $pubDate
        url       = $downloadUrl
        sha256    = $apkSha256
        size      = $apkSize
        platforms = [ordered]@{
            'android-arm64' = [ordered]@{
                url    = $downloadUrl
                sha256 = $apkSha256
                size   = $apkSize
            }
            'android-aarch64' = [ordered]@{
                url    = $downloadUrl
                sha256 = $apkSha256
                size   = $apkSize
            }
        }
    }

    $latestJsonPath = Join-Path $apkOutDir 'latest.json'
    New-Item -ItemType Directory -Path $apkOutDir -Force | Out-Null
    [System.IO.File]::WriteAllText($manifestSnapshot, ($manifest | ConvertTo-Json -Depth 5), (New-Object System.Text.UTF8Encoding($false)))
    Copy-Item -LiteralPath $manifestSnapshot -Destination $latestJsonPath -Force
    Write-Host "Manifeste Android OTA généré : $latestJsonPath (v$version, sha256=$($apkSha256.Substring(0, 12))...)" -ForegroundColor Green

    if ($ManifestOnly) {
        exit 0
    }

    Publish-AndroidRelease $apkKey $signedSnapshot $manifestSnapshot $downloadUrl $publicSnapshot

    Write-Host "==========================================================" -ForegroundColor Green
    Write-Host "  Mise à jour Android OTA déployée sur GCP seaow !" -ForegroundColor Green
    Write-Host "  Manifeste : $publicOrigin/updates/android/latest.json" -ForegroundColor Green
    Write-Host "  APK       : $downloadUrl" -ForegroundColor Green
    Write-Host "==========================================================" -ForegroundColor Green
} finally {
    foreach ($temporaryFile in @($signedSnapshot, $publicSnapshot, $manifestSnapshot)) {
        if (Test-Path -LiteralPath $temporaryFile) { Remove-Item -LiteralPath $temporaryFile -Force }
    }
    Remove-Item -LiteralPath $publicationDir -Force
}
