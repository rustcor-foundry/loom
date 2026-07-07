param(
    [string]$BaseRef = "HEAD",
    [string]$UpstreamRef = "upstream/master",
    [string]$UpstreamUrl = "https://github.com/warpdotdev/warp.git",
    [string]$UpstreamBaselineRef = "",
    [string]$OutputPath = "",
    [string]$BriefOutputPath = "",
    [switch]$BriefOnly,
    [switch]$Fetch,
    [switch]$SkipUpstreamSync
)

$repoRoot = (& git rev-parse --show-toplevel)
if ($LASTEXITCODE -ne 0) {
    exit $LASTEXITCODE
}

$scriptPath = Join-Path $repoRoot "ops/upstream-intake/intake_report.ps1"
$arguments = @{
    BaseRef = $BaseRef
    UpstreamRef = $UpstreamRef
    UpstreamUrl = $UpstreamUrl
}

if ($OutputPath) {
    $arguments.OutputPath = $OutputPath
}
if ($UpstreamBaselineRef) {
    $arguments.UpstreamBaselineRef = $UpstreamBaselineRef
}
if ($BriefOutputPath) {
    $arguments.BriefOutputPath = $BriefOutputPath
}
if ($BriefOnly) {
    $arguments.BriefOnly = $true
}
if ($Fetch) {
    $arguments.Fetch = $true
}
if ($SkipUpstreamSync) {
    $arguments.SkipUpstreamSync = $true
}

& $scriptPath @arguments
exit $LASTEXITCODE
