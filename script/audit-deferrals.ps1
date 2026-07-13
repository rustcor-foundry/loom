param(
    [string]$DeferralsPath = "ops/upstream-intake/deferrals.toml",
    [string]$BaseRef = "HEAD",
    [string]$UpstreamRef = "upstream/master",
    [int]$StaleAfterDays = 30,
    [switch]$FailOnFindings
)

$repoRoot = (& git rev-parse --show-toplevel)
if ($LASTEXITCODE -ne 0) {
    exit $LASTEXITCODE
}

& (Join-Path $repoRoot "ops/upstream-intake/audit_deferrals.ps1") `
    -DeferralsPath $DeferralsPath `
    -BaseRef $BaseRef `
    -UpstreamRef $UpstreamRef `
    -StaleAfterDays $StaleAfterDays `
    -FailOnFindings:$FailOnFindings
exit $LASTEXITCODE

