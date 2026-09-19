param(
    [switch]$DryRun,
    [switch]$Reverse,
    [string]$TransformsPath = "ops/branding/transforms.toml"
)

$ErrorActionPreference = "Stop"

function Get-RepoRoot {
    $root = (& git rev-parse --show-toplevel)
    if ($LASTEXITCODE -ne 0) {
        throw "Could not resolve git repository root."
    }
    return $root.Trim()
}

function ConvertFrom-SimpleTomlValue {
    param([string]$Value)

    $value = $Value.Trim()
    if ($value -match '^\[(.*)\]$') {
        $inner = $Matches[1]
        return @([regex]::Matches($inner, '"([^"]*)"') | ForEach-Object { $_.Groups[1].Value })
    }
    if ($value -match '^"(.*)"$') {
        return $Matches[1] -replace '\\"', '"'
    }
    if ($value -eq "true") {
        return $true
    }
    if ($value -eq "false") {
        return $false
    }
    return $value
}

function Read-SimpleTomlTables {
    param(
        [string]$Path,
        [string]$TableName
    )

    $tables = @()
    $current = $null
    $currentName = $null

    foreach ($line in Get-Content -Path $Path) {
        $trimmed = $line.Trim()
        if ($trimmed.Length -eq 0 -or $trimmed.StartsWith("#")) {
            continue
        }

        if ($trimmed -match '^\[\[([A-Za-z0-9_-]+)\]\]$') {
            if ($null -ne $current -and $currentName -eq $TableName) {
                $tables += [pscustomobject]$current
            }
            $currentName = $Matches[1]
            $current = @{}
            continue
        }

        if ($null -ne $current -and $trimmed -match '^([A-Za-z0-9_]+)\s*=\s*(.+)$') {
            $current[$Matches[1]] = ConvertFrom-SimpleTomlValue $Matches[2]
        }
    }

    if ($null -ne $current -and $currentName -eq $TableName) {
        $tables += [pscustomobject]$current
    }

    return $tables
}

