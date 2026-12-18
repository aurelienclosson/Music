# Publishes only signed Android UI assets. APK and Windows manifests are outside this namespace.
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string]$BundleDirectory,
    [Parameter(Mandatory = $true)][string]$VerifierPath,
    [Parameter(Mandatory = $true)][UInt64]$NativeVersionCode,
    [string]$PublicKeyPath,
    [string]$ProofDirectory
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$repoRoot = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '../..'))
$uiPrefix = 'updates/android/ui/1/'
$publicOrigin = if ($env:SEAOW_PUBLIC_ORIGIN) { $env:SEAOW_PUBLIC_ORIGIN.TrimEnd('/') + '/' } else { 'https://cdn.seaow.com/' }
$deployUser = $env:SEAOW_DEPLOY_USER
$deployHost = $env:SEAOW_DEPLOY_HOST
if ([string]::IsNullOrWhiteSpace($deployUser) -or [string]::IsNullOrWhiteSpace($deployHost)) {
    throw 'SEAOW_DEPLOY_USER and SEAOW_DEPLOY_HOST must be set before publishing UI bundles.'
}
$deployDir = if ($env:SEAOW_DEPLOY_DIR) { $env:SEAOW_DEPLOY_DIR.TrimEnd('/') } else { '/opt/seaow/updates' }

function Test-UiDeploymentAssetPath([string]$Path) {
    if (!$Path -or $Path.Length -gt 240 -or $Path -match '[^\x00-\x7f]') { return $false }
    foreach ($part in $Path.Split('/')) {
        if (!$part -or $part.Length -gt 100 -or $part -in @('.', '..') -or $part.EndsWith('.') -or $part -cnotmatch '^[A-Za-z0-9_.-]+$') { return $false }
        if ($part.Split('.')[0] -match '^(CON|PRN|AUX|NUL|COM[1-9]|LPT[1-9])$') { return $false }
    }
    [IO.Path]::GetExtension($Path).ToLowerInvariant() -in @('.html','.js','.mjs','.css','.json','.png','.jpg','.jpeg','.webp','.svg','.gif','.ico','.woff','.woff2','.ttf','.otf','.txt','.avif')
}

function Get-UiBytesHash([byte[]]$Bytes) {
    $sha = [Security.Cryptography.SHA256]::Create()
    try { ([BitConverter]::ToString($sha.ComputeHash($Bytes))).Replace('-', '').ToLowerInvariant() } finally { $sha.Dispose() }
}

function Get-UiManifestPayload([string]$EnvelopePath) {
    $item = Get-Item -LiteralPath $EnvelopePath
    if ($item.Length -eq 0 -or $item.Length -gt 384KB -or $item.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'Invalid UI envelope file.' }
    try {
        $envelope = [IO.File]::ReadAllText($EnvelopePath) | ConvertFrom-Json
        $bytes = [Convert]::FromBase64String($envelope.manifestBase64)
        if (!$bytes.Length -or $bytes.Length -gt 256KB -or !$envelope.signature) { throw 'Invalid envelope fields.' }
        $text = (New-Object Text.UTF8Encoding($false, $true)).GetString($bytes)
        $manifest = $text | ConvertFrom-Json
        $sequenceMatch = [regex]::Matches($text, '"sequence"\s*:\s*([0-9]+)\s*[,}]')
        if ($sequenceMatch.Count -ne 1) { throw 'Invalid sequence encoding.' }
        $sequence = [UInt64]::Parse($sequenceMatch[0].Groups[1].Value, [Globalization.CultureInfo]::InvariantCulture)
        [pscustomobject]@{ Manifest = $manifest; ManifestBytes = $bytes; Sequence = $sequence; EnvelopePath = $EnvelopePath }
    } catch { throw 'Cannot read a canonical signed UI envelope.' }
}

