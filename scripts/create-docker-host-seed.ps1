param(
    [string]$Root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path,
    [string]$Oscdimg = (Join-Path $env:LOCALAPPDATA 'Microsoft\WinGet\Links\oscdimg.exe')
)

$ErrorActionPreference = 'Stop'

$seedSource = Join-Path $Root 'support/docker-host-seed'
$seedImage = Join-Path $Root 'images/base/docker-host-seed.iso'
$seedImageDir = Split-Path -Parent $seedImage

if (-not (Test-Path -LiteralPath $Oscdimg -PathType Leaf)) {
    throw "oscdimg.exe not found: $Oscdimg. Install Microsoft.OSCDIMG first."
}

if (-not (Test-Path -LiteralPath (Join-Path $seedSource 'user-data') -PathType Leaf)) {
    throw "cloud-init user-data not found: $seedSource"
}

if (-not (Test-Path -LiteralPath (Join-Path $seedSource 'meta-data') -PathType Leaf)) {
    throw "cloud-init meta-data not found: $seedSource"
}

New-Item -ItemType Directory -Force -Path $seedImageDir | Out-Null

# cloud-init NoCloud requires the cidata volume label and root-level
# user-data/meta-data files. Keeping ISO generation here avoids runtime
# script assembly inside the launcher and avoids manual QEMU edits.
& $Oscdimg -o -j1 -lcidata $seedSource $seedImage | Write-Host

if (-not (Test-Path -LiteralPath $seedImage -PathType Leaf)) {
    throw "Docker Host seed ISO generation failed: $seedImage"
}

Write-Host "Docker Host seed ISO generated: $seedImage"
