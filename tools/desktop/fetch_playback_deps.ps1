# Downloads what the audio engine needs into apps/desktop/shell/playback/
param([switch]$Force)

$ErrorActionPreference = 'Stop'
$root = (Get-Item $PSScriptRoot).Parent.Parent.FullName
$dest = Join-Path $root 'apps\desktop\shell\playback'
$headers = @{ 'User-Agent' = 'seaow-music-build' }
New-Item -ItemType Directory -Force $dest | Out-Null

function Get-Release($repo) { Invoke-RestMethod "https://api.github.com/repos/$repo/releases/latest" -Headers $headers }

# yt-dlp
$ytdlp = Join-Path $dest 'yt-dlp.exe'
if ($Force -or -not (Test-Path $ytdlp)) {
    Write-Host 'Downloading yt-dlp...'
    Invoke-WebRequest 'https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe' -OutFile $ytdlp -Headers $headers
}

# Deno (JavaScript runtime for yt-dlp)
$deno = Join-Path $dest 'deno.exe'
if ($Force -or -not (Test-Path $deno)) {
    Write-Host 'Downloading Deno...'
    $zip = Join-Path ([IO.Path]::GetTempPath()) ('seaow-deno-' + [guid]::NewGuid().ToString('N') + '.zip')
    try {
        Invoke-WebRequest 'https://github.com/denoland/deno/releases/latest/download/deno-x86_64-pc-windows-msvc.zip' -OutFile $zip -Headers $headers
        Expand-Archive $zip $dest -Force
    } finally {
        Remove-Item $zip -Force -ErrorAction SilentlyContinue
    }
}

# libmpv (LGPL)
$dll = Join-Path $dest 'libmpv-2.dll'
if ($Force -or -not (Test-Path $dll)) {
    $release = Get-Release 'zhongfly/mpv-winbuild'
    $asset = $release.assets | Where-Object { $_.name -match '^mpv-dev-lgpl-x86_64-\d.*\.7z$' } | Select-Object -First 1
    if (-not $asset) { throw 'No mpv-dev-lgpl-x86_64 package in the latest release.' }
    $tmp = Join-Path ([IO.Path]::GetTempPath()) ('seaow-mpv-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory $tmp | Out-Null
    try {
        Write-Host "Downloading $($asset.name)..."
        $archive = Join-Path $tmp $asset.name
        Invoke-WebRequest $asset.browser_download_url -OutFile $archive -Headers $headers
        tar -xf $archive -C $tmp
        $found = Get-ChildItem $tmp -Recurse -Filter 'libmpv-2.dll' | Select-Object -First 1
        if (-not $found) { throw 'libmpv-2.dll not found in the package.' }
        Copy-Item $found.FullName $dll -Force
        Set-Content (Join-Path $dest 'libmpv-source.txt') "$($asset.name)`n$($asset.browser_download_url)`nLGPL build; source: https://github.com/mpv-player/mpv"
    } finally {
        Remove-Item $tmp -Recurse -Force -ErrorAction SilentlyContinue
    }
}

Get-ChildItem $dest | Select-Object Name, @{ n = 'MB'; e = { [math]::Round($_.Length / 1MB, 1) } }
