# ==============================================================================
# Seaow Music — Tier B Single-Process Native Windows Packaging Script
#
# Owns Windows x86_64 compilation, staging, optional out-of-tree Minisign
# signing, and SHA-256 manifest emission for `seaowdesktop` (`seaowmusic.exe`).
# Enforces:
#   - Immutable tracked source versions (`Cargo.toml` is never modified)
#   - Channel isolation (`ptb`, `canary`, `release`) under
#     `apps/desktop/assets/windows/out_native/<channel>/`
#   - Verified `libmpv-2.dll` co-staging alongside the single native executable
#   - Strict exclusion and refusal of `WebView2Loader.dll`,
#     `MicrosoftEdgeWebview2Setup.exe`, `deno.exe`, and `yt-dlp.exe`
# ==============================================================================
param(
    [ValidateSet('ptb', 'canary', 'release')][string]$Channel = 'ptb',
    [switch]$NoBump,
    [string]$LibMpvPath = ''
)

$ErrorActionPreference = 'Stop'
$Channel = $Channel.ToLowerInvariant()
# -NoBump is accepted explicitly; build_native_windows.ps1 never mutates tracked source versions.
$null = $NoBump

$root = [System.IO.Path]::GetFullPath((Get-Item -LiteralPath $PSScriptRoot).Parent.Parent.FullName)
$nativeManifest = Join-Path $root 'apps\desktop\native\Cargo.toml'
if (-not (Test-Path -LiteralPath $nativeManifest -PathType Leaf)) {
    throw "Native desktop Cargo manifest missing: $nativeManifest"
}

$manifestRaw = [System.IO.File]::ReadAllText($nativeManifest, [System.Text.Encoding]::UTF8)
if ($manifestRaw -notmatch '(?m)^\s*version\s*=\s*"(\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?)"') {
    throw "Unable to parse a valid semantic version from $nativeManifest"
}
$version = $Matches[1]
$manifestHashBefore = (Get-FileHash -LiteralPath $nativeManifest -Algorithm SHA256).Hash

$forbiddenArtifacts = @(
    'WebView2Loader.dll',
    'MicrosoftEdgeWebview2Setup.exe',
    'deno.exe',
    'yt-dlp.exe'
)

function Assert-ZeroForbiddenArtifacts([string]$DirectoryPath) {
    if (-not (Test-Path -LiteralPath $DirectoryPath -PathType Container)) {
        return
    }
    $entries = Get-ChildItem -LiteralPath $DirectoryPath -Recurse -File -ErrorAction SilentlyContinue
    foreach ($entry in $entries) {
        foreach ($forbidden in $forbiddenArtifacts) {
            if ($entry.Name.Equals($forbidden, [System.StringComparison]::OrdinalIgnoreCase)) {
                throw "Forbidden legacy runtime artifact detected in native staging directory: $($entry.FullName)"
            }
        }
        if ($entry.Name -match '(?i)(webview2|webkit2gtk|deno|yt-dlp)') {
            throw "Forbidden non-native helper detected in native staging directory: $($entry.FullName)"
        }
    }
}

$minisignKey = if ($env:SEAOW_MINISIGN_KEY) { $env:SEAOW_MINISIGN_KEY.Trim() } else { '' }
if ($minisignKey) {
    if (-not (Test-Path -LiteralPath $minisignKey -PathType Leaf)) {
        throw "SEAOW_MINISIGN_KEY file not found: $minisignKey"
    }
    $resolvedKey = [System.IO.Path]::GetFullPath((Get-Item -LiteralPath $minisignKey).FullName)
    $rootWithSep = $root.TrimEnd('\', '/') + [System.IO.Path]::DirectorySeparatorChar
    if ($resolvedKey.Equals($root, [System.StringComparison]::OrdinalIgnoreCase) -or
        $resolvedKey.StartsWith($rootWithSep, [System.StringComparison]::OrdinalIgnoreCase)) {
        throw "Refusing in-repository signing key: $resolvedKey"
    }
}

$discordEnvFile = Join-Path $HOME '.seaow\Seaow Music\signing\discord.env'
if (-not $env:SEAOW_DISCORD_APP_ID -and (Test-Path -LiteralPath $discordEnvFile -PathType Leaf)) {
    foreach ($line in Get-Content -LiteralPath $discordEnvFile) {
        if ($line -match '^\s*(SEAOW_DISCORD_(?:APP|CLIENT)_ID)\s*=\s*(\d+)\s*$') {
            [Environment]::SetEnvironmentVariable($Matches[1], $Matches[2], 'Process')
        }
    }
}

$candidateDllPaths = @()
if ($LibMpvPath) {
    $candidateDllPaths += $LibMpvPath
} elseif ($env:SEAOW_LIBMPV_DLL) {
    $candidateDllPaths += $env:SEAOW_LIBMPV_DLL
} else {
    $candidateDllPaths += (Join-Path $root 'apps\desktop\assets\windows\libmpv-2.dll')
    $candidateDllPaths += (Join-Path $root 'apps\desktop\shell\playback\libmpv-2.dll')
}

$resolvedLibMpv = $null
foreach ($candidate in $candidateDllPaths) {
    if ($candidate -and (Test-Path -LiteralPath $candidate -PathType Leaf)) {
        $item = Get-Item -LiteralPath $candidate
        if (-not $item.Name.Equals('libmpv-2.dll', [System.StringComparison]::OrdinalIgnoreCase)) {
            throw "Expected libmpv-2.dll leaf filename, got: $($item.FullName)"
        }
        if ($item.Length -le 0) {
            throw "libmpv-2.dll is empty: $($item.FullName)"
        }
        $resolvedLibMpv = $item.FullName
        break
    }
}
if (-not $resolvedLibMpv) {
    throw "Required libmpv-2.dll not found. Checked: $($candidateDllPaths -join ', ')"
}

$stagedExeName = switch ($Channel) {
    'release' { 'SeaowMusic.exe' }
    'ptb'     { 'SeaowMusic-PTB.exe' }
    'canary'  { 'SeaowMusic-Canary.exe' }
}

Get-Process -Name 'SeaowMusic*', 'seaowmusic*' -ErrorAction SilentlyContinue | Where-Object {
    $_.Path -and $_.Path.StartsWith($root, [System.StringComparison]::OrdinalIgnoreCase)
} | Stop-Process -Force

Write-Host "==> Building Seaow Music Tier B Native for Windows x86_64 (channel: $Channel, version: $version)" -ForegroundColor Cyan
$previousChannelEnv = $env:SEAOW_CHANNEL
Push-Location $root
try {
    $env:SEAOW_CHANNEL = $Channel
    & cargo build --release -p seaowdesktop --bin seaowmusic
    $buildExit = $LASTEXITCODE
} finally {
    Pop-Location
    $env:SEAOW_CHANNEL = $previousChannelEnv
}
if ($buildExit -ne 0) {
    exit $buildExit
}

$manifestHashAfter = (Get-FileHash -LiteralPath $nativeManifest -Algorithm SHA256).Hash
if ($manifestHashBefore -ne $manifestHashAfter) {
    throw "Source manifest $nativeManifest was unexpectedly modified during build."
}

$targetRoot = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $root 'target' }
$builtExe = Join-Path $targetRoot 'release\seaowmusic.exe'
if (-not (Test-Path -LiteralPath $builtExe -PathType Leaf) -or ((Get-Item -LiteralPath $builtExe).Length -le 0)) {
    throw "Expected compiled native executable missing or empty: $builtExe"
}

