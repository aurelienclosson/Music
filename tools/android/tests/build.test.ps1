$ErrorActionPreference = 'Stop'
$repoRoot = (Get-Item $PSScriptRoot).Parent.Parent.Parent.FullName
$buildScriptPath = Join-Path $repoRoot 'tools\android\build_android.ps1'
$buildSource = [System.IO.File]::ReadAllText($buildScriptPath)
$tokens = $null
$parseErrors = $null
$ast = [System.Management.Automation.Language.Parser]::ParseFile($buildScriptPath, [ref]$tokens, [ref]$parseErrors)
if ($parseErrors.Count -gt 0) { throw ($parseErrors | Out-String) }

function Assert-True {
    param([bool]$Condition, [string]$Message)
    if (-not $Condition) { throw $Message }
}
function Assert-Fails {
    param([scriptblock]$Action, [string]$Expected)
    $caught = $null
    try { & $Action | Out-Null } catch { $caught = $_ }
    if (-not $caught -or $caught.ToString() -notmatch $Expected) {
        throw "Expected failure matching '$Expected', received '$caught'."
    }
}

foreach ($name in @('Find-AndroidRustLibrary', 'Get-AndroidAppVersion', 'Get-AndroidBuildOverlayJson', 'Get-AndroidReleaseApk')) {
    $definition = $ast.Find({ param($node) $node -is [System.Management.Automation.Language.FunctionDefinitionAst] -and $node.Name -eq $name }, $false)
    Assert-True ($null -ne $definition) "Missing build helper $name."
    Invoke-Expression $definition.Extent.Text
}

$baseVersionConfig = '{"version":"1.0.10","identifier":"SeaowMusic"}'
Assert-True ((Get-AndroidAppVersion $baseVersionConfig '{"version":"1.0.11"}') -eq '1.0.11') 'Android overlay version was ignored.'
Assert-True ((Get-AndroidAppVersion $baseVersionConfig '{}') -eq '1.0.10') 'Base version fallback was lost.'
Assert-Fails { Get-AndroidAppVersion $baseVersionConfig '{"version":"../1.0.11"}' } 'Invalid Android build version'

$overlayInput = '{"version":"1.0.12","identifier":"com.seaow.music","bundle":{"resources":[]},"build":{"devUrl":"http://localhost:5183","beforeBuildCommand":"pnpm --dir ../web build"}}'
$uiDirectory = Join-Path $repoRoot 'apps\desktop\web'
$effectiveOverlay = Get-AndroidBuildOverlayJson $overlayInput $uiDirectory | ConvertFrom-Json
Assert-True ($effectiveOverlay.build.beforeBuildCommand.script -eq 'pnpm build') 'Android hook must run from the explicit UI directory.'
Assert-True ($effectiveOverlay.build.beforeBuildCommand.cwd -eq [IO.Path]::GetFullPath($uiDirectory)) 'Android hook depends on Tauri discovery working directory.'
Assert-True ($effectiveOverlay.version -eq '1.0.12' -and $effectiveOverlay.identifier -eq 'com.seaow.music') 'Build hook discarded Android identity or version.'
Assert-True ($effectiveOverlay.build.devUrl -eq 'http://localhost:5183' -and $effectiveOverlay.bundle.resources.Count -eq 0) 'Build hook discarded unrelated overlay properties.'
Assert-True (($overlayInput | ConvertFrom-Json).build.beforeBuildCommand -eq 'pnpm --dir ../web build') 'Build hook mutated its source configuration.'
$emptyBuildOverlay = Get-AndroidBuildOverlayJson '{"version":"1.0.12"}' (Join-Path $repoRoot 'UI with spaces') | ConvertFrom-Json
Assert-True ($emptyBuildOverlay.build.beforeBuildCommand.cwd.EndsWith('UI with spaces')) 'Android hook failed to preserve a directory containing spaces.'

$deployScriptPath = Join-Path $repoRoot 'tools\android\deploy_android.ps1'
$deployAst = [System.Management.Automation.Language.Parser]::ParseFile($deployScriptPath, [ref]$tokens, [ref]$parseErrors)
if ($parseErrors.Count -gt 0) { throw ($parseErrors | Out-String) }
$apkVersionHelper = $deployAst.Find({ param($node) $node -is [System.Management.Automation.Language.FunctionDefinitionAst] -and $node.Name -eq 'Get-AndroidApkVersion' }, $false)
Invoke-Expression $apkVersionHelper.Extent.Text
function Invoke-TestAapt2 {
    $global:LASTEXITCODE = $script:aaptExit
    $script:apkBadging
}
$script:aaptExit = 0
$script:apkBadging = "package: name='com.seaow.music' versionCode='1000009' versionName='1.0.9' platformBuildVersionName='16' platformBuildVersionCode='36'"
$version = Get-AndroidApkVersion -ApkPath 'fixture.apk' -Aapt2 'Invoke-TestAapt2'
Assert-True ($version -eq '1.0.9') 'OTA version did not come from the APK.'
$script:apkBadging = "package: name='other.app' versionCode='1000009' versionName='1.0.9'"
Assert-Fails { Get-AndroidApkVersion 'fixture.apk' 'Invoke-TestAapt2' } 'does not identify'
$script:aaptExit = 1
Assert-Fails { Get-AndroidApkVersion 'fixture.apk' 'Invoke-TestAapt2' } 'Cannot read APK metadata'
$versionGuard = $deployAst.Find({ param($node) $node -is [System.Management.Automation.Language.IfStatementAst] -and $node.Extent.Text.StartsWith('if ($ExpectedVersion -and') }, $true)
$guardVersion = [scriptblock]::Create($versionGuard.Extent.Text)
$ExpectedVersion = '1.0.10'
Assert-Fails $guardVersion 'differs from build version'
$ExpectedVersion = '1.0.9'
. $guardVersion

