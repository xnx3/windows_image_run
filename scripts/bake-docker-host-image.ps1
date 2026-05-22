param(
    [string]$Root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path,
    [int]$TimeoutMinutes = 60,
    [string]$VirtualSize = '16G'
)

$ErrorActionPreference = 'Stop'

$qemu = Join-Path $Root 'runtime/qemu/qemu-system-x86_64.exe'
$qemuImg = Join-Path $Root 'runtime/qemu/qemu-img.exe'
$oscdimg = Join-Path $env:LOCALAPPDATA 'Microsoft\WinGet\Links\oscdimg.exe'
$baseImage = Join-Path $Root 'images/base/docker-host.qcow2'
$workDir = Join-Path $Root '.bake/docker-host'
$seedDir = Join-Path $workDir 'seed'
$buildSeed = Join-Path $workDir 'docker-host-build-seed.iso'
$buildImage = Join-Path $workDir 'docker-host-baked.qcow2'
$serialLog = Join-Path $Root 'logs/docker-host-bake-serial.log'
$sourceUserData = Join-Path $Root 'support/docker-host-seed/user-data'
$sourceMetaData = Join-Path $Root 'support/docker-host-seed/meta-data'

foreach ($required in @($qemu, $qemuImg, $oscdimg, $baseImage, $sourceUserData, $sourceMetaData)) {
    if (-not (Test-Path -LiteralPath $required -PathType Leaf)) {
        throw "Required file not found: $required"
    }
}

New-Item -ItemType Directory -Force -Path $workDir, $seedDir, (Split-Path -Parent $serialLog) | Out-Null
Remove-Item -LiteralPath $buildSeed, $buildImage -Force -ErrorAction SilentlyContinue
Copy-Item -LiteralPath $baseImage -Destination $buildImage -Force
@"
instance-id: windows-image-run-docker-host-bake-$(Get-Date -Format 'yyyyMMddHHmmss')
local-hostname: windows-image-run
"@ | Set-Content -LiteralPath (Join-Path $seedDir 'meta-data') -Encoding ascii
Copy-Item -LiteralPath $sourceUserData -Destination (Join-Path $seedDir 'user-data') -Force

Add-Content -LiteralPath (Join-Path $seedDir 'user-data') -Value @'

power_state:
  delay: now
  mode: poweroff
  message: Docker Host bake complete
  timeout: 120
  condition: true
'@

& $qemuImg resize $buildImage $VirtualSize | Write-Host

# Build-only seed. It installs Docker and the runtime service into a copy of
# docker-host.qcow2, then powers the VM off. The launcher never depends on
# this ISO at user runtime.
& $oscdimg -o -j1 -lcidata $seedDir $buildSeed | Write-Host

$qemuArgs = @(
    '-machine', 'accel=tcg',
    '-smp', '2',
    '-m', '4096',
    '-netdev', 'user,id=net0',
    '-device', 'virtio-net-pci,netdev=net0',
    '-drive', "file=$buildImage,if=virtio,format=qcow2,cache=writeback",
    '-drive', "file=$buildSeed,media=cdrom,readonly=on",
    '-serial', "file:$serialLog",
    '-display', 'none',
    '-no-reboot'
)

$process = Start-Process -FilePath $qemu -ArgumentList $qemuArgs -PassThru -WindowStyle Hidden
$finished = $process.WaitForExit($TimeoutMinutes * 60 * 1000)
if (-not $finished) {
    Stop-Process -Id $process.Id -Force
    throw "Docker Host bake timed out after $TimeoutMinutes minutes. Serial log: $serialLog"
}

if ($process.ExitCode -ne 0) {
    throw "Docker Host bake failed with exit code $($process.ExitCode). Serial log: $serialLog"
}

& $qemuImg info $buildImage | Write-Host
Copy-Item -LiteralPath $buildImage -Destination $baseImage -Force

Write-Host "Docker Host image baked: $baseImage"
Write-Host "Serial log: $serialLog"
