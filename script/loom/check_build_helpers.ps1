$ErrorActionPreference = "Stop"

$repoRoot = Resolve-Path (Join-Path $PSScriptRoot "..\..")
Set-Location $repoRoot

Write-Host "Checking Loom PowerShell build helpers..."

$tokens = $null
$parseErrors = $null
$scripts = Get-ChildItem -Path (Join-Path $repoRoot "script\loom") -Filter "*.ps1" -File

foreach ($script in $scripts) {
    [System.Management.Automation.Language.Parser]::ParseFile(
        $script.FullName,
        [ref]$tokens,
        [ref]$parseErrors
    ) | Out-Null

    if ($parseErrors.Count -gt 0) {
        $messages = $parseErrors | ForEach-Object { "$($script.FullName): $($_.Message)" }
        throw ($messages -join [Environment]::NewLine)
    }
}