function ConvertTo-RelativePath {
    param(
        [string]$Root,
        [string]$Path
    )

    $full = [System.IO.Path]::GetFullPath($Path)
    $base = [System.IO.Path]::GetFullPath($Root).TrimEnd([System.IO.Path]::DirectorySeparatorChar) + [System.IO.Path]::DirectorySeparatorChar
    return $full.Substring($base.Length).Replace("\", "/")
}

function Test-GlobMatch {
    param(
        [string]$RelativePath,
        [string]$Pattern
    )

    $normalizedPattern = $Pattern.Replace("\", "/")
    $wildcard = [System.Management.Automation.WildcardPattern]::new(
        $normalizedPattern,
        [System.Management.Automation.WildcardOptions]::IgnoreCase
    )
    return $wildcard.IsMatch($RelativePath)
}

function Get-MatchingFiles {
    param(
        [string]$Root,
        [object]$Rule
    )

    if ($Rule.PSObject.Properties.Name -contains "path") {
        $path = Join-Path $Root $Rule.path
        if (Test-Path -LiteralPath $path -PathType Leaf) {
            return @(Get-Item -LiteralPath $path)
        }
        return @()
    }

    if (-not ($Rule.PSObject.Properties.Name -contains "glob")) {
        return @()
    }

    $glob = $Rule.glob
    $tracked = & git -C $Root ls-files -- $glob
    if ($LASTEXITCODE -ne 0) {
        throw "git ls-files failed for glob: $glob"
    }

    return @($tracked | ForEach-Object {
        $path = Join-Path $Root $_
        if (Test-Path -LiteralPath $path -PathType Leaf) {
            Get-Item -LiteralPath $path
        }
    })
}

function Get-PreserveReason {
    param(
        [string]$Root,
        [string]$FilePath,
        [string]$Content,
        [object[]]$PreserveRules
    )

    $relative = ConvertTo-RelativePath -Root $Root -Path $FilePath
    foreach ($rule in $PreserveRules) {
        $matchesPath = $true
        if ($rule.PSObject.Properties.Name -contains "path") {
            $matchesPath = ($relative -eq $rule.path.Replace("\", "/"))
        } elseif ($rule.PSObject.Properties.Name -contains "glob") {
            $matchesPath = Test-GlobMatch -RelativePath $relative -Pattern $rule.glob
        }

        if (-not $matchesPath) {
            continue
        }

        if ($rule.PSObject.Properties.Name -contains "contains") {
            if ($Content -notlike "*$($rule.contains)*") {
                continue
            }
        }

        if ($rule.PSObject.Properties.Name -contains "reason") {
            return $rule.reason
        }
        return "preserve rule matched"
    }

    return $null
}

$repoRoot = Get-RepoRoot
$transformFile = Join-Path $repoRoot $TransformsPath
if (-not (Test-Path -LiteralPath $transformFile)) {
    throw "Transforms file not found: $transformFile"
}

$preserveRules = @(Read-SimpleTomlTables -Path $transformFile -TableName "preserve")
$fileRules = @(Read-SimpleTomlTables -Path $transformFile -TableName "file_replace")
$regexRules = @(Read-SimpleTomlTables -Path $transformFile -TableName "regex_replace")
$assetRules = @(Read-SimpleTomlTables -Path $transformFile -TableName "asset_swap")

$changed = New-Object System.Collections.Generic.List[string]
$skipped = New-Object System.Collections.Generic.List[string]

foreach ($rule in $fileRules) {
    $needle = if ($Reverse) { $rule.replace_with } else { $rule.contains }
    $replacement = if ($Reverse) { $rule.contains } else { $rule.replace_with }
    foreach ($file in Get-MatchingFiles -Root $repoRoot -Rule $rule) {
        $content = [System.IO.File]::ReadAllText($file.FullName)
        $reason = Get-PreserveReason -Root $repoRoot -FilePath $file.FullName -Content $content -PreserveRules $preserveRules
        if ($reason) {
            $skipped.Add("$(ConvertTo-RelativePath $repoRoot $file.FullName): $reason")
            continue
        }
        $newContent = $content.Replace($needle, $replacement)
        if ($newContent -ne $content) {
            $relative = ConvertTo-RelativePath $repoRoot $file.FullName
            $changed.Add($relative)
            if (-not $DryRun) {
                [System.IO.File]::WriteAllText($file.FullName, $newContent, [System.Text.UTF8Encoding]::new($false))
            }
        }
    }
}

foreach ($rule in $regexRules) {
    $pattern = if ($Reverse -and ($rule.PSObject.Properties.Name -contains "reverse_pattern")) { $rule.reverse_pattern } else { $rule.pattern }
    $replacement = if ($Reverse -and ($rule.PSObject.Properties.Name -contains "reverse_replacement")) { $rule.reverse_replacement } else { $rule.replacement }
    foreach ($file in Get-MatchingFiles -Root $repoRoot -Rule $rule) {
        $content = [System.IO.File]::ReadAllText($file.FullName)
        $reason = Get-PreserveReason -Root $repoRoot -FilePath $file.FullName -Content $content -PreserveRules $preserveRules
        if ($reason) {
            $skipped.Add("$(ConvertTo-RelativePath $repoRoot $file.FullName): $reason")
            continue
        }
        $newContent = [regex]::Replace($content, $pattern, $replacement)
        if ($newContent -ne $content) {
            $relative = ConvertTo-RelativePath $repoRoot $file.FullName
            $changed.Add($relative)
            if (-not $DryRun) {
                [System.IO.File]::WriteAllText($file.FullName, $newContent, [System.Text.UTF8Encoding]::new($false))
            }
        }
    }
}

foreach ($rule in $assetRules) {
    if ($Reverse) {
        continue
    }

    $source = Join-Path $repoRoot $rule.source
    $target = Join-Path $repoRoot $rule.target
    if (-not (Test-Path -LiteralPath $source -PathType Leaf)) {
        throw "Branding asset source not found: $($rule.source)"
    }

    $needsCopy = $true
    if (Test-Path -LiteralPath $target -PathType Leaf) {
        $sourceHash = (Get-FileHash -LiteralPath $source -Algorithm SHA256).Hash
        $targetHash = (Get-FileHash -LiteralPath $target -Algorithm SHA256).Hash
        $needsCopy = $sourceHash -ne $targetHash
    }

    if ($needsCopy) {
        $changed.Add($rule.target)
        if (-not $DryRun) {
            New-Item -ItemType Directory -Force -Path ([System.IO.Path]::GetDirectoryName($target)) | Out-Null
            Copy-Item -LiteralPath $source -Destination $target -Force
        }
    }
}

if ($DryRun) {
    Write-Host "Dry run complete. Files that would change: $($changed.Count)"
} else {
    Write-Host "Branding pass complete. Files changed: $($changed.Count)"
}

foreach ($path in ($changed | Sort-Object -Unique)) {
    Write-Host "  change: $path"
}

if ($skipped.Count -gt 0) {
    Write-Host "Preserved files:"
    foreach ($item in ($skipped | Sort-Object -Unique)) {
        Write-Host "  skip: $item"
    }
}
