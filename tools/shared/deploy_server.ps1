# Deploy the self-hosted Seaow service stack (Caddy + seaowweb + seaowupdates + seaowtogether + seaowapi)
# over SSH + Docker Compose (requires SEAOW_DEPLOY_USER and SEAOW_DEPLOY_HOST).
param(
    [string]$DeployUser = $env:SEAOW_DEPLOY_USER,
    [string]$DeployHost = $env:SEAOW_DEPLOY_HOST,
    [switch]$SyncInstaller
)

$ErrorActionPreference = 'Stop'
if ([string]::IsNullOrWhiteSpace($DeployUser) -or [string]::IsNullOrWhiteSpace($DeployHost)) {
    throw 'SEAOW_DEPLOY_USER and SEAOW_DEPLOY_HOST must be set (or passed via -DeployUser / -DeployHost).'
}
$root = (Get-Item $PSScriptRoot).Parent.Parent.FullName
Set-Location $root

$target = "${DeployUser}@${DeployHost}"
$archive = Join-Path ([IO.Path]::GetTempPath()) ('seaowstack-' + [guid]::NewGuid().ToString('N') + '.tgz')

try {
    Write-Host 'Packaging services/ (api, together, updates, web, stack)...' -ForegroundColor Cyan
    & tar.exe --exclude=node_modules --exclude=build -czf $archive services/web services/updates services/together services/api services/stack
    if ($LASTEXITCODE -ne 0) { throw 'Failed to create server archive.' }

    Write-Host "Uploading to ${target}:/opt/seaow/stack ..." -ForegroundColor Cyan
    & scp.exe -q -o BatchMode=yes -o ConnectTimeout=15 $archive "${target}:/tmp/seaowstack.tgz"
    if ($LASTEXITCODE -ne 0) { throw 'SCP upload to target host failed.' }

    if ($SyncInstaller) {
        & scp.exe -q -o BatchMode=yes -o ConnectTimeout=15 'apps/desktop/assets/linux/install.sh' "${target}:/opt/seaow/updates/install.sh"
        if ($LASTEXITCODE -ne 0) { throw 'Failed to sync install.sh.' }
    }

    & ssh.exe -o BatchMode=yes -o ConnectTimeout=15 $target 'set -eu; mkdir -p /opt/seaow/stack; tar -xzf /tmp/seaowstack.tgz -C /opt/seaow/stack; rm -f /tmp/seaowstack.tgz; cd /opt/seaow/stack/services/stack; docker compose up -d --build; docker compose ps'
    if ($LASTEXITCODE -ne 0) { throw 'Docker Compose redeployment failed on target host.' }

    Write-Host "Seaow service stack deployed and healthy on ${target}." -ForegroundColor Green
} finally {
    if (Test-Path -LiteralPath $archive) { Remove-Item -LiteralPath $archive -Force }
}
