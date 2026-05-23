param(
    [string]$Root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
)

$ErrorActionPreference = 'Stop'

function Test-Qcow2Magic {
    param([Parameter(Mandatory)][string]$Path)

    if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) {
        return $false
    }

    $stream = [System.IO.File]::OpenRead($Path)
    try {
        if ($stream.Length -lt 4) {
            return $false
        }

        $buffer = New-Object byte[] 4
        [void]$stream.Read($buffer, 0, 4)
        return $buffer[0] -eq 0x51 -and $buffer[1] -eq 0x46 -and $buffer[2] -eq 0x49 -and $buffer[3] -eq 0xfb
    }
    finally {
        $stream.Dispose()
    }
}

function Test-LoopbackTcpPortAvailable {
    param([Parameter(Mandatory)][int]$Port)

    $listener = $null
    try {
        $listener = [System.Net.Sockets.TcpListener]::new([System.Net.IPAddress]::Parse('127.0.0.1'), $Port)
        $listener.Start()
        return $true
    }
    catch {
        return $false
    }
    finally {
        if ($null -ne $listener) {
            $listener.Stop()
        }
    }
}

$checks = @(
    @{
        Label = 'QEMU executable';
        Path = Join-Path $Root 'runtime/qemu/qemu-system-x86_64.exe';
        Type = 'File';
    },
    @{
        Label = 'qemu-img executable';
        Path = Join-Path $Root 'runtime/qemu/qemu-img.exe';
        Type = 'File';
    },
    @{
        Label = 'Docker Host base qcow2 image';
        Path = Join-Path $Root 'images/base/docker-host.qcow2';
        Type = 'Qcow2';
    },
    @{
        Label = 'docker-compose.yml';
        Path = Join-Path $Root 'docker-compose/docker-compose.yml';
        Type = 'File';
    },
    @{
        Label = 'container image tar directory';
        Path = Join-Path $Root 'docker-compose/images';
        Type = 'Directory';
    },
    @{
        Label = 'Docker volumes directory';
        Path = Join-Path $Root 'docker-compose/volumes';
        Type = 'Directory';
    },
    @{
        Label = 'User overlay directory';
        Path = Join-Path $Root 'images/overlay';
        Type = 'Directory';
    }
)

$failed = $false

foreach ($check in $checks) {
    $ok = switch ($check.Type) {
        'File' { Test-Path -LiteralPath $check.Path -PathType Leaf }
        'Directory' { Test-Path -LiteralPath $check.Path -PathType Container }
        'Qcow2' { Test-Qcow2Magic -Path $check.Path }
        default { $false }
    }

    if ($ok) {
        Write-Host "[OK] $($check.Label): $($check.Path)"
    }
    else {
        $failed = $true
        Write-Host "[FAIL] $($check.Label): $($check.Path)"
        if ($check.Type -eq 'Qcow2') {
            Write-Host '       Required: bootable qcow2 Linux Docker Host VM disk.'
        }
    }
}

$imageTarDir = Join-Path $Root 'docker-compose/images'
if (Test-Path -LiteralPath $imageTarDir -PathType Container) {
    $imageArchives = @(
        Get-ChildItem -LiteralPath $imageTarDir -Filter '*.tar' -File -ErrorAction SilentlyContinue
        Get-ChildItem -LiteralPath $imageTarDir -Filter '*.tar.gz' -File -ErrorAction SilentlyContinue
        Get-ChildItem -LiteralPath $imageTarDir -Filter '*.tgz' -File -ErrorAction SilentlyContinue
    )

    if ($imageArchives.Count -eq 0) {
        $failed = $true
        Write-Host "[FAIL] Docker image archive files: $imageTarDir/*.tar, *.tar.gz, or *.tgz"
    }
    else {
        Write-Host "[OK] Docker image archive files: $($imageArchives.Count)"
    }
}

if (Test-LoopbackTcpPortAvailable -Port 18080) {
    Write-Host '[OK] Web service port: 127.0.0.1:18080'
}
else {
    $failed = $true
    Write-Host '[FAIL] Web service port: 127.0.0.1:18080 is occupied.'
    Write-Host '       Required: QEMU forwards this Windows port to Docker Host port 8080.'
}

if ($failed) {
    exit 1
}

Write-Host 'Runtime layout check passed.'
