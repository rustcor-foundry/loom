param(
    [string]$RepoUrl = "https://github.com/rustcor-foundry/wsky-distiller.git",
    [string]$Ref = "22173a7b3b5bb0548e4b0b25cf09010cb114e3e2",
    [string]$OutputRoot = "app/assets/bundled/wsky-distiller",
    [string]$TargetTriple = ""
)

$ErrorActionPreference = "Stop"

function Resolve-RepoRoot {
    $scriptPath = $PSScriptRoot
    if ([string]::IsNullOrWhiteSpace($scriptPath)) {
        $scriptPath = Split-Path -Parent $MyInvocation.MyCommand.Path
    }

    return (Resolve-Path (Join-Path $scriptPath "..")).Path
}

function Get-PlatformToolDir {
    $rustcInfo = rustc -vV
    $hostLine = $rustcInfo | Where-Object { $_ -like "host:*" } | Select-Object -First 1
    $hostTriple = $hostLine.Substring("host:".Length).Trim()

    switch -Regex ($hostTriple) {
        "^x86_64-pc-windows" { return "windows-x64" }
        "^aarch64-pc-windows" { return "windows-arm64" }
        "^x86_64-apple-darwin" { return "macos-x64" }
        "^aarch64-apple-darwin" { return "macos-arm64" }
        "^x86_64-unknown-linux" { return "linux-x64" }
        "^aarch64-unknown-linux" { return "linux-arm64" }
        default { throw "Unsupported host triple for bundled WSKY Distiller: $hostTriple" }
    }
}

function Copy-IfExists {
    param(
        [string]$Source,
        [string]$Destination
    )

    if (!(Test-Path $Source)) {
        throw "Expected binary was not built: $Source"
    }

    Copy-Item -Path $Source -Destination $Destination -Force
}

$repoRoot = Resolve-RepoRoot
if ([string]::IsNullOrWhiteSpace($TargetTriple)) {
    $TargetTriple = Get-PlatformToolDir
}

$outputDir = Join-Path $repoRoot (Join-Path $OutputRoot $TargetTriple)
New-Item -ItemType Directory -Path $outputDir -Force | Out-Null

$workDir = Join-Path ([System.IO.Path]::GetTempPath()) ("wsky-distiller-" + [System.Guid]::NewGuid())
try {
    git clone --depth 1 $RepoUrl $workDir
    Push-Location $workDir
    git fetch --depth 1 origin $Ref
    git checkout $Ref
    cargo build --release --workspace

    $suffix = ""
    if ($TargetTriple.StartsWith("windows")) {
        $suffix = ".exe"
    }

    Copy-IfExists (Join-Path $workDir "target/release/distill$suffix") (Join-Path $outputDir "distill$suffix")
    Copy-IfExists (Join-Path $workDir "target/release/distill-render$suffix") (Join-Path $outputDir "distill-render$suffix")

    @(
        "repo=$RepoUrl",
        "ref=$Ref",
        "platform=$TargetTriple"
    ) | Set-Content -Path (Join-Path $outputDir "VERSION.txt") -Encoding utf8
} finally {
    Pop-Location -ErrorAction SilentlyContinue
    if (Test-Path $workDir) {
        Remove-Item -Path $workDir -Recurse -Force
    }
}

Write-Host "Bundled WSKY Distiller tools copied to $outputDir"
