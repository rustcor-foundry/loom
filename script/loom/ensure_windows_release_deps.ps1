$ErrorActionPreference = "Stop"

$repoRoot = Resolve-Path (Join-Path $PSScriptRoot "..\..")
Set-Location $repoRoot

function Add-DirectoryToPath {
    param(
        [Parameter(Mandatory = $true)]
        [String]$Directory
    )

    if (-not (Test-Path -LiteralPath $Directory -PathType Container)) {
        return
    }

    $pathParts = $env:PATH -split ';' | Where-Object { $_ }
    if ($pathParts -notcontains $Directory) {
        $env:PATH = "$Directory;$env:PATH"
    }

    if ($env:GITHUB_PATH) {
        $Directory | Out-File -FilePath $env:GITHUB_PATH -Encoding utf8 -Append
    }
}

$cargoBin = Join-Path $HOME ".cargo\bin"
if (Test-Path $cargoBin -PathType Container) {
    Add-DirectoryToPath -Directory $cargoBin
}

if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    throw "cargo is required before installing release dependencies."
}

cargo about --version
if ($LASTEXITCODE -ne 0) {
    Write-Host "Installing cargo release dependencies..."
    cargo install --locked cargo-about@0.9.0 --features cli
    if ($LASTEXITCODE -ne 0) {
        throw "cargo-about installation failed."
    }

    cargo about --version
    if ($LASTEXITCODE -ne 0) {
        throw "cargo-about is not usable after installation."
    }
}

function Find-Iscc {
    $command = Get-Command ISCC -ErrorAction SilentlyContinue
    if ($command) {
        return $command.Source
    }

    $candidatePaths = @(
        (Join-Path ${env:ProgramFiles(x86)} "Inno Setup 6\ISCC.exe"),
        (Join-Path $env:ProgramFiles "Inno Setup 6\ISCC.exe"),
        (Join-Path ${env:ProgramFiles(x86)} "Inno Setup 5\ISCC.exe"),
        (Join-Path $env:ProgramFiles "Inno Setup 5\ISCC.exe")
    )

    foreach ($candidate in $candidatePaths) {
        if ($candidate -and (Test-Path -LiteralPath $candidate -PathType Leaf)) {
            Add-DirectoryToPath -Directory (Split-Path -Parent $candidate)
            return $candidate
        }
    }

    return $null
}

$isccPath = Find-Iscc
if (-not $isccPath) {
    if (Get-Command winget -ErrorAction SilentlyContinue) {
        Write-Host "Installing Inno Setup with winget..."
        winget install --exact --id JRSoftware.InnoSetup --silent --accept-package-agreements --accept-source-agreements
        if ($LASTEXITCODE -ne 0) {
            throw "winget failed to install Inno Setup."
        }
    } elseif (Get-Command choco -ErrorAction SilentlyContinue) {
        Write-Host "Installing Inno Setup with Chocolatey..."
        choco install innosetup -y --no-progress
        if ($LASTEXITCODE -ne 0) {
            throw "Chocolatey failed to install Inno Setup."
        }
    } else {
        throw "Inno Setup command-line compiler (ISCC) is required. Install Inno Setup 6 or add ISCC.exe to PATH."
    }

    $isccPath = Find-Iscc
}

if (-not $isccPath) {
    throw "Inno Setup was installed, but ISCC.exe was not found in the expected install locations."
}

Write-Host "Using Inno Setup compiler at $isccPath"
