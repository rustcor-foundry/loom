param(
    [Parameter(Mandatory = $true, Position = 0)]
    [string]$Version,

    [switch]$DryRun,
    [switch]$CheckOnly
)

$ErrorActionPreference = "Stop"

if ($DryRun -and $CheckOnly) {
    throw "Use either -DryRun or -CheckOnly, not both."
}

function Normalize-Version {
    param([string]$RawVersion)

    $trimmed = $RawVersion.Trim()
    if ($trimmed.StartsWith("v")) {
        $trimmed = $trimmed.Substring(1)
    }

    if ($trimmed -notmatch '^\d+\.\d+\.\d+$') {
        throw "Version must be semantic numeric form like 0.1.1 or v0.1.1."
    }

    return $trimmed
}

function Replace-RequiredRegex {
    param(
        [string]$Text,
        [string]$Pattern,
        [string]$Replacement,
        [string]$Description
    )

    if (-not [regex]::IsMatch($Text, $Pattern)) {
        throw "Could not find version target: $Description"
    }

    return [regex]::Replace($Text, $Pattern, $Replacement, 1)
}

function Update-TextFile {
    param(
        [string]$RepoRoot,
        [string]$RelativePath,
        [scriptblock]$Transform,
        [System.Collections.Generic.List[string]]$ChangedFiles
    )

    $path = Join-Path $RepoRoot $RelativePath
    if (-not (Test-Path -LiteralPath $path)) {
        throw "Expected version file does not exist: $RelativePath"
    }

    $original = [System.IO.File]::ReadAllText($path)
    $updated = & $Transform $original

    if ($updated -ne $original) {
        $ChangedFiles.Add($RelativePath)
        if (-not $DryRun -and -not $CheckOnly) {
            $utf8NoBom = [System.Text.UTF8Encoding]::new($false)
            [System.IO.File]::WriteAllText($path, $updated, $utf8NoBom)
        }
    }
}

$versionNumber = Normalize-Version $Version
$releaseTag = "v$versionNumber"

$repoRoot = (& git rev-parse --show-toplevel).Trim()
if ($LASTEXITCODE -ne 0 -or -not $repoRoot) {
    throw "Could not resolve repository root."
}

$changedFiles = [System.Collections.Generic.List[string]]::new()

$updates = @(
    @{
        Path = "app/Cargo.toml"
        Transform = { param($text)
            Replace-RequiredRegex $text '(?m)^version = "[^"]+"' "version = `"$versionNumber`"" "app/Cargo.toml package version"
        }
    },
    @{
        Path = "Cargo.lock"
        Transform = { param($text)
            Replace-RequiredRegex $text '(?s)(\[\[package\]\]\r?\nname = "warp"\r?\nversion = ")[^"]+(")' "`${1}$versionNumber`${2}" "Cargo.lock warp package version"
        }
    },
    @{
        Path = "app/build.rs"
        Transform = { param($text)
            Replace-RequiredRegex $text 'env::var\("GIT_RELEASE_TAG"\)\.unwrap_or\("v[^"]+"\.to_owned\(\)\)' "env::var(`"GIT_RELEASE_TAG`").unwrap_or(`"$releaseTag`".to_owned())" "app/build.rs default release tag"
        }
    },
    @{
        Path = "app/src/settings_view/about_page.rs"
        Transform = { param($text)
            Replace-RequiredRegex $text 'const LOOM_DEVELOPMENT_VERSION: &str = "v[^"]+";' "const LOOM_DEVELOPMENT_VERSION: &str = `"$releaseTag`";" "About page development version"
        }
    },
    @{
        Path = ".gitea/workflows/release-build.yml"
        Transform = { param($text)
            Replace-RequiredRegex $text '(?s)(release_tag:\s*\r?\n\s+description:[^\r\n]+\r?\n\s+required:\s+true\r?\n\s+default:\s*)v[^\r\n]+' "`${1}$releaseTag" "Gitea release build tag input default"
        }
    },
    @{
        Path = "script/windows/windows-installer.iss"
        Transform = { param($text)
            Replace-RequiredRegex $text '#define MyAppVersion "[^"]+"' "#define MyAppVersion `"$versionNumber`"" "Windows installer default version"
        }
    },
    @{
        Path = "README.md"
        Transform = { param($text)
            Replace-RequiredRegex $text 'Current(?: development)? release: `v[^`]+`.' "Current release: ``$releaseTag``." "root README release version"
        }
    },
    @{
        Path = "docs/README.md"
        Transform = { param($text)
            Replace-RequiredRegex $text 'Current development release: `v[^`]+`.' "Current development release: ``$releaseTag``." "docs README development release"
        }
    },
    @{
        Path = "docs/development/gitea-ci.md"
        Transform = { param($text)
            Replace-RequiredRegex $text 'release tag\s+\(default `v[^`]+`\)' "release tag`n  (default ``$releaseTag``)" "Gitea CI release artifact version"
        }
    },
    @{
        Path = "script/windows/README.md"
        Transform = { param($text)
            Replace-RequiredRegex $text '\* `MyAppVersion` \(default: `[^`]+`\)' "* ``MyAppVersion`` (default: ``$versionNumber``)" "Windows README installer version"
        }
    },
    @{
        Path = "app/assets/resources/mac/CLI-Info.plist"
        Transform = { param($text)
            Replace-RequiredRegex $text '(?s)(<key>CFBundleShortVersionString</key>\s*<string>)[^<]+(</string>)' "`${1}$versionNumber`${2}" "macOS CLI plist version"
        }
    },
    @{
        Path = "app/src/bin/local.rs"
        Transform = { param($text)
            Replace-RequiredRegex $text '(?s)(<key>CFBundleShortVersionString</key>\s*<string>)[^<]+(</string>)' "`${1}$versionNumber`${2}" "embedded local macOS plist version"
        }
    },
    @{
        Path = "app/src/bin/oss.rs"
        Transform = { param($text)
            Replace-RequiredRegex $text '(?s)(<key>CFBundleShortVersionString</key>\s*<string>)[^<]+(</string>)' "`${1}$versionNumber`${2}" "embedded OSS macOS plist version"
        }
    }
)

foreach ($update in $updates) {
    Update-TextFile -RepoRoot $repoRoot -RelativePath $update.Path -Transform $update.Transform -ChangedFiles $changedFiles
}

if ($changedFiles.Count -eq 0) {
    Write-Host "Loom version is already $releaseTag across known release surfaces."
} elseif ($DryRun) {
    Write-Host "Dry run: would update Loom version to $releaseTag in $($changedFiles.Count) files:"
    $changedFiles | ForEach-Object { Write-Host "  $_" }
} elseif ($CheckOnly) {
    Write-Host "Version check failed. $($changedFiles.Count) files are not set to ${releaseTag}:"
    $changedFiles | ForEach-Object { Write-Host "  $_" }
    exit 1
} else {
    Write-Host "Updated Loom version to $releaseTag in $($changedFiles.Count) files:"
    $changedFiles | ForEach-Object { Write-Host "  $_" }
    Write-Host "Remember to add a changelog entry for the release/version bump."
}
