# Creates a complete, signed Android UI release without changing the application's build outputs.
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string]$ReleaseId,
    [Parameter(Mandatory = $true)][UInt64]$Sequence,
    [Parameter(Mandatory = $true)][string]$UiVersion,
    [Parameter(Mandatory = $true)][UInt64]$MinNativeVersionCode,
    [Parameter(Mandatory = $true)][UInt64]$MaxNativeVersionCode,
    [string]$OutputDirectory,
    # Existing static build, for isolated fixtures or a previously captured build only.
    [string]$BuildDirectory,
    [string]$SigningKeyPath = (Join-Path $env:USERPROFILE '.seaow\Seaow Music\signing\android-ui\release.key'),
    [string]$SigningPasswordFile = (Join-Path $env:USERPROFILE '.seaow\Seaow Music\signing\android-ui\password.dpapi'),
    [string]$TauriCliPath,
    # Inspection only: never creates latest.json, so the result cannot be deployed.
    [switch]$NoSign
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$repoRoot = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '../..'))
$uiRoot = Join-Path $repoRoot 'apps\desktop\web'

function Test-UiAssetPath([string]$Path) {
    # Keep aligned with mobile/ui_update/manifest.rs::valid_asset_path; native verification is final.
    if (!$Path -or $Path.Length -gt 240 -or $Path -match '[^\x00-\x7f]') { return $false }
    foreach ($part in $Path.Split('/')) {
        if (!$part -or $part.Length -gt 100 -or $part -in @('.', '..') -or $part.EndsWith('.') -or $part -cnotmatch '^[A-Za-z0-9_.-]+$') { return $false }
        if ($part.Split('.')[0] -match '^(CON|PRN|AUX|NUL|COM[1-9]|LPT[1-9])$') { return $false }
    }
    [IO.Path]::GetExtension($Path).ToLowerInvariant() -in @('.html','.js','.mjs','.css','.json','.png','.jpg','.jpeg','.webp','.svg','.gif','.ico','.woff','.woff2','.ttf','.otf','.txt','.avif')
}

function Assert-UiIdentity([string]$Id, [UInt64]$Order, [string]$Version, [UInt64]$Minimum, [UInt64]$Maximum) {
    if ($Id -cnotmatch '^[a-z0-9][a-z0-9-]{0,63}$' -or $Order -eq 0) { throw 'Invalid UI release identity or sequence.' }
    $identifier = '(?:0|[1-9][0-9]*|[0-9]*[A-Za-z-][0-9A-Za-z-]*)'
    if ($Version.Length -gt 64 -or $Version -cnotmatch "^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)(?:-$identifier(?:\.$identifier)*)?(?:\+[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?$" -or
        $Minimum -eq 0 -or $Minimum -gt $Maximum) { throw 'Invalid UI semver or native version range.' }
    foreach ($part in ($Version -split '[-+]', 2)[0].Split('.')) {
        [UInt64]$number = 0
        if (![UInt64]::TryParse($part, [ref]$number)) { throw 'Invalid UI semver numeric range.' }
    }
}

function Get-UiTreeFiles([string]$Directory) {
    $base = [IO.Path]::GetFullPath($Directory).TrimEnd([IO.Path]::DirectorySeparatorChar)
    if (!(Test-Path -LiteralPath $base -PathType Container)) { throw 'UI input directory is missing.' }
    if ((Get-Item -LiteralPath $base -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'UI input cannot be a reparse point.' }
    $pending = New-Object 'System.Collections.Generic.Stack[string]'
    $pending.Push($base)
    while ($pending.Count) {
        foreach ($item in Get-ChildItem -LiteralPath $pending.Pop() -Force) {
            if ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'UI inputs cannot contain symbolic links or junctions.' }
            if ($item.PSIsContainer) { $pending.Push($item.FullName) } else { $item }
        }
    }
}

