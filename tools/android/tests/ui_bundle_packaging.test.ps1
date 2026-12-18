$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$repo = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '../../..'))
$buildScript = Join-Path $repo 'tools/android/build_ui_bundle.ps1'
$deployScript = Join-Path $repo 'tools/android/deploy_ui_bundle.ps1'
$fixtureRoot = Join-Path ([IO.Path]::GetTempPath()) ('seaow-ui-fixtures-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $fixtureRoot | Out-Null
$utf8 = New-Object Text.UTF8Encoding($false)
$script:caseCount = 0

function Assert-True([bool]$Condition, [string]$Message) { if (!$Condition) { throw $Message } }
function Assert-Fails([scriptblock]$Action, [string]$Expected) {
    $caught = $null
    try { & $Action | Out-Null } catch { $caught = $_ }
    if (!$caught -or $caught.ToString() -notmatch $Expected) { throw "Expected failure '$Expected'; received '$caught'." }
}
function Case([string]$Name, [scriptblock]$Action) { & $Action; $script:caseCount++; Write-Output "PASS $Name" }
function New-Dir([string]$Name) { $path = Join-Path $fixtureRoot $Name; New-Item -ItemType Directory -Path $path -Force | Out-Null; $path }
function Write-Text([string]$Path, [string]$Text) { New-Item -ItemType Directory -Path ([IO.Path]::GetDirectoryName($Path)) -Force | Out-Null; [IO.File]::WriteAllText($Path, $Text, $utf8) }
function Save-FixtureEnvironment([string[]]$Names) {
    $saved = @{}
    foreach ($name in $Names) {
        $item = Get-Item -LiteralPath ('Env:' + $name) -ErrorAction SilentlyContinue
        $saved[$name] = @{ Exists=($null -ne $item); Value=$(if ($null -ne $item) { $item.Value } else { $null }) }
    }
    $saved
}
function Restore-FixtureEnvironment($Saved) {
    foreach ($name in $Saved.Keys) {
        if (!$Saved[$name].Exists) { Remove-Item -LiteralPath ('Env:' + $name) -ErrorAction SilentlyContinue }
        elseif ($Saved[$name].Value -ceq '') { [Environment]::SetEnvironmentVariable($name, [string]::Empty, 'Process') }
        else { Set-Item -LiteralPath ('Env:' + $name) -Value $Saved[$name].Value }
    }
}
function Read-ChildEnvironment([hashtable]$Expected = @{}) {
    # The child returns presence/comparison booleans only, never environment values.
    $code = @'
const expected = JSON.parse(Buffer.from(process.argv[1], 'base64').toString('utf8'));
const names = ['TAURI_SIGNING_PRIVATE_KEY_PASSWORD','TAURI_SIGNING_PRIVATE_KEY','TAURI_SIGNING_PRIVATE_KEY_PATH','SEAOW_ANDROID_UI_RELEASE_ID','SEAOW_ANDROID_UI_VERSION','PNPM_CONFIG_VERIFY_DEPS_BEFORE_RUN'];
const result = Object.fromEntries(names.map(name => [name, { present: Object.prototype.hasOwnProperty.call(process.env, name), matchesFixture: process.env[name] === expected[name], empty: process.env[name] === '' }]));
console.log(JSON.stringify(result));
'@
    $encoded = [Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes(($Expected | ConvertTo-Json -Compress)))
    $output = & node.exe -e $code $encoded
    if ($LASTEXITCODE -ne 0) { throw 'Child environment probe failed.' }
    $output | ConvertFrom-Json
}
function Import-Functions([string]$Path) {
    $tokens = $null; $errors = $null
    $ast = [Management.Automation.Language.Parser]::ParseFile($Path, [ref]$tokens, [ref]$errors)
    if ($errors.Count) { throw 'PowerShell script has parse errors.' }
    @($ast.FindAll({ param($node) $node -is [Management.Automation.Language.FunctionDefinitionAst] }, $false))
}
# Function bodies are imported verbatim; only the process/network leaf operations are mocked later.
foreach ($definition in @((Import-Functions $buildScript) + (Import-Functions $deployScript))) {
    . ([scriptblock]::Create($definition.Extent.Text))
}

try {
    Case 'release identity, semver and native range are bounded' {
        Assert-UiIdentity 'r16-test-1' 1 '1.2.3-beta.1+test' 1000016 1000019
        foreach ($id in @('', '../release','CAPS','-start','a/b',('a' * 65))) { Assert-Fails { Assert-UiIdentity $id 1 '1.0.0' 1000016 1000016 } 'identity' }
        foreach ($version in @('1.0','v1.0.0','01.0.0','1.0.0-01','1.0.0-','1.0.0+','18446744073709551616.0.0')) { Assert-Fails { Assert-UiIdentity 'r16' 1 $version 1000016 1000016 } 'semver' }
        Assert-Fails { Assert-UiIdentity 'r16' 0 '1.0.0' 1000016 1000016 } 'sequence'
        Assert-Fails { Assert-UiIdentity 'r16' 1 '1.0.0' 0 1000016 } 'range'
        Assert-Fails { Assert-UiIdentity 'r16' 1 '1.0.0' 1000017 1000016 } 'range'
    }
    Case 'build and deploy reject traversals aliases unsafe encodings and native code' {
        foreach ($path in @('index.html','_app/immutable/start-A_B-1.js','worker.mjs','fonts/Music.woff2','cover.avif','fonts/Music.otf','Cover.JPG')) {
            Assert-True ((Test-UiAssetPath $path) -and (Test-UiDeploymentAssetPath $path)) "Valid web asset rejected: $path"
        }
        foreach ($path in @('/index.html','../index.html','x/../index.html','x//index.html','./index.html','C:/file.js','x\file.js','%2e%2e/index.html','x/CON.js','aux/file.js','LPT1.txt','x./file.js','index.html/','file.wasm','lib.so','app.apk','secret.key','file.map',('a' * 101 + '.js'))) {
            Assert-True (!(Test-UiAssetPath $path) -and !(Test-UiDeploymentAssetPath $path)) "Unsafe web path accepted: $path"
        }
    }
    $static = New-Dir 'static'
    Write-Text (Join-Path $static 'index.html') '<html>fixture</html>'
    Write-Text (Join-Path $static '_app/start.js') 'export const fixture = 1;'
    $unsigned = Join-Path $fixtureRoot 'unsigned-release'
    Case 'unsigned fixture build hashes exact UTF8 bytes and cannot produce an active envelope' {
        & $buildScript -ReleaseId 'r16-fixture' -Sequence 17 -UiVersion '1.0.0' -MinNativeVersionCode 1000016 -MaxNativeVersionCode 1000016 -OutputDirectory $unsigned -BuildDirectory $static -NoSign
        $manifest = Get-Content -LiteralPath (Join-Path $unsigned 'manifest.json') -Raw | ConvertFrom-Json
        Assert-True ($manifest.schema -eq 1 -and $manifest.channel -ceq 'android-ui-stable' -and $manifest.package -ceq 'com.seaow.music') 'Wrong manifest scope.'
        Assert-True ($manifest.files.Count -eq 2 -and $manifest.nativeApi -eq 1 -and $manifest.requiredCapabilities[0] -ceq 'seaow-ui-v1') 'Wrong inventory or native capability.'
        Assert-True ($manifest.assetOrigin -ceq 'http://tauri.localhost' -and $manifest.entry -ceq 'index.html') 'Wrong synthetic origin or entry.'
        [UInt64]$sum = 0
        foreach ($file in $manifest.files) {
            $copy = Join-Path $unsigned ('bundle/' + $file.path)
            Assert-True ((Get-FileHash -LiteralPath $copy).Hash.ToLowerInvariant() -ceq $file.sha256) 'Manifest hashes different bytes.'
            Assert-True ((Get-Item -LiteralPath $copy).Length -eq $file.size) 'Manifest size differs.'
            $sum += $file.size
        }
        Assert-True ($sum -eq $manifest.totalSize) 'Wrong total size.'
        Assert-True ([IO.File]::ReadAllBytes((Join-Path $unsigned 'manifest.json'))[0] -eq 123) 'Manifest has a BOM.'
        Assert-True (!(Test-Path -LiteralPath (Join-Path $unsigned 'latest.json'))) 'Unsigned fixture became deployable.'
        $receipt = Get-Content -LiteralPath (Join-Path $unsigned 'build-receipt.json') -Raw | ConvertFrom-Json
        Assert-True (!$receipt.signed -and $receipt.nativeVerificationRequiredBeforeDeployment) 'Unsigned receipt implies verification.'
    }
    Case 'existing output is immutable and input/output cannot overlap' {
        $before = (Get-FileHash -LiteralPath (Join-Path $unsigned 'manifest.json')).Hash
        Assert-Fails { & $buildScript -ReleaseId 'r16-fixture' -Sequence 17 -UiVersion '1.0.0' -MinNativeVersionCode 1000016 -MaxNativeVersionCode 1000016 -OutputDirectory $unsigned -BuildDirectory $static -NoSign } 'already exists'
        Assert-True ((Get-FileHash -LiteralPath (Join-Path $unsigned 'manifest.json')).Hash -ceq $before) 'Collision changed an immutable output.'
        Assert-Fails { & $buildScript -ReleaseId 'r16-fixture' -Sequence 17 -UiVersion '1.0.0' -MinNativeVersionCode 1000016 -MaxNativeVersionCode 1000016 -OutputDirectory (Join-Path $static 'nested-output') -BuildDirectory $static -NoSign } 'separate'
    }
    Case 'asset file count file bytes total bytes entry and reserved names are enforced' {
        $large = New-Dir 'large'; Write-Text (Join-Path $large 'index.html') 'entry'
        $stream = [IO.File]::Create((Join-Path $large 'big.js')); try { $stream.SetLength(8MB + 1) } finally { $stream.Dispose() }
        Assert-Fails { New-UiFileManifest $large (New-Dir 'large-dest') } 'size limit'
        $many = New-Dir 'many'; Write-Text (Join-Path $many 'index.html') 'entry'
        foreach ($i in 1..256) { Write-Text (Join-Path $many "file$i.js") 'x' }
        Assert-Fails { New-UiFileManifest $many (New-Dir 'many-dest') } 'count'
        $total = New-Dir 'total'; Write-Text (Join-Path $total 'index.html') 'entry'
        foreach ($i in 1..5) { $stream = [IO.File]::Create((Join-Path $total "part$i.js")); try { $stream.SetLength(7MB) } finally { $stream.Dispose() } }
        Assert-Fails { New-UiFileManifest $total (New-Dir 'total-dest') } 'total size'
        $empty = New-Dir 'empty'; Write-Text (Join-Path $empty 'index.html') ''
        Assert-Fails { New-UiFileManifest $empty (New-Dir 'empty-dest') } 'index.html'
        $reserved = New-Dir 'reserved'; Write-Text (Join-Path $reserved 'index.html') 'entry'; Write-Text (Join-Path $reserved 'release-manifest.json') '{}'
        Assert-Fails { New-UiFileManifest $reserved (New-Dir 'reserved-dest') } 'reserved'
    }
    Case 'source capture excludes top-level credentials build caches and dependency trees' {
        $source = New-Dir 'source'; $null = New-Dir 'source/src'; $null = New-Dir 'source/static'
        Write-Text (Join-Path $source 'src/app.html') '<html></html>'; Write-Text (Join-Path $source 'package.json') '{}'
        foreach ($relative in @('.env','release.key','.codex/password.dpapi','build/index.html','.svelte-kit/generated.js','node_modules/private.txt')) { Write-Text (Join-Path $source $relative) 'excluded fixture' }
        $snapshot = @(Get-UiInputSnapshot $source)
        Assert-True ($snapshot.Count -eq 2) 'Source snapshot copied private or generated top-level files.'
        Write-Text (Join-Path $source 'src/nested/release.key') 'not a real key'
        Assert-Fails { Get-UiInputSnapshot $source } 'secret'
    }
    Case 'source and bundle capture never follows junctions' {
        $linked = New-Dir 'linked'; $target = New-Dir 'link-target'
        Write-Text (Join-Path $target 'index.html') 'must stay private'
        $junction = Join-Path $linked 'foreign'
        New-Item -ItemType Junction -Path $junction -Target $target | Out-Null
        try { Assert-Fails { Get-UiTreeFiles $linked } 'junctions'; Assert-Fails { Assert-UiContainedFile $linked 'foreign/index.html' } 'junctions' }
        finally { [IO.Directory]::Delete($junction) }
        Assert-True ((Test-Path -LiteralPath (Join-Path $target 'index.html'))) 'Junction cleanup altered target.'
    }
    Case 'snapshot guard detects concurrent edits without restoring older files' {
        Assert-UiSnapshotEqual @([pscustomobject]@{ Path='src/a.ts'; Sha256='a' }) @([pscustomobject]@{ Path='src/a.ts'; Sha256='a' })
        Assert-Fails { Assert-UiSnapshotEqual @([pscustomobject]@{ Path='src/a.ts'; Sha256='a' }) @([pscustomobject]@{ Path='src/a.ts'; Sha256='b' }) } 'changed'
    }
    Case 'isolated build restores environment and working directory on success and failure' {
        $names = @('SEAOW_ANDROID_UI_RELEASE_ID','SEAOW_ANDROID_UI_VERSION','PNPM_CONFIG_VERIFY_DEPS_BEFORE_RUN')
        $saved = Save-FixtureEnvironment $names
        $start = (Get-Location).Path
        function pnpm.cmd {
            $child = Read-ChildEnvironment @{SEAOW_ANDROID_UI_RELEASE_ID='fixture-release';SEAOW_ANDROID_UI_VERSION='1.2.3';PNPM_CONFIG_VERIFY_DEPS_BEFORE_RUN='warn'}
            foreach ($name in $names) { Assert-True ($child.$name.present -and $child.$name.matchesFixture) 'Private build child received the wrong environment.' }
            $global:LASTEXITCODE = $(if ($script:failBuild) { 1 } else { 0 })
        }
        try {
            foreach ($name in $names) { Remove-Item -LiteralPath ('Env:' + $name) -ErrorAction SilentlyContinue }
            foreach ($fail in @($false,$true)) {
                $script:failBuild=$fail
                if ($fail) { Assert-Fails { Invoke-UiPrivateBuild $static 'fixture-release' '1.2.3' } 'build failed' }
                else { Invoke-UiPrivateBuild $static 'fixture-release' '1.2.3' }
                $child=Read-ChildEnvironment
                foreach ($name in $names) { Assert-True (!$child.$name.present) 'Absent build environment variable was recreated empty in a real child.' }
            }
            $expected=@{SEAOW_ANDROID_UI_RELEASE_ID='older-fixture';SEAOW_ANDROID_UI_VERSION='0.1.0';PNPM_CONFIG_VERIFY_DEPS_BEFORE_RUN='fixture-original'}
            foreach ($name in $names) { Set-Item -LiteralPath ('Env:'+$name) -Value $expected[$name] }
            $script:failBuild=$false; Invoke-UiPrivateBuild $static 'fixture-release' '1.2.3'
            $child=Read-ChildEnvironment $expected
            foreach ($name in $names) { Assert-True ($child.$name.present -and $child.$name.matchesFixture) 'An existing build environment value was not restored.' }
            foreach ($name in $names) { [Environment]::SetEnvironmentVariable($name, [string]::Empty, 'Process') }
            $beforeEmpty=Read-ChildEnvironment
            Invoke-UiPrivateBuild $static 'fixture-release' '1.2.3'
            $child=Read-ChildEnvironment
            foreach ($name in $names) { Assert-True ($child.$name.present -eq $beforeEmpty.$name.present -and $child.$name.empty -eq $beforeEmpty.$name.empty) 'Empty/absent build environment semantics changed for this host.' }
            Assert-True ((Get-Location).Path -ceq $start) 'Private build changed caller location.'
        } finally { Restore-FixtureEnvironment $saved }
    }
    Case 'DPAPI signer passes password only in child environment and restores it after failure' {
        Add-Type -AssemblyName System.Security
        $private = New-Dir 'test-signing'; $passwordFile = Join-Path $private 'password.dpapi'; $key = Join-Path $private 'test.key'; $cli = Join-Path $private 'cli.cmd'
        Write-Text $key 'test fixture key, never production'; Write-Text $cli '@exit /b 0'
        [IO.File]::WriteAllBytes($passwordFile, [Security.Cryptography.ProtectedData]::Protect([Text.Encoding]::UTF8.GetBytes('fixture-password'), $null, [Security.Cryptography.DataProtectionScope]::CurrentUser))
        $names=@('TAURI_SIGNING_PRIVATE_KEY_PASSWORD','TAURI_SIGNING_PRIVATE_KEY','TAURI_SIGNING_PRIVATE_KEY_PATH')
        $saved=Save-FixtureEnvironment $names
        try {
            $expected=@{TAURI_SIGNING_PRIVATE_KEY_PASSWORD='parent-fixture';TAURI_SIGNING_PRIVATE_KEY='desktop-test-key';TAURI_SIGNING_PRIVATE_KEY_PATH='desktop-test-path'}
            foreach ($name in $names) { Set-Item -LiteralPath ('Env:' + $name) -Value $expected[$name] }
            function Invoke-UiSignerCli([string]$Cli, [string]$Key, [string]$File) {
                $child=Read-ChildEnvironment @{TAURI_SIGNING_PRIVATE_KEY_PASSWORD='fixture-password'}
                Assert-True ($child.TAURI_SIGNING_PRIVATE_KEY_PASSWORD.present -and $child.TAURI_SIGNING_PRIVATE_KEY_PASSWORD.matchesFixture) 'Signer child did not receive its fixture password.'
                Assert-True (!$child.TAURI_SIGNING_PRIVATE_KEY.present -and !$child.TAURI_SIGNING_PRIVATE_KEY_PATH.present) 'Real child still inherits a competing Desktop key, even if its value is empty.'
                if ($script:failSigner) { throw 'test signer refused' }
                Write-Text "$File.sig" ([Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes("untrusted comment: test fixture`nnot-a-real-signature")))
            }
            $script:failSigner = $false
            $signature = Invoke-UiManifestSigner $cli $key $passwordFile (Join-Path $unsigned 'manifest.json')
            Assert-True ($signature.Length -gt 0) 'Signer did not return the fixture signature.'
            $script:failSigner = $true
            Assert-Fails { Invoke-UiManifestSigner $cli $key $passwordFile (Join-Path $unsigned 'manifest.json') } '^UI signing failed;'
            $child=Read-ChildEnvironment $expected
            foreach ($name in $names) { Assert-True ($child.$name.present -and $child.$name.matchesFixture) 'Signer altered an existing Desktop environment value.' }
            foreach ($name in $names) { Remove-Item -LiteralPath ('Env:'+$name) -ErrorAction SilentlyContinue }
            foreach ($fail in @($false,$true)) {
                $script:failSigner=$fail
                if ($fail) { Assert-Fails { Invoke-UiManifestSigner $cli $key $passwordFile (Join-Path $unsigned 'manifest.json') } '^UI signing failed;' }
                else { $null=Invoke-UiManifestSigner $cli $key $passwordFile (Join-Path $unsigned 'manifest.json') }
                $child=Read-ChildEnvironment
                foreach ($name in $names) { Assert-True (!$child.$name.present) 'An absent signing environment variable became present-empty in a real child.' }
            }
            foreach ($name in $names) { [Environment]::SetEnvironmentVariable($name, [string]::Empty, 'Process') }
            $beforeEmpty=Read-ChildEnvironment
            $script:failSigner=$false; $null=Invoke-UiManifestSigner $cli $key $passwordFile (Join-Path $unsigned 'manifest.json')
            $child=Read-ChildEnvironment
            foreach ($name in $names) { Assert-True ($child.$name.present -eq $beforeEmpty.$name.present -and $child.$name.empty -eq $beforeEmpty.$name.empty) 'Empty/absent signing environment semantics changed for this host.' }
        } finally { Restore-FixtureEnvironment $saved }
    }
    # A receipt-only executable fixture tests the publisher's binding checks, not cryptographic validity.
    $publicKey = Join-Path (New-Dir 'verifier') 'test.pub'; Write-Text $publicKey 'test-only public key'
    $verifier = Join-Path (Split-Path $publicKey) 'verify.cmd'
    Write-Text $verifier "@echo off`r`ntype `"%~dp0receipt.json`"`r`nexit /b 0`r`n"
    $manifestBytes = [IO.File]::ReadAllBytes((Join-Path $unsigned 'manifest.json'))
    $envelope = @{ manifestBase64 = [Convert]::ToBase64String($manifestBytes); signature = 'test-only-not-cryptographic' }
    Write-Text (Join-Path $unsigned 'latest.json') ($envelope | ConvertTo-Json -Compress)
    function Set-VerifierReceipt([bool]$Valid, [string]$HashOverride = '') {
        $hash = (Get-FileHash -LiteralPath (Join-Path $unsigned 'latest.json')).Hash.ToLowerInvariant()
        if ($HashOverride) { $hash = $HashOverride }
        Write-Text (Join-Path (Split-Path $verifier) 'receipt.json') (@{verified=$Valid; envelopeSha256=$hash; manifestSha256=(Get-UiBytesHash $manifestBytes); releaseId='r16-fixture';sequence=17}|ConvertTo-Json -Compress)
    }
    Case 'publisher requires independent signature verification tied to exact envelope bytes' {
        Set-VerifierReceipt $true
        $verified = Invoke-UiNativeVerifier $verifier (Join-Path $unsigned 'latest.json') $publicKey 1000016
        Assert-True $verified.verified 'Fixture verification failed.'
        Set-VerifierReceipt $false
        Assert-Fails { Invoke-UiNativeVerifier $verifier (Join-Path $unsigned 'latest.json') $publicKey 1000016 } 'receipt does not match'
        Set-VerifierReceipt $true ('0' * 64)
        Assert-Fails { Invoke-UiNativeVerifier $verifier (Join-Path $unsigned 'latest.json') $publicKey 1000016 } 'receipt does not match'
        Set-VerifierReceipt $true
        Assert-Fails { Invoke-UiNativeVerifier 'missing-verifier.exe' (Join-Path $unsigned 'latest.json') $publicKey 1000016 } 'missing'
    }
    $publication = New-Dir 'publication'
    Case 'publication pins verified assets and refuses unsigned or tampered input' {
        $script:release = New-UiPublicationSnapshot $unsigned $publication $verifier $publicKey 1000016
        $script:release | Add-Member -NotePropertyName BaselineHash -NotePropertyValue $null
        Write-Text (Join-Path $unsigned 'bundle/index.html') 'modified after snapshot'
        Assert-True ([IO.File]::ReadAllText((Join-Path $publication 'assets/index.html')) -ceq '<html>fixture</html>') 'Publication snapshot follows mutable source.'
        Assert-Fails { New-UiPublicationSnapshot $unsigned (New-Dir 'tampered-publication') $verifier $publicKey 1000016 } 'do not match'
        $noEnvelope = New-Dir 'no-envelope'
        Assert-Fails { New-UiPublicationSnapshot $noEnvelope (New-Dir 'no-envelope-out') $verifier $publicKey 1000016 } 'unsigned'
    }
    Case 'SSH leaf cannot reach APK Windows or a traversal key' {
        $script:sshCalls = @()
        function Invoke-UiSshUpload([string]$Key, [string]$File) { $script:sshCalls += "$Key|$File" }
        Publish-UiR2Object 'updates/android/ui/1/r16-fixture/index.html' 'fixture.html' 'text/html' 'immutable'
        Assert-True ($script:sshCalls.Count -eq 1 -and $script:sshCalls[0] -eq 'updates/android/ui/1/r16-fixture/index.html|fixture.html') 'SSH UI publication lost its scoped upload call.'
        foreach ($key in @('updates/android/latest.json','updates/release/latest.json','updates/android/1.0.16/app.apk','updates/android/ui/1/../latest.json','updates/android/ui/1/r16-fixture/../x.js','updates/android/ui/1/r16-fixture/file.apk','updates/android/ui/1/r16-fixture/a\b.js')) { Assert-Fails { Publish-UiR2Object $key 'fixture' 'x' 'x' } 'outside|Unsafe' }
        Assert-True ($script:sshCalls.Count -eq 1) 'Rejected scope reached SSH upload.'
    }
    Case 'public byte validation downloads HTTPS content and refuses size/hash mismatch' {
        foreach ($url in @('http://cdn.seaow.com/updates/android/ui/1/x','http://music.seaow.com/updates/android/ui/1/x','https://evil.test/updates/android/ui/1/x','https://user@cdn.seaow.com/updates/android/ui/1/x','https://cdn.seaow.com:444/updates/android/ui/1/x','https://cdn.seaow.com/updates/android/latest.json')) { Assert-Fails { Assert-UiPublicUrl $url } 'Unsafe' }
        $script:downloadBytes = [byte[]](1,2,3)
        function Get-UiPublicFile([string]$Url, [string]$Destination) { [IO.File]::WriteAllBytes($Destination, $script:downloadBytes) }
        $local = Join-Path $fixtureRoot 'three.bin'; [IO.File]::WriteAllBytes($local, [byte[]](1,2,3))
        $downloaded = Join-Path $fixtureRoot 'downloaded.bin'
        Assert-UiPublicFile 'https://cdn.seaow.com/updates/android/ui/1/fixture/file.js' $local $downloaded
        Assert-UiPublicFile 'https://music.seaow.com/updates/android/ui/1/fixture/file.js' $local $downloaded
        foreach ($bytes in @([byte[]](1,2), [byte[]](3,2,1))) { $script:downloadBytes=$bytes; Assert-Fails { Assert-UiPublicFile 'https://cdn.seaow.com/updates/android/ui/1/fixture/file.js' $local $downloaded } 'differ' }
    }
    Case 'assets and version envelope are all verified before a noncached pointer write' {
        $publicOrigin = 'https://cdn.seaow.com/'
        $script:events = New-Object 'System.Collections.Generic.List[string]'; $script:mode='success'
        function Get-UiPublicStatus([string]$Url) { if ($script:mode -eq 'collision') { return 200 }; 404 }
        function Publish-UiR2Object([string]$Key, [string]$File, [string]$ContentType, [string]$CacheControl) {
            $script:events.Add("upload:$Key")
            Assert-True ($Key.StartsWith('updates/android/ui/1/', [StringComparison]::Ordinal)) 'Publication escaped the UI namespace.'
            if ($Key -ceq 'updates/android/ui/1/latest.json') { Assert-True ($CacheControl.Contains('no-store') -and $ContentType -ceq 'application/json') 'Pointer can be cached or has wrong MIME.' }
            else { Assert-True ($CacheControl.Contains('immutable')) 'Versioned bytes are not immutable.' }
            if ($script:mode -eq 'upload-failure') { throw 'simulated upload failure' }
        }
        function Assert-UiPublicFile([string]$Url, [string]$Local, [string]$Destination) {
            $script:events.Add('verify:' + ([Uri]$Url).AbsolutePath)
            if ($script:mode -eq 'verify-failure') { throw 'simulated public mismatch' }
        }
        function Assert-UiPointerBaseline($Release) { $script:events.Add('baseline-check'); if ($script:mode -eq 'changed') { throw 'simulated pointer changed' } }
        $keys = @(Publish-UiRelease $script:release)
        Assert-True ($keys.Count -eq 4) 'Missing assets, version envelope or pointer.'
        $pointerIndex = $script:events.IndexOf('upload:updates/android/ui/1/latest.json')
        Assert-True ($pointerIndex -eq 7 -and $script:events[6] -ceq 'baseline-check') 'Pointer was advanced before all uploads/verifications and baseline check.'
        Assert-True ($script:events[$pointerIndex-1] -ceq 'baseline-check' -and $script:events[$pointerIndex-2] -ceq 'verify:/updates/android/ui/1/r16-fixture/release-manifest.json') 'Version manifest was not downloaded before pointer update.'
        Assert-True ($script:events.Count -eq 10) 'Pointer was not verified both normally and uncached.'
        foreach ($mode in @('upload-failure','verify-failure','changed','collision')) {
            $script:mode=$mode; $script:events.Clear()
            Assert-Fails { Publish-UiRelease $script:release } 'simulated|already exists'
            Assert-True (!$script:events.Contains('upload:updates/android/ui/1/latest.json')) 'Failed preparation advanced the pointer.'
        }
    }
    Write-Output "Completed $script:caseCount isolated packaging cases. No app build, upload or publication performed."
} finally {
    # The only recursively removed tree is this freshly created absolute temporary fixture root.
    $resolved = [IO.Path]::GetFullPath($fixtureRoot)
    $tempBase = [IO.Path]::GetFullPath([IO.Path]::GetTempPath()).TrimEnd('\','/') + [IO.Path]::DirectorySeparatorChar
    if (!$resolved.StartsWith($tempBase, [StringComparison]::OrdinalIgnoreCase) -or [IO.Path]::GetFileName($resolved) -notlike 'seaow-ui-fixtures-*') { throw 'Refusing fixture cleanup outside the expected temporary directory.' }
    Remove-Item -LiteralPath $resolved -Recurse -Force
}