function Invoke-UiNativeVerifier([string]$Executable, [string]$Envelope, [string]$PublicKey, [UInt64]$NativeCode) {
    if ($NativeCode -eq 0 -or !(Test-Path -LiteralPath $Executable -PathType Leaf) -or !(Test-Path -LiteralPath $PublicKey -PathType Leaf)) { throw 'Independent native UI verifier or public key is missing.' }
    $previousErrors = $ErrorActionPreference
    try {
        $ErrorActionPreference = 'Continue'
        $output = @(& $Executable $Envelope $PublicKey ([string]$NativeCode) 2>$null)
        $exitCode = $LASTEXITCODE
    } finally { $ErrorActionPreference = $previousErrors }
    if ($exitCode -ne 0 -or $output.Count -ne 1) { throw 'Independent native UI signature/policy verification failed.' }
    try { $receipt = $output[0] | ConvertFrom-Json } catch { throw 'Invalid independent UI verifier receipt.' }
    $payload = Get-UiManifestPayload $Envelope
    if ($receipt.verified -isnot [bool] -or !$receipt.verified -or $receipt.envelopeSha256 -cne (Get-FileHash -LiteralPath $Envelope -Algorithm SHA256).Hash.ToLowerInvariant() -or
        $receipt.manifestSha256 -cne (Get-UiBytesHash $payload.ManifestBytes) -or $receipt.releaseId -cne $payload.Manifest.releaseId -or
        [UInt64]$receipt.sequence -ne $payload.Sequence) { throw 'UI verifier receipt does not match the exact publication bytes.' }
    $receipt
}

function Assert-UiContainedFile([string]$Root, [string]$Relative) {
    if (!(Test-UiDeploymentAssetPath $Relative)) { throw 'Unsafe UI publication path.' }
    $base = [IO.Path]::GetFullPath($Root).TrimEnd('\','/')
    $path = [IO.Path]::GetFullPath((Join-Path $base $Relative))
    if (!$path.StartsWith($base + [IO.Path]::DirectorySeparatorChar, [StringComparison]::OrdinalIgnoreCase) -or !(Test-Path -LiteralPath $path -PathType Leaf)) { throw 'UI asset is missing or outside its bundle.' }
    $item = Get-Item -LiteralPath $path -Force
    if ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'UI publication cannot follow links or junctions.' }
    $item = $item.Directory
    while ($item.FullName.Length -ge $base.Length) {
        if ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'UI publication cannot follow links or junctions.' }
        if ($item.FullName -ieq $base) { break }
        $item = $item.Parent
        if ($null -eq $item) { throw 'UI path escaped the bundle.' }
    }
    $path
}

function New-UiPublicationSnapshot([string]$Source, [string]$Destination, [string]$Executable, [string]$PublicKey, [UInt64]$NativeCode) {
    $latest = Join-Path $Source 'latest.json'
    if (!(Test-Path -LiteralPath $latest -PathType Leaf)) { throw 'Signed latest.json is missing; unsigned UI builds cannot be published.' }
    $snapshotEnvelope = Join-Path $Destination 'latest.json'
    Copy-Item -LiteralPath (Assert-UiContainedFile $Source 'latest.json') -Destination $snapshotEnvelope
    $verified = Invoke-UiNativeVerifier $Executable $snapshotEnvelope $PublicKey $NativeCode
    $payload = Get-UiManifestPayload $snapshotEnvelope
    $manifest = $payload.Manifest
    if ($manifest.releaseId -cnotmatch '^[a-z0-9][a-z0-9-]{0,63}$' -or !$payload.Sequence -or @($manifest.files).Count -eq 0 -or @($manifest.files).Count -gt 256) { throw 'Invalid verified UI release identity or files.' }
    $seen = New-Object 'System.Collections.Generic.HashSet[string]' ([StringComparer]::OrdinalIgnoreCase)
    [UInt64]$total = 0
    foreach ($file in $manifest.files) {
        if (!(Test-UiDeploymentAssetPath $file.path) -or $file.path -ieq 'release-manifest.json' -or !$seen.Add($file.path) -or
            $file.size -gt 8MB -or $file.size -lt 0 -or $file.sha256 -cnotmatch '^[0-9a-f]{64}$') { throw 'Unsafe UI asset manifest.' }
        $total += [UInt64]$file.size
        if ($total -gt 32MB) { throw 'UI publication exceeds its size limit.' }
        $sourceFile = Assert-UiContainedFile (Join-Path $Source 'bundle') $file.path
        $destinationFile = Join-Path $Destination ('assets/' + $file.path)
        New-Item -ItemType Directory -Path ([IO.Path]::GetDirectoryName($destinationFile)) -Force | Out-Null
        Copy-Item -LiteralPath $sourceFile -Destination $destinationFile
        if ((Get-Item -LiteralPath $destinationFile).Length -ne $file.size -or
            (Get-FileHash -LiteralPath $destinationFile -Algorithm SHA256).Hash.ToLowerInvariant() -cne $file.sha256) { throw 'UI asset bytes do not match the signed manifest.' }
    }
    if ($total -ne $manifest.totalSize) { throw 'UI total differs from its signed manifest.' }
    [pscustomobject]@{ Manifest = $manifest; Sequence = $payload.Sequence; Directory = $Destination; EnvelopePath = $snapshotEnvelope; Verification = $verified }
}

