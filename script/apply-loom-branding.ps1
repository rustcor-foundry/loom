param(
    [switch]$DryRun,
    [switch]$Reverse,
    [string]$TransformsPath = "ops/branding/transforms.toml"
)

$repoRoot = (& git rev-parse --show-toplevel)
if ($LASTEXITCODE -ne 0) {
    exit $LASTEXITCODE
}

& (Join-Path $repoRoot "ops/branding/apply_loom_branding.ps1") `
    -DryRun:$DryRun `
    -Reverse:$Reverse `
    -TransformsPath $TransformsPath
exit $LASTEXITCODE