$outDir = Join-Path $root "apps\desktop\assets\windows\out_native\$Channel"
New-Item -ItemType Directory -Path $outDir -Force | Out-Null

foreach ($forbidden in $forbiddenArtifacts) {
    $forbiddenOut = Join-Path $outDir $forbidden
    if (Test-Path -LiteralPath $forbiddenOut) {
        throw "Refusing to stage into dirty directory containing forbidden artifact: $forbiddenOut"
    }
}

Get-ChildItem -LiteralPath $outDir -File -ErrorAction SilentlyContinue | Where-Object {
    $_.Name -in @($stagedExeName, "$stagedExeName.sig", 'libmpv-2.dll', 'libmpv-2.dll.sig', 'SHA256SUMS')
} | Remove-Item -Force

$stagedExePath = Join-Path $outDir $stagedExeName
$stagedDllPath = Join-Path $outDir 'libmpv-2.dll'
Copy-Item -LiteralPath $builtExe -Destination $stagedExePath -Force
Copy-Item -LiteralPath $resolvedLibMpv -Destination $stagedDllPath -Force

Assert-ZeroForbiddenArtifacts $outDir

$digestArtifacts = [System.Collections.Generic.List[string]]::new()
$digestArtifacts.Add($stagedExeName)
$digestArtifacts.Add('libmpv-2.dll')

if ($minisignKey) {
    $minisignCmd = Get-Command 'minisign' -ErrorAction SilentlyContinue
    if (-not $minisignCmd) {
        throw 'minisign CLI is required on PATH when SEAOW_MINISIGN_KEY is set.'
    }
    $sigPath = "$stagedExePath.sig"
    if ($env:SEAOW_MINISIGN_PASSWORD) {
        $env:SEAOW_MINISIGN_PASSWORD | & $minisignCmd.Source -Sm $stagedExePath -s $minisignKey -x $sigPath
    } else {
        & $minisignCmd.Source -Sm $stagedExePath -s $minisignKey -x $sigPath
    }
    if ($LASTEXITCODE -ne 0 -or -not (Test-Path -LiteralPath $sigPath -PathType Leaf) -or ((Get-Item -LiteralPath $sigPath).Length -le 0)) {
        throw "Minisign signing failed for $stagedExePath"
    }
    $digestArtifacts.Add("$stagedExeName.sig")
}

$shaLines = foreach ($artifactName in $digestArtifacts) {
    $artifactPath = Join-Path $outDir $artifactName
    $hash = (Get-FileHash -LiteralPath $artifactPath -Algorithm SHA256).Hash.ToLowerInvariant()
    "$hash  $artifactName"
}
$utf8NoBom = New-Object System.Text.UTF8Encoding($false)
$sumsPath = Join-Path $outDir 'SHA256SUMS'
[System.IO.File]::WriteAllLines($sumsPath, $shaLines, $utf8NoBom)

Assert-ZeroForbiddenArtifacts $outDir
Write-Host "==> Native Windows deliverables ready in ${outDir}:" -ForegroundColor Green
Get-ChildItem -LiteralPath $outDir | Select-Object Name, Length