function Invoke-UiSshUpload([string]$Key, [string]$File) {
    $rel = $Key.Substring('updates/'.Length)
    $remotePath = "$deployDir/$rel"
    $remoteDir = $remotePath.Substring(0, $remotePath.LastIndexOf('/'))
    $tmpPath = "$remotePath.part.$PID.$([guid]::NewGuid().ToString('N').Substring(0, 8))"
    $target = "${deployUser}@${deployHost}"

    & ssh.exe -o BatchMode=yes -o ConnectTimeout=15 $target "mkdir -p '$remoteDir'"
    if ($LASTEXITCODE -ne 0) { throw 'SSH mkdir failed on seaow; check NetBird/SSH access.' }
    & scp.exe -q -o BatchMode=yes -o ConnectTimeout=15 $File "${target}:${tmpPath}"
    if ($LASTEXITCODE -ne 0) { throw 'SCP upload failed on seaow; check NetBird/SSH access.' }
    & ssh.exe -o BatchMode=yes -o ConnectTimeout=15 $target "chmod 0664 '$tmpPath' && mv -f '$tmpPath' '$remotePath'"
    if ($LASTEXITCODE -ne 0) { throw 'Atomic remote rename failed on seaow.' }
}

function Publish-UiR2Object([string]$Key, [string]$File, [string]$ContentType, [string]$CacheControl) {
    if (!$Key.StartsWith('updates/android/ui/1/', [StringComparison]::Ordinal)) { throw 'UI publication cannot write outside updates/android/ui/1/.' }
    $relative = $Key.Substring('updates/android/ui/1/'.Length)
    if ($relative -cne 'latest.json') {
        $parts = $relative -split '/', 2
        if ($parts.Count -ne 2 -or $parts[0] -cnotmatch '^[a-z0-9][a-z0-9-]{0,63}$' -or !(Test-UiDeploymentAssetPath $parts[1])) { throw 'Unsafe UI update key.' }
    }
    Invoke-UiSshUpload -Key $Key -File $File
}

function Assert-UiPublicUrl([string]$Url) {
    $parsed = [Uri]$Url
    $allowedHosts = @('cdn.seaow.com', 'music.seaow.com')
    if (!$parsed.IsAbsoluteUri -or $parsed.Scheme -cne 'https' -or ($allowedHosts -cnotcontains $parsed.Host) -or $parsed.Port -ne 443 -or $parsed.UserInfo -or $parsed.Fragment -or !$parsed.AbsolutePath.StartsWith('/updates/android/ui/1/', [StringComparison]::Ordinal)) { throw 'Unsafe UI public verification URL.' }
}

function Get-UiPublicStatus([string]$Url) {
    Assert-UiPublicUrl $Url
    $status = & curl.exe --silent --show-error --head --proto '=https' --max-time 30 --header 'Cache-Control: no-cache' --output NUL --write-out '%{http_code}' $Url
    if ($LASTEXITCODE -ne 0 -or [string]$status -notmatch '^\d{3}$') { throw 'UI public preflight failed.' }
    [int]$status
}

