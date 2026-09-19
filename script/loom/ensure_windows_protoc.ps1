$ErrorActionPreference = "Stop"

if (Get-Command protoc -ErrorAction SilentlyContinue) {
  protoc --version
  exit 0
}

$version = "25.1"
$arch = $env:PROCESSOR_ARCHITECTURE
if ($arch -eq "AMD64" -or $arch -eq "ARM64") {
  $zipName = "protoc-$version-win64.zip"
  $expectedSha256 = "b55901fc748d1679f3a803bdc2a920e1897eb02433c501b5a589ea08c4623844"
} else {
  $zipName = "protoc-$version-win32.zip"
  $expectedSha256 = "1aa69d3635a65991090a469ab030887dadaa07691d6f1405d7687c8dfc0e028f"
}

$toolsRoot = Join-Path (Get-Location) ".ci-tools"
$installRoot = Join-Path $toolsRoot "protoc-$version"
$zipPath = Join-Path $env:TEMP $zipName
$url = "https://github.com/protocolbuffers/protobuf/releases/download/v$version/$zipName"

New-Item -ItemType Directory -Force -Path $toolsRoot | Out-Null
Invoke-WebRequest -Uri $url -OutFile $zipPath
$actualSha256 = (Get-FileHash -Algorithm SHA256 -Path $zipPath).Hash.ToLowerInvariant()
if ($actualSha256 -ne $expectedSha256) {
  throw "Downloaded $zipName SHA256 mismatch. Expected $expectedSha256, got $actualSha256."
}
Expand-Archive -Path $zipPath -DestinationPath $installRoot -Force

$binPath = Join-Path $installRoot "bin"
if ($env:GITHUB_PATH) {
  Add-Content -Path $env:GITHUB_PATH -Value $binPath
}

$env:PATH = "$binPath;$env:PATH"
protoc --version
