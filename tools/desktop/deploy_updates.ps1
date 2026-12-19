# Automated publisher for signed Seaow Music Desktop updates and installers (.exe, Linux) to the remote update host (/opt/seaow/updates).
param(
    [ValidateSet('release', 'ptb', 'canary')][string]$Channel = 'ptb',
    [string]$Notes = "Mise $([char]0x00E0) jour de maintenance et am$([char]0x00E9)liorations de performance.",
    [switch]$WindowsOnly
)

$ErrorActionPreference = 'Stop'
$root = (Get-Item $PSScriptRoot).Parent.Parent.FullName
Set-Location $root
$tauriConfPath = Join-Path $root 'apps\desktop\shell\tauri.conf.json'
$version = (Get-Content $tauriConfPath -Raw | ConvertFrom-Json).version

$Channel = $Channel.ToLowerInvariant()
$names = @{ release = 'Seaow Music'; ptb = 'Seaow Music PTB'; canary = 'Seaow Music Canary' }
$appTitle = $names[$Channel]
$deployUser = $env:SEAOW_DEPLOY_USER
$deployHost = $env:SEAOW_DEPLOY_HOST
if ([string]::IsNullOrWhiteSpace($deployUser) -or [string]::IsNullOrWhiteSpace($deployHost)) {
    throw 'SEAOW_DEPLOY_USER et SEAOW_DEPLOY_HOST doivent être définis avant publication.'
}
$deployDir = if ($env:SEAOW_DEPLOY_DIR) { $env:SEAOW_DEPLOY_DIR.TrimEnd('/') } else { '/opt/seaow/updates' }
$publicOrigin = if ($env:SEAOW_PUBLIC_ORIGIN) { $env:SEAOW_PUBLIC_ORIGIN.TrimEnd('/') } else { 'https://music.seaow.com' }

Write-Host "==========================================================" -ForegroundColor Cyan
Write-Host "  Déploiement des Mises à Jour Seaow Music ($Channel) v$version (GCP seaow)" -ForegroundColor Cyan
Write-Host "==========================================================" -ForegroundColor Cyan

# 1. Vérification des artefacts locaux (.exe autonome + installeur .exe NSIS)
$outDir = Join-Path $root 'target\release'
$binaryName = if ($Channel -eq 'release') { 'seaow-music' } else { "seaow-music-$Channel" }
$setupStem = if ($Channel -eq 'release') { 'SeaowMusic' } else { "SeaowMusic-$($Channel.ToUpperInvariant())" }
$artifactPath = Join-Path $outDir "$binaryName.exe"
$asset = 'seaow-music-windows-x64.exe'
$setupExePath = Join-Path $outDir "${setupStem}_${version}_x64-setup.exe"

function Assert-SignedWindowsArtifact([string]$FilePath) {
    if (-not (Test-Path -LiteralPath $FilePath -PathType Leaf)) {
        throw "Artefact manquant : $FilePath. Compiler le canal $Channel avec -Installer avant publication."
    }
    $file = Get-Item -LiteralPath $FilePath
    $info = $file.VersionInfo
    $fileVersion = "$($info.FileMajorPart).$($info.FileMinorPart).$($info.FileBuildPart)"
    if ($fileVersion -ne $version -or $info.ProductName -ne $appTitle) {
        throw "Artefact obsolète ou mauvais canal : $FilePath ($($info.ProductName) $fileVersion, attendu $appTitle $version)."
    }
    $signaturePath = "$FilePath.sig"
    if (-not (Test-Path -LiteralPath $signaturePath -PathType Leaf)) {
        throw "Signature manquante : $signaturePath"
    }
    $signature = Get-Item -LiteralPath $signaturePath
    if ($signature.Length -eq 0 -or $signature.LastWriteTimeUtc -lt $file.LastWriteTimeUtc) {
        throw "Signature vide ou antérieure à l'artefact : $signaturePath"
    }
}

Assert-SignedWindowsArtifact $artifactPath
Assert-SignedWindowsArtifact $setupExePath
$sigFile = "$artifactPath.sig"
$setupSigFile = "$setupExePath.sig"

# 2. Génération du manifeste latest.json
$versionPrefix = "updates/$Channel/$version"
$downloadUrl = "$publicOrigin/$versionPrefix/$asset"

$platforms = [ordered]@{
    'windows-x86_64' = [ordered]@{
        signature = (Get-Content $sigFile -Raw).Trim()
        url       = $downloadUrl
    }
}

