# Builds one channel of Seaow Music (.exe NSIS + standalone updater binary).
#
#   ptb      Seaow Music PTB     (identifier com.seaow.music.ptb)
#   canary   Seaow Music Canary  (identifier com.seaow.music.canary)
#   release  Seaow Music         (identifier com.seaow.music)
#
# Usage:
#   powershell -ExecutionPolicy Bypass -File tools/desktop/build_app.ps1 -Channel ptb
#   powershell -ExecutionPolicy Bypass -File tools/desktop/build_app.ps1 -Channel release
param(
    [ValidateSet('ptb', 'canary', 'release')][string]$Channel = 'ptb',
    [switch]$Installer,
    [switch]$NoBump
)

$ErrorActionPreference = 'Stop'
$Channel = $Channel.ToLowerInvariant()
$root = (Get-Item $PSScriptRoot).Parent.Parent.FullName
Set-Location $root
$tauriCli = Join-Path $root 'apps\desktop\web\node_modules\.bin\tauri.cmd'
if (-not (Test-Path -LiteralPath $tauriCli)) {
    throw 'Local Tauri CLI missing. Run pnpm --dir apps/desktop/web install --frozen-lockfile first.'
}

$discordEnvFile = Join-Path $HOME '.seaow\Seaow Music\signing\discord.env'
if (-not $env:SEAOW_DISCORD_APP_ID -and (Test-Path -LiteralPath $discordEnvFile -PathType Leaf)) {
    foreach ($line in Get-Content -LiteralPath $discordEnvFile) {
        if ($line -match '^\s*(SEAOW_DISCORD_(?:APP|CLIENT)_ID)\s*=\s*(\d+)\s*$') {
            [Environment]::SetEnvironmentVariable($Matches[1], $Matches[2], 'Process')
        }
    }
}