function Get-UiPublicFile([string]$Url, [string]$Destination) {
    Assert-UiPublicUrl $Url
    & curl.exe --fail --silent --show-error --location --proto '=https' --proto-redir '=https' --max-time 120 --retry 2 --header 'Cache-Control: no-cache' --output $Destination $Url
    if ($LASTEXITCODE -ne 0) { throw 'UI public download failed; the pointer was not advanced.' }
}

function Assert-UiPublicFile([string]$Url, [string]$Local, [string]$Destination) {
    New-Item -ItemType Directory -Path ([IO.Path]::GetDirectoryName($Destination)) -Force | Out-Null
    Get-UiPublicFile $Url $Destination
    if ((Get-Item -LiteralPath $Destination).Length -ne (Get-Item -LiteralPath $Local).Length -or
        (Get-FileHash -LiteralPath $Destination -Algorithm SHA256).Hash -cne (Get-FileHash -LiteralPath $Local -Algorithm SHA256).Hash) { throw 'Public UI bytes differ from the signed local snapshot; pointer advancement refused.' }
}

function Get-UiContentType([string]$Path) {
    switch ([IO.Path]::GetExtension($Path).ToLowerInvariant()) {
        '.html' { 'text/html; charset=utf-8' } '.js' { 'application/javascript' } '.mjs' { 'application/javascript' }
        '.css' { 'text/css; charset=utf-8' } '.json' { 'application/json' } '.svg' { 'image/svg+xml' }
        '.png' { 'image/png' } '.jpg' { 'image/jpeg' } '.jpeg' { 'image/jpeg' } '.gif' { 'image/gif' }
        '.webp' { 'image/webp' } '.avif' { 'image/avif' } '.ico' { 'image/x-icon' }
        '.woff' { 'font/woff' } '.woff2' { 'font/woff2' } '.ttf' { 'font/ttf' } '.otf' { 'font/otf' }
        '.txt' { 'text/plain; charset=utf-8' } default { throw 'Unsupported UI content type.' }
    }
}

function Assert-UiPointerBaseline($Release) {
    $url = "${publicOrigin}updates/android/ui/1/latest.json?before-pointer=" + [guid]::NewGuid().ToString('N')
    $status = Get-UiPublicStatus $url
    if ($Release.BaselineHash) {
        if ($status -ne 200) { throw 'UI pointer changed during publication.' }
        $current = Join-Path $Release.Directory 'latest-before-commit.json'
        Get-UiPublicFile $url $current
        if ((Get-FileHash -LiteralPath $current -Algorithm SHA256).Hash.ToLowerInvariant() -cne $Release.BaselineHash) { throw 'UI pointer changed during publication.' }
    } elseif ($status -ne 404) { throw 'UI pointer changed during publication.' }
}

function Publish-UiRelease($Release) {
    $prefix = 'updates/android/ui/1/'
    $baseUrl = $publicOrigin
    $versionRoot = "$prefix$($Release.Manifest.releaseId)/"
    $versionManifest = $versionRoot + 'release-manifest.json'
    $objects = @($Release.Manifest.files | ForEach-Object { [pscustomobject]@{ Key = $versionRoot + $_.path; File = (Join-Path $Release.Directory ('assets/' + $_.path)); Type = (Get-UiContentType $_.path) } })
    $objects += [pscustomobject]@{ Key = $versionManifest; File = $Release.EnvelopePath; Type = 'application/json' }
    foreach ($object in $objects) {
        if ((Get-UiPublicStatus ($baseUrl + $object.Key + '?preflight=' + [guid]::NewGuid().ToString('N'))) -ne 404) { throw 'UI release URL already exists or cannot be checked; choose a new releaseId.' }
    }
    foreach ($object in $objects) { Publish-UiR2Object $object.Key $object.File $object.Type 'public,max-age=31536000,immutable' }
    foreach ($object in $objects) {
        $relative = $object.Key.Substring($versionRoot.Length)
        Assert-UiPublicFile ($baseUrl + $object.Key) $object.File (Join-Path $Release.Directory ('public/' + $relative))
    }
    Assert-UiPointerBaseline $Release
    Publish-UiR2Object ($prefix + 'latest.json') $Release.EnvelopePath 'application/json' 'no-cache,no-store,max-age=0,must-revalidate'
    Assert-UiPublicFile ($baseUrl + $prefix + 'latest.json') $Release.EnvelopePath (Join-Path $Release.Directory 'latest-public.json')
    Assert-UiPublicFile ($baseUrl + $prefix + 'latest.json?verify=' + [guid]::NewGuid().ToString('N')) $Release.EnvelopePath (Join-Path $Release.Directory 'latest-public-uncached.json')
    @($objects.Key) + ($prefix + 'latest.json')
}

