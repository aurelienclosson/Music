$ErrorActionPreference = 'Stop'
$repoRoot = (Get-Item $PSScriptRoot).Parent.Parent.Parent.FullName
$sourcePath = Join-Path $repoRoot 'tools\android\deploy_android.ps1'
$source = [System.IO.File]::ReadAllText($sourcePath)
$tokens = $null
$parseErrors = $null
$ast = [System.Management.Automation.Language.Parser]::ParseFile($sourcePath, [ref]$tokens, [ref]$parseErrors)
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

foreach ($name in @('Get-AndroidApkVersion', 'Publish-R2Object', 'Assert-PublicApk', 'Publish-AndroidRelease')) {
    $definition = $ast.Find({ param($node) $node -is [System.Management.Automation.Language.FunctionDefinitionAst] -and $node.Name -eq $name }, $false)
    Assert-True ($null -ne $definition) "Missing publication helper $name."
    Invoke-Expression $definition.Extent.Text
}

$fixtureRoot = Join-Path ([System.IO.Path]::GetTempPath()) ('seaow-deploy-tests-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $fixtureRoot | Out-Null
try {
    # Native tools are replaced before any actual helper is called. No network or credentials are used.
    $script:sshCalls = 0
    $script:scpCalls = 0
    $script:sshExit = 0
    $script:scpExit = 0
    $script:sshCommands = New-Object 'System.Collections.Generic.List[string]'
    function ssh.exe {
        $script:sshCalls++
        $script:sshArguments = @($args)
        $script:sshCommands.Add(($args -join ' '))
        $global:LASTEXITCODE = $script:sshExit
    }
    function scp.exe {
        $script:scpCalls++
        $script:scpArguments = @($args)
        $global:LASTEXITCODE = $script:scpExit
    }
    $deployUser = 'deploy-test'
    $deployHost = 'deploy.example.invalid'
    $deployDir = '/opt/seaow/updates'
    $publicOrigin = 'https://cdn.seaow.com'
    $localApk = Join-Path $fixtureRoot 'local.apk'
    [System.IO.File]::WriteAllBytes($localApk, [byte[]](1, 2, 3, 4))
    Publish-R2Object 'updates/android/1.0.9/SeaowMusic_arm64-0123456789ab.apk' $localApk
    Assert-True ($script:scpCalls -eq 1 -and $script:sshCalls -eq 2) 'Atomic SSH upload must mkdir, scp to temp, then chmod+mv.'
    Assert-True (($script:sshCommands -join ';') -match "mv -f '.*\.part\..*' '/opt/seaow/updates/android/1\.0\.9/SeaowMusic_arm64-0123456789ab\.apk'") 'Upload is not atomically moved into /opt/seaow/updates.'
    foreach ($invalidKey in @(
        'updates/release/latest.json', 'updates/windows/latest.json', 'Updates/android/latest.json',
        'updates\android\latest.json', 'updates/android/../../release/latest.json',
        'updates/android/..\..\release\latest.json', 'updates/android/./latest.json', 'updates/android//latest.json'
    )) {
        $beforeCalls = $script:scpCalls
        Assert-Fails { Publish-R2Object $invalidKey $localApk } 'Mobile publication|Invalid|namespace|Android'
        Assert-True ($script:scpCalls -eq $beforeCalls) "Unsafe key reached SSH/SCP: $invalidKey"
    }
    $script:scpExit = 1
    Assert-Fails { Publish-R2Object 'updates/android/latest.json' $localApk } 'SSH/SCP'
    $script:scpExit = 0

    $downloadPath = Join-Path $fixtureRoot 'download.apk'
    $script:curlMode = 'match'
    function curl.exe {
        $script:curlArguments = @($args)
        $global:LASTEXITCODE = if ($script:curlMode -eq 'failure') { 22 } else { 0 }
        if ($global:LASTEXITCODE -ne 0) { return }
        $outputIndex = [array]::IndexOf($args, '--output')
        $destination = [string]$args[$outputIndex + 1]
        $bytes = switch ($script:curlMode) {
            'match' { [byte[]](1, 2, 3, 4) }
            'hash-mismatch' { [byte[]](4, 3, 2, 1) }
            'size-mismatch' { [byte[]](1, 2) }
        }
        [System.IO.File]::WriteAllBytes($destination, [byte[]]$bytes)
    }
    Assert-PublicApk 'https://example.invalid/app.apk' $localApk $downloadPath
    Assert-True ($script:curlArguments -contains '--fail') 'Public download ignores HTTP errors.'
    Assert-True ($script:curlArguments -contains '--proto-redir') 'Public download does not restrict redirects.'
    Assert-True ($script:curlArguments -notcontains '--head') 'Verification must download actual APK bytes.'
    foreach ($mode in @('hash-mismatch', 'size-mismatch')) {
        $script:curlMode = $mode
        Assert-Fails { Assert-PublicApk 'https://example.invalid/app.apk' $localApk $downloadPath } 'differs from signed local APK'
    }
    $script:curlMode = 'failure'
    Assert-Fails { Assert-PublicApk 'https://example.invalid/app.apk' $localApk $downloadPath } 'download failed'

    # Exercise actual path preparation, snapshot copy and manifest construction, skipping SDK/signing/network sections.
    $root = $fixtureRoot
    $Distribution = 'direct'
    $pathStart = $source.IndexOf('$apkOutDir = ')
    $pathEnd = $source.IndexOf('# Validate and upload the same private snapshot', $pathStart)
    Assert-True ($pathStart -ge 0 -and $pathEnd -gt $pathStart) 'Cannot locate APK path selection.'
    $pathPreparation = [scriptblock]::Create($source.Substring($pathStart, $pathEnd - $pathStart))
    $explicitApk = Join-Path $fixtureRoot 'explicitly-selected.apk'
    [System.IO.File]::WriteAllBytes($explicitApk, [byte[]](8, 7, 6, 5, 4, 3))
    $defaultDirectory = Join-Path $root 'apps\android\out\direct'
    New-Item -ItemType Directory -Path $defaultDirectory -Force | Out-Null
    $defaultApk = Join-Path $defaultDirectory 'SeaowMusic_latest_arm64.apk'
    [System.IO.File]::WriteAllBytes($defaultApk, [byte[]](0, 0))
    $ApkPath = $explicitApk
    . $pathPreparation
    Assert-True ($ApkPath -eq $explicitApk) 'Explicit ApkPath was overwritten by the default artifact.'
    $signedSnapshot = Join-Path $fixtureRoot 'signed-snapshot.apk'
    $copyAst = $ast.Find({
        param($node)
        $node -is [System.Management.Automation.Language.CommandAst] -and
        $node.Extent.Text -eq 'Copy-Item -LiteralPath $ApkPath -Destination $signedSnapshot'
    }, $true)
    Assert-True ($null -ne $copyAst) 'Cannot locate signed APK snapshot creation.'
    . ([scriptblock]::Create($copyAst.Extent.Text))
    $selectedHash = (Get-FileHash -LiteralPath $explicitApk -Algorithm SHA256).Hash.ToLowerInvariant()
    [System.IO.File]::WriteAllBytes($explicitApk, [byte[]](99))
    $manifestStart = $source.IndexOf('$apkItem = ')
    $manifestEnd = $source.IndexOf('$latestJsonPath = ', $manifestStart)
    Assert-True ($manifestStart -ge 0 -and $manifestEnd -gt $manifestStart) 'Cannot locate manifest construction.'
    $version = '1.0.9'
    $Notes = 'Fixture only'
    . ([scriptblock]::Create($source.Substring($manifestStart, $manifestEnd - $manifestStart)))
    Assert-True ($manifest.sha256 -eq $selectedHash -and $manifest.size -eq 6) 'Manifest no longer describes the exact signed snapshot.'
    $expectedUrl = "https://cdn.seaow.com/updates/android/1.0.9/SeaowMusic_arm64-$($selectedHash.Substring(0, 12)).apk"
    Assert-True ($manifest.url -eq $expectedUrl) 'Manifest APK URL does not include version and digest.'
    foreach ($platform in @('android-arm64', 'android-aarch64')) {
        Assert-True ($manifest.platforms[$platform].url -eq $expectedUrl -and $manifest.platforms[$platform].sha256 -eq $selectedHash) 'Platform manifest differs from top-level artifact.'
    }
    $ApkPath = $null
    . $pathPreparation
    Assert-True ($ApkPath -eq $defaultApk) 'Default ApkPath resolution changed.'

    # The orchestration helper is real; its leaf operations record ordering and simulate failures.
    $script:events = New-Object 'System.Collections.Generic.List[string]'
    $script:publishMode = 'success'
    function Publish-R2Object {
        param([string]$Key, [string]$FilePath, [string]$ContentType = 'application/octet-stream', [string]$CacheControl = 'public,max-age=31536000,immutable')
        if ($Key -eq 'updates/android/latest.json') {
            $script:events.Add('manifest')
            Assert-True ($ContentType -eq 'application/json' -and $CacheControl -match '(^|,)no-store(,|$)') 'OTA manifest is allowed to be cached.'
            return
        }
        $script:events.Add('apk')
        if ($script:publishMode -eq 'upload-failure') { throw 'simulated upload failure' }
    }
    function Assert-PublicApk {
        param([string]$Url, [string]$LocalPath, [string]$DownloadPath)
        $script:events.Add('download-verify')
        if ($script:publishMode -eq 'download-failure') { throw 'simulated download failure' }
    }
    Publish-AndroidRelease $apkKey $signedSnapshot 'fixture-manifest.json' $expectedUrl $downloadPath
    Assert-True (($script:events -join ',') -eq 'apk,download-verify,manifest') 'Publication order does not verify public APK before manifest upload.'
    foreach ($mode in @('upload-failure', 'download-failure')) {
        $script:events.Clear()
        $script:publishMode = $mode
        Assert-Fails { Publish-AndroidRelease $apkKey $signedSnapshot 'fixture-manifest.json' $expectedUrl $downloadPath } 'simulated'
        Assert-True (-not $script:events.Contains('manifest')) 'A failed APK publication advanced the Android manifest.'
        if ($mode -eq 'upload-failure') { Assert-True (-not $script:events.Contains('download-verify')) 'Verification ran after failed upload.' }
    }
    Write-Output 'PASS Android OTA namespace isolation, pinned upload/cache policy, downloaded bytes/hash, explicit APK snapshot, manifest and publication ordering/failures.'
} finally {
    $resolvedFixture = (Resolve-Path -LiteralPath $fixtureRoot).Path
    $resolvedTemp = [System.IO.Path]::GetFullPath([System.IO.Path]::GetTempPath()).TrimEnd('\') + '\'
    if (-not $resolvedFixture.StartsWith($resolvedTemp, [System.StringComparison]::OrdinalIgnoreCase) -or
        [System.IO.Path]::GetFileName($resolvedFixture) -notlike 'seaow-deploy-tests-*') {
        throw "Refusing cleanup outside the test fixture directory: $resolvedFixture"
    }
    Remove-Item -LiteralPath $resolvedFixture -Recurse -Force
}
