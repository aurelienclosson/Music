# Classifies repository changes into Android OTA UI-only vs native store release.
param(
    [string]$Base,
    [string]$Head = 'HEAD',
    [string[]]$Files,
    [switch]$Json
)

$ErrorActionPreference = 'Stop'
$scriptPath = Join-Path $PSScriptRoot 'classify_android_release.mjs'
$nodeArgs = @($scriptPath)
if ($Base) { $nodeArgs += @('--base', $Base, '--head', $Head) }
if ($Files -and $Files.Count -gt 0) { $nodeArgs += @('--files', ($Files -join ',')) }
if ($Json) { $nodeArgs += '--json' }

& node @nodeArgs
exit $LASTEXITCODE
