[CmdletBinding(SupportsShouldProcess = $true)]
param(
    [switch]$RustAnalyzerOnly,
    [switch]$IncludeWasm,
    [switch]$KeepDebug,
    [switch]$KeepRelease
)

<#
.SYNOPSIS
Removes Loom build artifacts from the local Cargo target directory.

.DESCRIPTION
Prunes repo-local Rust build output after QA or upgrade passes. By default it
removes the common heavy artifact trees and leaves wasm output alone unless you
explicitly include it. If a file is locked, the script warns and reports what
still remains under target.

.EXAMPLE
./script/loom/clean_build_artifacts.ps1 -WhatIf

.EXAMPLE
./script/loom/clean_build_artifacts.ps1 -KeepDebug

.EXAMPLE
./script/loom/clean_build_artifacts.ps1 -RustAnalyzerOnly
#>

$ErrorActionPreference = "Stop"

$repoRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$targetDir = Join-Path $repoRoot "target"

function Format-Size {
    param(
        [Parameter(Mandatory = $true)]
        [int64]$Bytes
    )

    if ($Bytes -ge 1GB) {
        return "{0:N2} GB" -f ($Bytes / 1GB)
    }
    if ($Bytes -ge 1MB) {
        return "{0:N2} MB" -f ($Bytes / 1MB)
    }
    return "{0:N0} bytes" -f $Bytes
}

function Get-PathSizeBytes {
    param(
        [Parameter(Mandatory = $true)]
        [string]$Path
    )

    if (-not (Test-Path -LiteralPath $Path)) {
        return 0
    }

    $sum = (Get-ChildItem -LiteralPath $Path -File -Recurse -Force -ErrorAction SilentlyContinue |
        Measure-Object -Property Length -Sum).Sum
    if ($null -eq $sum) {
        return 0
    }

    return [int64]$sum
}

if (-not (Test-Path -LiteralPath $targetDir)) {
    Write-Host "No target directory found at $targetDir"
    exit 0
}

$pathsToRemove = New-Object System.Collections.Generic.List[string]

if ($RustAnalyzerOnly) {
    $rustAnalyzerTarget = Join-Path $targetDir "rust-analyzer"
    if (Test-Path -LiteralPath $rustAnalyzerTarget) {
        $pathsToRemove.Add($rustAnalyzerTarget)
    }
} else {
    if (-not $KeepDebug) {
        $debugTarget = Join-Path $targetDir "debug"
        if (Test-Path -LiteralPath $debugTarget) {
            $pathsToRemove.Add($debugTarget)
        }
    }

    if (-not $KeepRelease) {
        $releaseTarget = Join-Path $targetDir "release"
        if (Test-Path -LiteralPath $releaseTarget) {
            $pathsToRemove.Add($releaseTarget)
        }
    }

    foreach ($name in @("rust-analyzer", "rlto", "rltoda", "x86_64-pc-windows-msvc", "tmp")) {
        $candidate = Join-Path $targetDir $name
        if (Test-Path -LiteralPath $candidate) {
            $pathsToRemove.Add($candidate)
        }
    }

    if ($IncludeWasm) {
        $wasmTarget = Join-Path $targetDir "wasm32-unknown-unknown"
        if (Test-Path -LiteralPath $wasmTarget) {
            $pathsToRemove.Add($wasmTarget)
        }
    }

    if (-not $KeepDebug -and -not $KeepRelease -and -not $IncludeWasm) {
        $remainingEntries = Get-ChildItem -LiteralPath $targetDir -Force -ErrorAction SilentlyContinue |
            Where-Object { $_.PSIsContainer -and $_.Name -eq "wasm32-unknown-unknown" }
        if (-not $remainingEntries) {
            $pathsToRemove.Add($targetDir)
        }
    }
}

$pathsToRemove = $pathsToRemove |
    Sort-Object Length -Descending -Unique |
    Where-Object { Test-Path -LiteralPath $_ }

$removeTargetRoot = $false
if ($pathsToRemove -contains $targetDir) {
    $removeTargetRoot = $true
    $pathsToRemove = @(Get-ChildItem -LiteralPath $targetDir -Force -ErrorAction SilentlyContinue |
        ForEach-Object { $_.FullName })
}

if (-not $pathsToRemove) {
    Write-Host "No matching build artifacts found to remove."
    exit 0
}

$totalBytes = 0
foreach ($path in $pathsToRemove) {
    $sizeBytes = Get-PathSizeBytes -Path $path
    $totalBytes += $sizeBytes
    Write-Host ("Removing {0} ({1})" -f $path, (Format-Size -Bytes $sizeBytes))
}

foreach ($path in $pathsToRemove) {
    if ($PSCmdlet.ShouldProcess($path, "Remove build artifacts")) {
        try {
            Remove-Item -LiteralPath $path -Recurse -Force -ErrorAction Stop
        } catch {
            Write-Warning ("Could not remove {0}: {1}" -f $path, $_.Exception.Message)
        }
    }
}

if ($removeTargetRoot -and (Test-Path -LiteralPath $targetDir)) {
    $remainingEntries = Get-ChildItem -LiteralPath $targetDir -Force -ErrorAction SilentlyContinue
    if (-not $remainingEntries) {
        if ($PSCmdlet.ShouldProcess($targetDir, "Remove empty target directory")) {
            Remove-Item -LiteralPath $targetDir -Force -ErrorAction SilentlyContinue
        }
    }
}

Write-Host ("Freed approximately {0}" -f (Format-Size -Bytes $totalBytes))

if (Test-Path -LiteralPath $targetDir) {
    $remainingBytes = Get-PathSizeBytes -Path $targetDir
    $remainingEntries = Get-ChildItem -LiteralPath $targetDir -Force -ErrorAction SilentlyContinue |
        Select-Object -ExpandProperty Name
    if ($remainingEntries) {
        Write-Warning (
            "Build artifacts remain under {0} ({1}): {2}" -f
            $targetDir,
            (Format-Size -Bytes $remainingBytes),
            ($remainingEntries -join ", ")
        )
    }
}