function Get-UiInputSnapshot([string]$Source) {
    $paths = New-Object 'System.Collections.Generic.List[string]'
    foreach ($name in @('src', 'static')) {
        foreach ($item in @(Get-UiTreeFiles (Join-Path $Source $name))) {
            $relative = $item.FullName.Substring($Source.TrimEnd('\','/').Length + 1).Replace('\','/')
            if ($relative -match '(^|/)(\.env[^/]*|\.git|\.codex|node_modules|build|\.svelte-kit|secrets|outputs|work|target)(/|$)' -or
                $item.Name -match '\.(key|pem|p12|pfx|jks|keystore|dpapi)$') { throw 'Excluded or secret file detected in UI sources.' }
            $paths.Add($relative)
        }
    }
    foreach ($name in @('package.json','pnpm-lock.yaml','tsconfig.json','vite.config.ts','svelte.config.js','svelte.config.ts','svelte.config.mjs','scripts/externalizeInlineScripts.mjs','scripts/externalizeInlineScripts.d.ts')) {
        $path = Join-Path $Source $name
        if (Test-Path -LiteralPath $path -PathType Leaf) {
            if ((Get-Item -LiteralPath $path -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'UI configuration cannot be a link.' }
            $paths.Add($name)
        }
    }
    foreach ($relative in @($paths | Sort-Object -CaseSensitive)) {
        [pscustomobject]@{ Path = $relative; Sha256 = (Get-FileHash -LiteralPath (Join-Path $Source $relative) -Algorithm SHA256).Hash.ToLowerInvariant() }
    }
}

function Get-UiProtectedSnapshot([string]$Source) {
    @(Get-UiInputSnapshot $Source)
    foreach ($name in @('build','.svelte-kit')) {
        $directory = Join-Path $Source $name
        if (Test-Path -LiteralPath $directory -PathType Container) {
            foreach ($item in @(Get-UiTreeFiles $directory | Sort-Object FullName -CaseSensitive)) {
                [pscustomobject]@{ Path = $item.FullName.Substring($Source.TrimEnd('\','/').Length + 1).Replace('\','/'); Sha256 = (Get-FileHash -LiteralPath $item.FullName -Algorithm SHA256).Hash.ToLowerInvariant() }
            }
        }
    }
}

function Assert-UiSnapshotEqual($Before, $After) {
    $a = @($Before | ForEach-Object { "$($_.Path)|$($_.Sha256)" })
    $b = @($After | ForEach-Object { "$($_.Path)|$($_.Sha256)" })
    if (($a -join "`n") -cne ($b -join "`n")) { throw 'Main UI sources or build outputs changed during capture/build; release refused.' }
}

function Invoke-UiPrivateBuild([string]$Directory, [string]$Id, [string]$Version) {
    $names = @('SEAOW_ANDROID_UI_RELEASE_ID','SEAOW_ANDROID_UI_VERSION','PNPM_CONFIG_VERIFY_DEPS_BEFORE_RUN')
    $before = @{}
    foreach ($name in $names) {
        $item = Get-Item -LiteralPath ('Env:' + $name) -ErrorAction SilentlyContinue
        $before[$name] = @{ Exists = ($null -ne $item); Value = $(if ($null -ne $item) { $item.Value } else { $null }) }
    }
    try {
        Set-Item -LiteralPath ('Env:' + $names[0]) -Value $Id
        Set-Item -LiteralPath ('Env:' + $names[1]) -Value $Version
        Set-Item -LiteralPath ('Env:' + $names[2]) -Value 'warn'
        Push-Location -LiteralPath $Directory
        try {
            & pnpm.cmd build
            if ($LASTEXITCODE -ne 0) { throw 'Isolated UI build failed.' }
        } finally { Pop-Location }
    } finally {
        foreach ($name in $names) {
            if (!$before[$name].Exists) { Remove-Item -LiteralPath ('Env:' + $name) -ErrorAction SilentlyContinue }
            elseif ($before[$name].Value -ceq '') {
                [Environment]::SetEnvironmentVariable($name, [string]::Empty, 'Process')
            } else { Set-Item -LiteralPath ('Env:' + $name) -Value $before[$name].Value }
        }
    }
}

function Invoke-UiSignerCli([string]$Cli, [string]$Key, [string]$File) {
    & $Cli signer sign -f $Key $File *> $null
    if ($LASTEXITCODE -ne 0) { throw 'UI manifest signature failed.' }
}

function Invoke-UiManifestSigner([string]$Cli, [string]$Key, [string]$PasswordFile, [string]$File) {
    if (!(Test-Path -LiteralPath $Cli -PathType Leaf) -or !(Test-Path -LiteralPath $Key -PathType Leaf) -or
        !(Test-Path -LiteralPath $PasswordFile -PathType Leaf)) { throw 'UI signer or private signing key is missing.' }
    Add-Type -AssemblyName System.Security
    $names = @('TAURI_SIGNING_PRIVATE_KEY_PASSWORD','TAURI_SIGNING_PRIVATE_KEY','TAURI_SIGNING_PRIVATE_KEY_PATH')
    $previous = @{}
    foreach ($name in $names) {
        $item = Get-Item -LiteralPath ('Env:' + $name) -ErrorAction SilentlyContinue
        $previous[$name] = @{ Exists = ($null -ne $item); Value = $(if ($null -ne $item) { $item.Value } else { $null }) }
    }
    $plainBytes = $null
    try {
        $plainBytes = [Security.Cryptography.ProtectedData]::Unprotect([IO.File]::ReadAllBytes($PasswordFile), $null, [Security.Cryptography.DataProtectionScope]::CurrentUser)
        Remove-Item -LiteralPath Env:TAURI_SIGNING_PRIVATE_KEY -ErrorAction SilentlyContinue
        Remove-Item -LiteralPath Env:TAURI_SIGNING_PRIVATE_KEY_PATH -ErrorAction SilentlyContinue
        $password = [Text.Encoding]::UTF8.GetString($plainBytes)
        if ($password.Length -eq 0) { [Environment]::SetEnvironmentVariable('TAURI_SIGNING_PRIVATE_KEY_PASSWORD', [string]::Empty, 'Process') }
        else { Set-Item -LiteralPath Env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD -Value $password }
        Invoke-UiSignerCli $Cli $Key $File
        if (!(Test-Path -LiteralPath "$File.sig" -PathType Leaf)) { throw 'UI signer did not produce its signature file.' }
        $signature = [IO.File]::ReadAllText("$File.sig").Trim()
        if (!$signature -or $signature.Length -gt 8192 -or $signature -cnotmatch '^[A-Za-z0-9+/]+={0,2}$') { throw 'UI signer returned an invalid signature encoding.' }
        $decoded = [Text.Encoding]::UTF8.GetString([Convert]::FromBase64String($signature))
        if (!$decoded.StartsWith('untrusted comment: ', [StringComparison]::Ordinal)) { throw 'UI signer returned an unsupported signature format.' }
        return $signature
    } catch { throw 'UI signing failed; check the existing encrypted key and CurrentUser DPAPI password.' }
    finally {
        foreach ($name in $names) {
            if (!$previous[$name].Exists) { Remove-Item -LiteralPath ('Env:' + $name) -ErrorAction SilentlyContinue }
            elseif ($previous[$name].Value -ceq '') { [Environment]::SetEnvironmentVariable($name, [string]::Empty, 'Process') }
            else { Set-Item -LiteralPath ('Env:' + $name) -Value $previous[$name].Value }
        }
        if ($null -ne $plainBytes) { [Array]::Clear($plainBytes, 0, $plainBytes.Length) }
    }
}

function New-UiFileManifest([string]$Directory, [string]$Destination) {
    $seen = New-Object 'System.Collections.Generic.HashSet[string]' ([StringComparer]::OrdinalIgnoreCase)
    [UInt64]$total = 0
    $files = @()
    foreach ($item in @(Get-UiTreeFiles $Directory | Sort-Object FullName -CaseSensitive)) {
        $relative = $item.FullName.Substring($Directory.TrimEnd('\','/').Length + 1).Replace('\','/')
        if (!(Test-UiAssetPath $relative) -or $relative -ieq 'release-manifest.json' -or !$seen.Add($relative)) { throw 'Invalid, reserved or duplicate UI asset path.' }
        if ($item.Length -gt 8MB -or $files.Count -ge 256) { throw 'UI asset count or file size limit exceeded.' }
        $total += [UInt64]$item.Length
        if ($total -gt 32MB) { throw 'UI total size limit exceeded.' }
        $target = Join-Path $Destination $relative
        New-Item -ItemType Directory -Path ([IO.Path]::GetDirectoryName($target)) -Force | Out-Null
        Copy-Item -LiteralPath $item.FullName -Destination $target
        $sourceHash = (Get-FileHash -LiteralPath $item.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
        if ((Get-FileHash -LiteralPath $target -Algorithm SHA256).Hash.ToLowerInvariant() -cne $sourceHash -or (Get-Item -LiteralPath $target).Length -ne $item.Length) { throw 'UI asset changed during capture.' }
        $files += [ordered]@{ path = $relative; size = [UInt64]$item.Length; sha256 = $sourceHash }
    }
    if ($files.Count -eq 0 -or $total -eq 0 -or !@($files | Where-Object { $_.path -ceq 'index.html' -and $_.size -gt 0 }).Count) { throw 'UI pack needs a nonempty index.html entry.' }
    [pscustomobject]@{ Files = $files; TotalSize = $total }
}

Assert-UiIdentity $ReleaseId $Sequence $UiVersion $MinNativeVersionCode $MaxNativeVersionCode
if (!$OutputDirectory) { $OutputDirectory = Join-Path $repoRoot "apps/android/uiout/$ReleaseId" }
$OutputDirectory = [IO.Path]::GetFullPath($OutputDirectory)
if (Test-Path -LiteralPath $OutputDirectory) { throw 'UI release output already exists; choose a new immutable release directory.' }
$inputDirectory = if ($BuildDirectory) { [IO.Path]::GetFullPath($BuildDirectory) } else { $uiRoot }
if ($OutputDirectory.StartsWith($inputDirectory.TrimEnd('\','/') + [IO.Path]::DirectorySeparatorChar, [StringComparison]::OrdinalIgnoreCase) -or
    $inputDirectory.StartsWith($OutputDirectory.TrimEnd('\','/') + [IO.Path]::DirectorySeparatorChar, [StringComparison]::OrdinalIgnoreCase) -or
    $inputDirectory -ieq $OutputDirectory) { throw 'UI output and input directories must be separate.' }
New-Item -ItemType Directory -Path $OutputDirectory | Out-Null
$utf8 = New-Object Text.UTF8Encoding($false)
$protectedBefore = @()
$protectedAfter = @()
if (!$BuildDirectory) {
    $protectedBefore = @(Get-UiProtectedSnapshot $uiRoot)
    $inputs = @(Get-UiInputSnapshot $uiRoot)
    [IO.File]::WriteAllText((Join-Path $OutputDirectory 'source-provenance.json'), ($inputs | ConvertTo-Json -Depth 4), $utf8)
    [IO.File]::WriteAllText((Join-Path $OutputDirectory 'protected-ui-before.json'), ($protectedBefore | ConvertTo-Json -Depth 4), $utf8)
    $sourceCopy = Join-Path $OutputDirectory 'source-ui'
    New-Item -ItemType Directory -Path $sourceCopy | Out-Null
    foreach ($input in $inputs) {
        $target = Join-Path $sourceCopy $input.Path
        New-Item -ItemType Directory -Path ([IO.Path]::GetDirectoryName($target)) -Force | Out-Null
        Copy-Item -LiteralPath (Join-Path $uiRoot $input.Path) -Destination $target
    }
    Assert-UiSnapshotEqual $inputs @(Get-UiInputSnapshot $sourceCopy)
    New-Item -ItemType Junction -Path (Join-Path $sourceCopy 'node_modules') -Target (Join-Path $uiRoot 'node_modules') | Out-Null
    try { Invoke-UiPrivateBuild $sourceCopy $ReleaseId $UiVersion }
    finally {
        $protectedAfter = @(Get-UiProtectedSnapshot $uiRoot)
        [IO.File]::WriteAllText((Join-Path $OutputDirectory 'protected-ui-after.json'), ($protectedAfter | ConvertTo-Json -Depth 4), $utf8)
        Assert-UiSnapshotEqual $protectedBefore $protectedAfter
    }
    $BuildDirectory = Join-Path $sourceCopy 'build'
}
$BuildDirectory = [IO.Path]::GetFullPath($BuildDirectory)
$bundle = Join-Path $OutputDirectory 'bundle'
New-Item -ItemType Directory -Path $bundle | Out-Null
$inventory = New-UiFileManifest $BuildDirectory $bundle
$manifest = [ordered]@{
    schema = 1; package = 'com.seaow.music'; channel = 'android-ui-stable'
    releaseId = $ReleaseId; sequence = $Sequence; uiVersion = $UiVersion; nativeApi = 1
    minNativeVersionCode = $MinNativeVersionCode; maxNativeVersionCode = $MaxNativeVersionCode
    requiredCapabilities = @('seaow-ui-v1'); assetOrigin = 'http://tauri.localhost'; entry = 'index.html'
    files = @($inventory.Files); totalSize = $inventory.TotalSize
}
$manifestPath = Join-Path $OutputDirectory 'manifest.json'
[IO.File]::WriteAllText($manifestPath, ($manifest | ConvertTo-Json -Depth 6 -Compress), $utf8)
if ((Get-Item -LiteralPath $manifestPath).Length -gt 256KB) { throw 'UI manifest size limit exceeded.' }
if (!$NoSign) {
    if (!$TauriCliPath) { $TauriCliPath = Join-Path $uiRoot 'node_modules/.bin/tauri.cmd' }
    $signature = Invoke-UiManifestSigner $TauriCliPath $SigningKeyPath $SigningPasswordFile $manifestPath
    $envelope = [ordered]@{ manifestBase64 = [Convert]::ToBase64String([IO.File]::ReadAllBytes($manifestPath)); signature = $signature }
    [IO.File]::WriteAllText((Join-Path $OutputDirectory 'latest.json'), ($envelope | ConvertTo-Json -Compress), $utf8)
}
$receipt = [ordered]@{
    schema = 1; releaseId = $ReleaseId; sequence = $Sequence; signed = !$NoSign; nativeSignatureVerified = $false
    manifestSha256 = (Get-FileHash -LiteralPath $manifestPath -Algorithm SHA256).Hash.ToLowerInvariant()
    fileCount = $inventory.Files.Count; totalSize = $inventory.TotalSize
    sourceMode = $(if ($protectedBefore.Count) { 'isolated-ui-copy' } else { 'provided-static-build' })
    protectedUiBefore = $protectedBefore; protectedUiAfter = $protectedAfter
    nativeVerificationRequiredBeforeDeployment = $true
}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'build-receipt.json'), ($receipt | ConvertTo-Json -Depth 7), $utf8)
Write-Host "Android UI release $ReleaseId captured: $($inventory.Files.Count) files, $($inventory.TotalSize) bytes. Signed=$(!$NoSign)."
Write-Host "Output: $OutputDirectory"
