param(
    [switch]$Build,
    [switch]$NoLogs,
    [string[]]$AppArgs = @()
)

$ErrorActionPreference = "Stop"

$repoRoot = Resolve-Path (Join-Path $PSScriptRoot "..\..")
Set-Location $repoRoot

$channelConfig = Get-Command warp-channel-config -ErrorAction SilentlyContinue
if ($channelConfig) {
    $binaryName = "warp.exe"
    $channelName = "Loom Local"
    $installedName = "loom-local.exe"
    $reason = "warp-channel-config is available"
} else {
    $binaryName = "warp-oss.exe"
    $channelName = "Loom OSS"
    $installedName = "loom-oss.exe"
    $reason = "warp-channel-config is not available"
}

$binaryPath = Join-Path $repoRoot "target\debug\$binaryName"

Write-Host "Selected $channelName Cargo debug binary: $binaryName"
Write-Host "Installed Windows executable for this channel: $installedName"
Write-Host "Reason: $reason"

if ($Build -or -not (Test-Path $binaryPath)) {
    $bin = [System.IO.Path]::GetFileNameWithoutExtension($binaryName)
    Write-Host "Building cargo target: $bin"
    cargo build -p warp --bin $bin
}

if (-not (Test-Path $binaryPath)) {
    throw "Expected debug binary was not found: $binaryPath"
}

$startInfo = @{
    FilePath = $binaryPath
    WorkingDirectory = $repoRoot
    PassThru = $true
}

if (-not $NoLogs) {
    $outLog = Join-Path $repoRoot "target\debug\loom-debug-out.log"
    $errLog = Join-Path $repoRoot "target\debug\loom-debug-err.log"
    $startInfo.RedirectStandardOutput = $outLog
    $startInfo.RedirectStandardError = $errLog
    Write-Host "stdout: $outLog"
    Write-Host "stderr: $errLog"
}

if ($AppArgs.Count -gt 0) {
    $startInfo.ArgumentList = $AppArgs
}

$process = Start-Process @startInfo
Start-Sleep -Seconds 2

if (Get-Process -Id $process.Id -ErrorAction SilentlyContinue) {
    Write-Host "Started $binaryName with PID $($process.Id)."
} else {
    Write-Host "$binaryName exited during startup."
    if (-not $NoLogs -and (Test-Path $errLog)) {
        Get-Content $errLog -Tail 80
    }
}