if (!$NativeVersionCode) { throw 'An explicit bootstrap native version code is required.' }
if (!$PublicKeyPath) { $PublicKeyPath = Join-Path $repoRoot 'apps/android/ui_update_public_key.txt' }
if (!$ProofDirectory) { $ProofDirectory = Join-Path ([IO.Path]::GetTempPath()) ('seaow-ui-publication-' + [guid]::NewGuid().ToString('N')) }
$ProofDirectory = [IO.Path]::GetFullPath($ProofDirectory)
if (Test-Path -LiteralPath $ProofDirectory) { throw 'UI publication proof directory already exists.' }
New-Item -ItemType Directory -Path $ProofDirectory | Out-Null
$release = New-UiPublicationSnapshot ([IO.Path]::GetFullPath($BundleDirectory)) $ProofDirectory $VerifierPath $PublicKeyPath $NativeVersionCode
$release | Add-Member -NotePropertyName BaselineHash -NotePropertyValue $null
& ssh.exe -o BatchMode=yes -o ConnectTimeout=15 "${deployUser}@${deployHost}" "test -d '$deployDir'"
if ($LASTEXITCODE -ne 0) { throw 'Cannot reach seaow updates directory over SSH.' }
$latestUrl = $publicOrigin + $uiPrefix + 'latest.json'
$latestStatus = Get-UiPublicStatus ($latestUrl + '?preflight=' + [guid]::NewGuid().ToString('N'))
if ($latestStatus -eq 200) {
    $beforePath = Join-Path $ProofDirectory 'latest-before.json'
    Get-UiPublicFile ($latestUrl + '?preflight=' + [guid]::NewGuid().ToString('N')) $beforePath
    $before = Get-UiManifestPayload $beforePath
    $ignoredReceipt = Invoke-UiNativeVerifier $VerifierPath $beforePath $PublicKeyPath ([UInt64]$before.Manifest.minNativeVersionCode)
    if ($before.Sequence -ge $release.Sequence) { throw 'UI sequence must increase beyond the currently published signed release.' }
    $release.BaselineHash = (Get-FileHash -LiteralPath $beforePath -Algorithm SHA256).Hash.ToLowerInvariant()
} elseif ($latestStatus -ne 404) { throw 'Cannot verify the current UI pointer; publication refused.' }
$keys = @(Publish-UiRelease $release)
$receipt = [ordered]@{ verified = $true; releaseId = $release.Manifest.releaseId; sequence = $release.Sequence; nativeVersionCode = $NativeVersionCode
    manifestSha256 = $release.Verification.manifestSha256; envelopeSha256 = $release.Verification.envelopeSha256
    publicKeySha256 = (Get-FileHash -LiteralPath $PublicKeyPath -Algorithm SHA256).Hash.ToLowerInvariant(); uploadedKeys = $keys; apkOrWindowsWritten = $false }
[IO.File]::WriteAllText((Join-Path $ProofDirectory 'publication-receipt.json'), ($receipt | ConvertTo-Json -Depth 5), (New-Object Text.UTF8Encoding($false)))
Write-Host "Android UI release $($release.Manifest.releaseId) published and downloaded with exact signed bytes."
Write-Host "Pointer: $latestUrl"
Write-Host "Proofs: $ProofDirectory"