$linuxOutDir = Join-Path $root "apps\desktop\assets\linux\out\$Channel"
$linuxArtifactPath = Join-Path $linuxOutDir 'seaow-music-linux-x86_64'
$linuxSigFile = "$linuxArtifactPath.sig"
if (-not $WindowsOnly -and (Test-Path $linuxArtifactPath) -and (Test-Path $linuxSigFile)) {
    $platforms['linux-x86_64'] = [ordered]@{
        signature = (Get-Content $linuxSigFile -Raw).Trim()
        url       = "$publicOrigin/$versionPrefix/seaow-music-linux-x86_64"
    }
}

$manifest = [ordered]@{
    version   = $version
    notes     = $Notes
    pub_date  = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
    platforms = $platforms
}

$latestJsonPath = Join-Path $outDir "latest-$Channel.json"
[IO.File]::WriteAllText($latestJsonPath, ($manifest | ConvertTo-Json -Depth 5), (New-Object Text.UTF8Encoding($false)))
Write-Host "Manifeste généré : $latestJsonPath" -ForegroundColor Green

function Publish-RemoteUpdate(
    [string]$Key,
    [string]$FilePath
) {
    $invalidSegments = @($Key.Split('/') | Where-Object { $_ -in @('', '.', '..') }).Count -gt 0
    if (-not $Key.StartsWith("updates/$Channel/", [StringComparison]::Ordinal) -or $Key.Contains('\') -or $invalidSegments) {
        throw "Clé de publication Desktop non autorisée : $Key"
    }
    $rel = $Key.Substring('updates/'.Length)
    $remotePath = "$deployDir/$rel"
    $remoteDir = $remotePath.Substring(0, $remotePath.LastIndexOf('/'))
    $tmpPath = "$remotePath.part.$PID.$([guid]::NewGuid().ToString('N').Substring(0, 8))"
    $target = "${deployUser}@${deployHost}"

    Write-Host "Téléversement SSH atomique : $Key -> ${target}:${remotePath} ..." -ForegroundColor Cyan
    & ssh.exe -o BatchMode=yes -o ConnectTimeout=15 $target "mkdir -p '$remoteDir'"
    if ($LASTEXITCODE -ne 0) { throw "Échec mkdir distant pour $Key" }
    & scp.exe -q -o BatchMode=yes -o ConnectTimeout=15 $FilePath "${target}:${tmpPath}"
    if ($LASTEXITCODE -ne 0) { throw "Échec du téléversement SCP pour $Key" }
    & ssh.exe -o BatchMode=yes -o ConnectTimeout=15 $target "chmod 0664 '$tmpPath' && mv -f '$tmpPath' '$remotePath'"
    if ($LASTEXITCODE -ne 0) { throw "Échec du remplacement atomique distant pour $Key" }
}

# 3. Téléversement atomique vers GCP seaow (/opt/seaow/updates)
Publish-RemoteUpdate "$versionPrefix/$asset" $artifactPath
Publish-RemoteUpdate "$versionPrefix/$asset.sig" $sigFile
Publish-RemoteUpdate "$versionPrefix/SeaowMusic-Setup.exe" $setupExePath
Publish-RemoteUpdate "$versionPrefix/SeaowMusic-Setup.exe.sig" $setupSigFile
Publish-RemoteUpdate "updates/$Channel/SeaowMusic-Setup.exe" $setupExePath
Publish-RemoteUpdate "updates/$Channel/SeaowMusic-Setup.exe.sig" $setupSigFile

if (-not $WindowsOnly) {
    foreach ($extra in @(
        $linuxArtifactPath,
        $linuxSigFile,
        (Join-Path $linuxOutDir 'SeaowMusic_latest_x86_64.deb'),
        (Join-Path $linuxOutDir 'SeaowMusic_latest_x86_64.rpm')
    )) {
        if (Test-Path $extra) {
            $name = Split-Path $extra -Leaf
            Publish-RemoteUpdate "$versionPrefix/$name" $extra
            if ($name.EndsWith('.deb') -or $name.EndsWith('.rpm')) {
                Publish-RemoteUpdate "updates/$Channel/$name" $extra
            }
        }
    }
}

Publish-RemoteUpdate "updates/$Channel/latest.json" $latestJsonPath

Write-Host "==========================================================" -ForegroundColor Green
Write-Host "  Mise à jour déployée avec succès sur GCP seaow !" -ForegroundColor Green
Write-Host "  URL du Manifeste    : $publicOrigin/updates/$Channel/latest.json" -ForegroundColor Green
Write-Host "  Installeur .EXE     : $publicOrigin/updates/$Channel/SeaowMusic-Setup.exe" -ForegroundColor Green
Write-Host "==========================================================" -ForegroundColor Green