if (-not $NoBump) {
    $utf8NoBom = New-Object System.Text.UTF8Encoding($false)
    $tauriConfFile = Join-Path $root 'apps\desktop\shell\tauri.conf.json'
    $tauriRaw = [System.IO.File]::ReadAllText($tauriConfFile, [System.Text.Encoding]::UTF8)
    if ($tauriRaw -match '"version":\s*"(\d+)\.(\d+)\.(\d+)"') {
        $major = [int]$Matches[1]
        $minor = [int]$Matches[2]
        $patch = [int]$Matches[3] + 1
        $newVer = "$major.$minor.$patch"
        Write-Host "Bumping version to $newVer ..." -ForegroundColor Cyan

        # 1. apps/desktop/shell/tauri.conf.json
        $tauriUpdated = [regex]::Replace($tauriRaw, '"version":\s*"\d+\.\d+\.\d+"', "`"version`": `"$newVer`"", 1)
        [System.IO.File]::WriteAllText($tauriConfFile, $tauriUpdated, $utf8NoBom)

        # 2. apps/desktop/shell/Cargo.toml & core/Cargo.toml
        foreach ($cargoRel in @('apps\desktop\shell\Cargo.toml', 'core\Cargo.toml')) {
            $cargoFile = Join-Path $root $cargoRel
            if (Test-Path $cargoFile) {
                $cargoRaw = [System.IO.File]::ReadAllText($cargoFile, [System.Text.Encoding]::UTF8)
                $cargoUpdated = [regex]::Replace($cargoRaw, '(?m)^version\s*=\s*"\d+\.\d+\.\d+"', "version = `"$newVer`"", 1)
                [System.IO.File]::WriteAllText($cargoFile, $cargoUpdated, $utf8NoBom)
            }
        }

        # 3. apps/desktop/web/package.json
        $pkgFile = Join-Path $root 'apps\desktop\web\package.json'
        if (Test-Path $pkgFile) {
            $pkgRaw = [System.IO.File]::ReadAllText($pkgFile, [System.Text.Encoding]::UTF8)
            $pkgUpdated = [regex]::Replace($pkgRaw, '"version":\s*"\d+\.\d+\.\d+"', "`"version`": `"$newVer`"", 1)
            [System.IO.File]::WriteAllText($pkgFile, $pkgUpdated, $utf8NoBom)
        }

        # 4. apps/desktop/web/src/lib/desktop/channel.svelte.ts
        $chanFile = Join-Path $root 'apps\desktop\web\src\lib\desktop\channel.svelte.ts'
        if (Test-Path $chanFile) {
            $chanRaw = [System.IO.File]::ReadAllText($chanFile, [System.Text.Encoding]::UTF8)
            $chanUpdated = [regex]::Replace($chanRaw, "'\d+\.\d+\.\d+'", "'$newVer'")
            [System.IO.File]::WriteAllText($chanFile, $chanUpdated, $utf8NoBom)
        }
    }
}

# Apply the same JSON merge-patch rules as Tauri: objects merge recursively,
# arrays/scalars replace their previous value and null removes a property.
function Merge-TauriConfig([object]$BaseConfig, [object]$OverrideConfig) {
    if ($BaseConfig -isnot [System.Management.Automation.PSCustomObject]) {
        $BaseConfig = [PSCustomObject]@{}
    }
    foreach ($property in $OverrideConfig.PSObject.Properties) {
        $name = $property.Name
        $value = $property.Value
        if ($null -eq $value) {
            $BaseConfig.PSObject.Properties.Remove($name)
            continue
        }
        $existing = $BaseConfig.PSObject.Properties[$name]
        if ($value -is [System.Management.Automation.PSCustomObject]) {
            $previous = if ($existing) { $existing.Value } else { $null }
            $value = Merge-TauriConfig $previous $value
        }
        if ($existing) {
            $existing.Value = $value
        } else {
            $BaseConfig | Add-Member -MemberType NoteProperty -Name $name -Value $value
        }
    }
    return $BaseConfig
}

$effectiveConfig = Get-Content (Join-Path $root 'apps\desktop\shell\tauri.conf.json') -Raw -Encoding UTF8 | ConvertFrom-Json
$windowsConfPath = Join-Path $root 'apps\desktop\shell\tauri.windows.conf.json'
if (Test-Path -LiteralPath $windowsConfPath) {
    $windowsConfig = Get-Content -LiteralPath $windowsConfPath -Raw -Encoding UTF8 | ConvertFrom-Json
    $effectiveConfig = Merge-TauriConfig $effectiveConfig $windowsConfig
}
if ($Channel -ne 'release') {
    $channelConf = Get-Content (Join-Path $root "apps\desktop\shell\tauri.$Channel.conf.json") -Raw -Encoding UTF8 | ConvertFrom-Json
    $effectiveConfig = Merge-TauriConfig $effectiveConfig $channelConf
}
$version = $effectiveConfig.version
$productName = $effectiveConfig.productName
$binaryName = if ($effectiveConfig.mainBinaryName) { $effectiveConfig.mainBinaryName } else { 'seaow-music' }
$setupStem = if ($Channel -eq 'release') { 'SeaowMusic' } else { "SeaowMusic-$($Channel.ToUpperInvariant())" }

$effectiveConfig.build.beforeBuildCommand = [PSCustomObject]@{
    script = 'pnpm build'
    cwd = (Join-Path $root 'apps\desktop\web')
}

# Close Seaow Music processes running from target directory that would lock the build output
Get-Process -Name 'seaow-music*' -ErrorAction SilentlyContinue | Where-Object {
    $_.Path -and $_.Path.StartsWith($root, [System.StringComparison]::OrdinalIgnoreCase)
} | Stop-Process -Force
Start-Sleep -Seconds 1

$buildBundles = ($Channel -eq 'release') -or $Installer
$key = if ($env:TAURI_SIGNING_PRIVATE_KEY_PATH) {
    $env:TAURI_SIGNING_PRIVATE_KEY_PATH
} else {
    Join-Path $env:USERPROFILE '.seaow\Seaow Music\signing\seaow-music.key'
}

if ($buildBundles) {
    if (-not (Test-Path $key)) { Write-Error "Signing key not found: $key"; exit 1 }
    if (-not $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD) {
        Write-Error 'TAURI_SIGNING_PRIVATE_KEY_PASSWORD must be set in environment for signed builds.'
        exit 1
    }
}

$arguments = @('build')
if ($buildBundles) {
    $arguments += @('--bundles', 'nsis')
} else {
    $arguments += '--no-bundle'
}
$snapshotDir = Join-Path $root 'target\config'
New-Item -ItemType Directory -Path $snapshotDir -Force | Out-Null
$snapshotPath = Join-Path $snapshotDir "desktop-$Channel-$version-$([guid]::NewGuid().ToString('N')).json"
[IO.File]::WriteAllText($snapshotPath, ($effectiveConfig | ConvertTo-Json -Depth 100), (New-Object Text.UTF8Encoding($false)))
$arguments += @('--config', $snapshotPath)
Write-Host "Build configuration snapshot: $snapshotPath" -ForegroundColor Cyan

$previousSigningKey = $env:TAURI_SIGNING_PRIVATE_KEY
Push-Location (Join-Path $root 'apps\desktop\shell')
try {
    if ($buildBundles) { $env:TAURI_SIGNING_PRIVATE_KEY = $key }
    $ErrorActionPreference = 'Continue'
    & $tauriCli @arguments --ci
    $code = $LASTEXITCODE
} finally {
    Pop-Location
    $ErrorActionPreference = 'Stop'
    $env:TAURI_SIGNING_PRIVATE_KEY = $previousSigningKey
}
if ($code -ne 0) { exit $code }

$relDir = Join-Path $root 'target\release'
$nsisDir = Join-Path $relDir 'bundle\nsis'

function Assert-BuiltArtifact([string]$FilePath) {
    if (-not (Test-Path -LiteralPath $FilePath -PathType Leaf)) { throw "Built artifact missing: $FilePath" }
    $info = (Get-Item -LiteralPath $FilePath).VersionInfo
    $actualVersion = "$($info.FileMajorPart).$($info.FileMinorPart).$($info.FileBuildPart)"
    if ($actualVersion -ne $version -or $info.ProductName -ne $productName) {
        throw "Refusing to sign a mismatched build: $FilePath contains $($info.ProductName) $actualVersion; expected $productName $version. Configuration: $snapshotPath"
    }
}

$relExe = Join-Path $relDir "$binaryName.exe"
Assert-BuiltArtifact $relExe
$newestNsis = Get-Item (Join-Path $nsisDir "${productName}_${version}_x64-setup.exe") -ErrorAction SilentlyContinue
if ($buildBundles -and -not $newestNsis) {
    throw "Installer missing for $productName $version in $nsisDir"
}
if ($buildBundles) { Assert-BuiltArtifact $newestNsis.FullName }

# Optional Microsoft Artifact Signing (Azure Trusted Signing) if configured
function Invoke-ArtifactSign([string]$FilePath) {
    $metadataPath = Join-Path $env:USERPROFILE '.seaow\Seaow Music\signing\azure-metadata.json'
    $dlibPath = Join-Path $env:USERPROFILE '.seaow\Seaow Music\signing\Azure.CodeSigning.Dlib.dll'
    if ((Test-Path $metadataPath) -and (Test-Path $dlibPath)) {
        $sdkRoot = 'C:\Program Files (x86)\Windows Kits\10\bin'
        $signtool = Get-ChildItem $sdkRoot -Recurse -Filter 'signtool.exe' -ErrorAction SilentlyContinue |
            Where-Object { $_.FullName -match '\\x64\\signtool\.exe$' } |
            Sort-Object FullName -Descending | Select-Object -First 1
        if ($signtool) {
            Write-Host "Signing $(Split-Path $FilePath -Leaf) with Microsoft Artifact Signing..." -ForegroundColor Cyan
            & $signtool.FullName sign /v /debug /fd SHA256 /tr "http://timestamp.acs.microsoft.com" /td SHA256 /dlib $dlibPath /dmdf $metadataPath $FilePath
            if ($LASTEXITCODE -ne 0) {
                Write-Error "Microsoft Artifact Signing failed for $FilePath"
                exit $LASTEXITCODE
            }
        }
    }
}

function Invoke-TauriMinisign([string]$FilePath) {
    $previousKey = $env:TAURI_SIGNING_PRIVATE_KEY
    try {
        Remove-Item Env:TAURI_SIGNING_PRIVATE_KEY -ErrorAction SilentlyContinue
        $ErrorActionPreference = 'Continue'
        # Reads TAURI_SIGNING_PRIVATE_KEY_PASSWORD from environment (never passed on CLI).
        & $tauriCli signer sign -f $key $FilePath | Out-Null
        $rc = $LASTEXITCODE
    } finally {
        $ErrorActionPreference = 'Stop'
        $env:TAURI_SIGNING_PRIVATE_KEY = $previousKey
    }
    if ($rc -ne 0) {
        Write-Error "Failed to minisign $FilePath"
        exit $rc
    }
}

if ($code -eq 0 -and $buildBundles) {
    Invoke-ArtifactSign $relExe
    Invoke-TauriMinisign $relExe

    if ($newestNsis) {
        Invoke-ArtifactSign $newestNsis.FullName
        Invoke-TauriMinisign $newestNsis.FullName
        $setupExeOut = Join-Path $relDir "$setupStem-Setup.exe"
        $versionedExeOut = Join-Path $relDir "${setupStem}_${version}_x64-setup.exe"
        Copy-Item $newestNsis.FullName $setupExeOut -Force
        Copy-Item "$($newestNsis.FullName).sig" "$setupExeOut.sig" -Force
        Copy-Item $newestNsis.FullName $versionedExeOut -Force
        Copy-Item "$($newestNsis.FullName).sig" "$versionedExeOut.sig" -Force
        Write-Host "NSIS (.exe) prêt : $setupExeOut" -ForegroundColor Green
    }
}

exit $code