$fixtureRoot = Join-Path ([System.IO.Path]::GetTempPath()) ('seaow-build-tests-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $fixtureRoot | Out-Null
try {
    $oldLibrary = Join-Path $fixtureRoot 'old.so'
    $freshLibrary = Join-Path $fixtureRoot 'fresh.so'
    [System.IO.File]::WriteAllText($oldLibrary, 'old Rust build')
    [System.IO.File]::WriteAllText($freshLibrary, 'current Rust build')
    $buildStarted = [datetime]::UtcNow
    (Get-Item -LiteralPath $oldLibrary).LastWriteTimeUtc = $buildStarted.AddHours(-1)
    (Get-Item -LiteralPath $freshLibrary).LastWriteTimeUtc = $buildStarted.AddMinutes(1)
    $selected = Find-AndroidRustLibrary -Candidates @($oldLibrary, $freshLibrary) -BuiltAfterUtc $buildStarted
    Assert-True ($selected.FullName -eq $freshLibrary) 'Fallback chose a stale library over the fresh artifact.'
    Assert-True ($null -eq (Find-AndroidRustLibrary -Candidates @($oldLibrary) -BuiltAfterUtc $buildStarted)) 'Fallback accepted a stale Rust library.'
    Assert-True ((Find-AndroidRustLibrary -Candidates @($oldLibrary)).FullName -eq $oldLibrary) 'Explicit SkipRust cannot reuse an existing library.'

    # Execute just the actual failure branch: no build commands, environment patching or publication.
    $fallbackGuard = $ast.Find({
        param($node)
        $node -is [System.Management.Automation.Language.IfStatementAst] -and
        $node.Extent.Text.StartsWith('if ($tauriExit -ne 0)') -and
        $node.Extent.Text.Contains('refusing to package an earlier Rust library')
    }, $true)
    Assert-True ($null -ne $fallbackGuard) 'Missing Tauri failure guard.'
    $guard = [scriptblock]::Create($fallbackGuard.Extent.Text)
    $tauriExit = 1
    $rustCandidates = @($freshLibrary)
    $rustBuildStartedUtc = $buildStarted
    $tauriOutput = @('error: failed to compile Rust')
    Assert-Fails $guard 'refusing to package'
    $tauriOutput = @('failed to create symlink: A required privilege is not held by the client. (os error 1314)')
    $rustCandidates = @($oldLibrary)
    Assert-Fails $guard 'without a freshly compiled'
    $tauriOutput = @('Finished `release` profile [optimized] target(s) in 0.40s', 'failed to create symlink: os error 1314')
    . $guard
    Assert-True ($builtSo.FullName -eq $oldLibrary) 'Cargo-validated incremental library was rejected.'
    $rustCandidates = @($freshLibrary)
    . $guard
    Assert-True ($builtSo.FullName -eq $freshLibrary) 'Valid Windows symlink fallback was rejected.'

    $releaseDir = Join-Path $fixtureRoot 'app\build\outputs\apk\arm64\release'
    $debugDir = Join-Path $fixtureRoot 'app\build\outputs\apk\arm64\debug'
    New-Item -ItemType Directory -Path $releaseDir, $debugDir | Out-Null
    $releaseApk = Join-Path $releaseDir 'app-arm64-release-unsigned.apk'
    [System.IO.File]::WriteAllText($releaseApk, 'release')
    [System.IO.File]::WriteAllText((Join-Path $debugDir 'app-arm64-debug.apk'), 'newer debug')
    $metadataPath = Join-Path $releaseDir 'output-metadata.json'
    $metadata = @{
        variantName = 'arm64Release'; applicationId = 'com.seaow.music'
        elements = @(@{ versionName = '1.0.9'; versionCode = 1000009; outputFile = 'app-arm64-release-unsigned.apk' })
    }
    function Write-TestMetadata { $metadata | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath $metadataPath }
    Write-TestMetadata
    $selectedApk = Get-AndroidReleaseApk -GenAndroid $fixtureRoot -AppVersion '1.0.9' -VersionCode 1000009
    Assert-True ($selectedApk.FullName -eq $releaseApk) 'APK selection used a different build variant.'
    $metadata.variantName = 'arm64Debug'; Write-TestMetadata
    Assert-Fails { Get-AndroidReleaseApk $fixtureRoot '1.0.9' 1000009 } 'arm64Release'
    $metadata.variantName = 'arm64Release'; $metadata.applicationId = 'other.app'; Write-TestMetadata
    Assert-Fails { Get-AndroidReleaseApk $fixtureRoot '1.0.9' 1000009 } 'arm64Release'
    $metadata.applicationId = 'com.seaow.music'; $metadata.elements[0].versionName = '1.0.8'; Write-TestMetadata
    Assert-Fails { Get-AndroidReleaseApk $fixtureRoot '1.0.9' 1000009 } 'wrong version'
    $metadata.elements[0].versionName = '1.0.9'; $metadata.elements[0].outputFile = '..\debug.apk'; Write-TestMetadata
    Assert-Fails { Get-AndroidReleaseApk $fixtureRoot '1.0.9' 1000009 } 'invalid output filename'
    $metadata.elements[0].outputFile = 'missing.apk'; Write-TestMetadata
    Assert-Fails { Get-AndroidReleaseApk $fixtureRoot '1.0.9' 1000009 } 'was not produced'

    # Execute the actual signing stage with fake native commands. Existing delivered APKs must survive every failure.
    $signingStart = $buildSource.IndexOf('    $signingId = ')
    $signingEnd = $buildSource.IndexOf('    Write-Host "Seaow Music Android signed APK', $signingStart)
    Assert-True ($signingStart -ge 0 -and $signingEnd -gt $signingStart) 'Cannot locate signing stage.'
    $signingStage = [scriptblock]::Create($buildSource.Substring($signingStart, $signingEnd - $signingStart))
    $apkOutDir = Join-Path $fixtureRoot 'signed'
    New-Item -ItemType Directory -Path $apkOutDir | Out-Null
    $delivered = Join-Path $apkOutDir 'SeaowMusic_latest_arm64.apk'
    $builtApk = Get-Item -LiteralPath $releaseApk
    $keystore = 'test-only'
    $zipalign = 'Invoke-TestZipalign'
    $apksigner = 'Invoke-TestApksigner'
    function Invoke-TestZipalign {
        $global:LASTEXITCODE = if ($script:failStage -eq 'alignment') { 1 } else { 0 }
        if ($global:LASTEXITCODE -eq 0) { [System.IO.File]::WriteAllText([string]$args[-1], 'aligned') }
    }
    function Invoke-TestApksigner {
        if ($args[0] -eq 'verify') {
            $global:LASTEXITCODE = if ($script:failStage -eq 'verification') { 1 } else { 0 }
            return
        }
        $global:LASTEXITCODE = if ($script:failStage -eq 'signing') { 1 } else { 0 }
        if ($global:LASTEXITCODE -eq 0) {
            $outIndex = [array]::IndexOf($args, '--out')
            [System.IO.File]::WriteAllText([string]$args[$outIndex + 1], 'new signed APK')
        }
    }
    foreach ($stage in @('alignment', 'signing', 'verification', 'success')) {
        $script:failStage = $stage
        [System.IO.File]::WriteAllText($delivered, 'previous delivered APK')
        $caught = $null
        try { . $signingStage } catch { $caught = $_ }
        if ($stage -eq 'success') {
            Assert-True ($null -eq $caught) "Successful signing failed: $caught"
            Assert-True ([System.IO.File]::ReadAllText($delivered) -eq 'new signed APK') 'Verified APK was not delivered.'
        } else {
            Assert-True ($null -ne $caught) "Native $stage failure was ignored."
            Assert-True ([System.IO.File]::ReadAllText($delivered) -eq 'previous delivered APK') "Failed $stage replaced the delivered APK."
        }
        if ($alignedApk -and (Test-Path -LiteralPath $alignedApk)) { Remove-Item -LiteralPath $alignedApk -Force }
    }
    Write-Output 'PASS Android build parser, Rust freshness/fallback, release APK metadata, embedded OTA version and native signing failure safeguards.'
} finally {
    $resolvedFixture = (Resolve-Path -LiteralPath $fixtureRoot).Path
    $resolvedTemp = [System.IO.Path]::GetFullPath([System.IO.Path]::GetTempPath()).TrimEnd('\') + '\'
    if (-not $resolvedFixture.StartsWith($resolvedTemp, [System.StringComparison]::OrdinalIgnoreCase) -or
        [System.IO.Path]::GetFileName($resolvedFixture) -notlike 'seaow-build-tests-*') {
        throw "Refusing cleanup outside the test fixture directory: $resolvedFixture"
    }
    Remove-Item -LiteralPath $resolvedFixture -Recurse -Force
}
