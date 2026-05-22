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
        Label = 'Ubuntu 24 base qcow2 image';
        Path = Join-Path $Root 'images/base/ubuntu-24-desktop.qcow2';
        Type = 'Qcow2';
    },
    @{
        Label = 'Fixed shared directory';
        Path = Join-Path $Root 'shared';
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
            Write-Host '       Required: bootable qcow2 VM disk. Docker images, tar archives, and docker-compose services are not valid here.'
        }
    }
}

if ($failed) {
    exit 1
}

Write-Host 'Runtime layout check passed.'
