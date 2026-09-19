#!/usr/bin/env powershell
#
# Bundle the application for release.

Param (
    # Build dev bundles by default.
    [Switch]$DEBUG_BUILD = $False,

    [Alias('check-only')]
    [Switch]$CHECK_ONLY,

    [ValidateSet('local', 'dev', 'preview', 'stable', 'oss')]
    [String]$CHANNEL = 'dev',

    [Alias('release-tag')]
    [String]$RELEASE_TAG = '',
    [String]$FEATURES = 'release_bundle,crash_reporting,gui',

    # Builds only the Loom binary, skips the installer.
    [Switch]$SKIP_BUILD_INSTALLER = $False,
    # Builds only the installer, skips the Loom binary. Use this if the Loom
    # binary has already been built.
    [Switch]$SKIP_BUILD_BINARY = $False,

    [ValidateSet('x64', 'arm64')]
    [String]$ARCH = '',

    # A signtool command for Inno Setup to sign the setup engine and uninstaller.
    # Uses $f as the file placeholder, e.g.:
    #   'signtool.exe sign /fd SHA256 ... $f'
    # When empty, the installer is built without signing.
    [Alias('sign-tool-cmd')]
    [String]$SIGN_TOOL_CMD = ''
)

if ($RELEASE_TAG) {
    $env:GIT_RELEASE_TAG = $RELEASE_TAG
}

# Use provided ARCH parameter if set, otherwise detect from system
if (-not $ARCH) {
    if ($env:PROCESSOR_ARCHITECTURE -eq 'AMD64') {
        $ARCH = 'x64'
    } elseif ($env:PROCESSOR_ARCHITECTURE -eq 'ARM64') {
        $ARCH = 'arm64'
    } else {
        throw "Unsupported processor architecture: $env:PROCESSOR_ARCHITECTURE"
    }
}

if ($ARCH -eq 'arm64') {
    $FILE_ENDING = 'Setup-arm64'
    $PLATFORM_TARGET = 'aarch64-pc-windows-msvc'
    $INSTALLER_ARCH = 'arm64'
} else {
    # If x64, then we just use the filename "LoomSetup.exe" for example.
    $FILE_ENDING = 'Setup'
    $PLATFORM_TARGET = 'x86_64-pc-windows-msvc'
    $INSTALLER_ARCH = 'x64compatible'
}

$ErrorActionPreference = 'Stop'

$WORKSPACE_ROOT_DIR = $(Get-Location).Path
$CARGO_TARGET_DIR = $WORKSPACE_ROOT_DIR + '\target'
$WINDOWS_INSTALLER_DIR = $WORKSPACE_ROOT_DIR + '\script\windows'

function ConvertTo-InnoPath {
    param(
        [Parameter(Mandatory = $true)]
        [String]$Path
    )

    $FullPath = [System.IO.Path]::GetFullPath($Path)
    $System32 = Join-Path $env:WINDIR 'System32'
    if ($FullPath.StartsWith($System32, [System.StringComparison]::OrdinalIgnoreCase)) {
        $RelativePath = $FullPath.Substring($System32.Length).TrimStart('\')
        return Join-Path (Join-Path $env:WINDIR 'Sysnative') $RelativePath
    }

    return $FullPath
}

function Add-GitHubOutput {
    param(
        [Parameter(Mandatory = $true)]
        [String]$Line
    )

    if ($env:GITHUB_OUTPUT) {
        $Utf8NoBom = [System.Text.UTF8Encoding]::new($false)
        [System.IO.File]::AppendAllText($env:GITHUB_OUTPUT, "$Line`n", $Utf8NoBom)
    }
}

if ($DEBUG_BUILD) {
    $CARGO_PROFILE = 'dev'
} elseif (("$CHANNEL" -eq 'local') -or ("$CHANNEL" -eq 'dev')) {
    # For dev bundles, we want to enable debug assertions to
    # catch violations that would otherwise silently pass in
    # a normal release build (e.g. in stable).
    $CARGO_PROFILE = 'rltoda'
} else {
    $CARGO_PROFILE = 'rlto'
}

if ($env:LOOM_WINDOWS_CARGO_PROFILE) {
    Write-Output "Overriding inferred cargo profile $CARGO_PROFILE with $env:LOOM_WINDOWS_CARGO_PROFILE"
    $CARGO_PROFILE = $env:LOOM_WINDOWS_CARGO_PROFILE
}

if ($CARGO_PROFILE -eq 'dev') {
    $CARGO_TARGET_OUTPUT_DIR = "$CARGO_TARGET_DIR" + '\' + $PLATFORM_TARGET + '\debug'
} else {
    $CARGO_TARGET_OUTPUT_DIR = "$CARGO_TARGET_DIR" + '\' + $PLATFORM_TARGET + '\' + "$CARGO_PROFILE"
}
$BUNDLE_ID = "net.rustcor.$app_name"

# Update parameters based on the target release channel.
#
# APP_NAME here must match the value used in Rust as the
# application name; see app/src/channel.rs.
#
# CARGO_BIN is the name of the binary produced by cargo;
# BINARY_NAME is the desired name of the binary in the final package.
if ("$CHANNEL" -eq 'local') {
    $CARGO_BIN = 'warp'
    $BINARY_NAME = 'loom-local.exe'
    $APP_NAME = 'LoomLocal'
    $FEATURES = "$FEATURES,nld_improvements"
} elseif ("$CHANNEL" -eq 'dev') {
    $CARGO_BIN = 'dev'
    $BINARY_NAME = 'loom-dev.exe'
    $APP_NAME = 'LoomDev'
    $FEATURES = "$FEATURES,agent_mode_debug,nld_improvements"
} elseif ("$CHANNEL" -eq 'preview') {
    $CARGO_BIN = 'preview'
    $BINARY_NAME = 'loom-preview.exe'
    $APP_NAME = 'LoomPreview'
    $FEATURES = "$FEATURES,preview_channel,nld_improvements"
} elseif ("$CHANNEL" -eq 'stable') {
    $CARGO_BIN = 'stable'
    $BINARY_NAME = 'loom.exe'
    $APP_NAME = 'Loom'
    # TODO(vorporeal): Remove this once we get tests passing with this default enabled.
    $FEATURES = "$FEATURES,nld_improvements"
} elseif ("$CHANNEL" -eq 'oss') {
    $CARGO_BIN = 'warp-oss'
    $BINARY_NAME = 'loom-oss.exe'
    $APP_NAME = 'LoomOss'
    # The OSS channel does not ship Sentry, so drop the crash_reporting feature
    # (which would otherwise pull in the Sentry SDK as a dependency).
    $FEATURES = 'release_bundle,gui,nld_improvements'
}

$BINARY_PATH = "$CARGO_TARGET_OUTPUT_DIR\$BINARY_NAME"
$BUNDLE_ID = "net.rustcor.$APP_NAME"
$INSTALLER_OUTPUT_DIR = "$WINDOWS_INSTALLER_DIR\Output"
$INSTALLER_NAME = "$($APP_NAME)$($FILE_ENDING)"
$INSTALLER_PATH = "$($INSTALLER_OUTPUT_DIR)\$($INSTALLER_NAME).exe"
$PDB_PATH = "$CARGO_TARGET_OUTPUT_DIR\$CARGO_BIN.pdb"
$PREGENERATED_SETTINGS_SCHEMA = "$CARGO_TARGET_OUTPUT_DIR\bundled-resources\settings_schema.json"

# The CARGO_FULL_PROFILE environment variable is read by the `cargo` build
# script (`app/build.rs`) to determine where to place `conpty.dll`.
if ($DEBUG_BUILD) {
    $env:CARGO_FULL_PROFILE = 'debug'
} else {
    $env:CARGO_FULL_PROFILE = $CARGO_PROFILE
}

# If we only want to check that compilation will succeed, perform the checks
# then exit.  We use this script to invoke `cargo check` to ensure that we are
# using the same feature flags and profile that we would be using in production.
if ($CHECK_ONLY) {
    cargo check -p warp --profile "$CARGO_PROFILE" --bin "$CARGO_BIN" --features "$FEATURES" --target $PLATFORM_TARGET
    if (-Not $?) {
        Write-Error "Failed to verify Loom $CARGO_BIN compilation with profile $CARGO_PROFILE"
        exit 1
    }
    exit 0
}

if (($env:SKIP_SETTINGS_SCHEMA -ne '1') -and (-not $env:BUNDLED_RESOURCES_SETTINGS_SCHEMA_PATH)) {
    Write-Output "Pre-generating settings schema at $PREGENERATED_SETTINGS_SCHEMA"
    New-Item -ItemType Directory -Force -Path (Split-Path -Parent $PREGENERATED_SETTINGS_SCHEMA) | Out-Null

    $SchemaArgs = @(
        'run',
        '--profile',
        $CARGO_PROFILE,
        '--target',
        $PLATFORM_TARGET,
        '--manifest-path',
        (Join-Path $WORKSPACE_ROOT_DIR 'Cargo.toml'),
        '--bin',
        'generate_settings_schema',
        '--'
    )
    if ($CHANNEL) {
        $SchemaArgs += @('--channel', $CHANNEL)
    }
    $SchemaArgs += $PREGENERATED_SETTINGS_SCHEMA

    & cargo @SchemaArgs
    if (-Not $?) {
        Write-Error 'Failed to pre-generate settings schema'
        exit 1
    }
}

if (-Not $SKIP_BUILD_BINARY) {
    Write-Output "Building Loom for channel $CHANNEL and bundle id $BUNDLE_ID"
    $env:CARGO_BIN_NAME = $CHANNEL
    $env:LOOM_APP_NAME = $APP_NAME
    cargo build -p warp --profile "$CARGO_PROFILE" --bin "$CARGO_BIN" --features "$FEATURES" --target $PLATFORM_TARGET
    if (-Not $?) {
        Write-Error "Failed to build Loom $CARGO_BIN binary with profile $CARGO_PROFILE"
        exit 1
    }

    # If we desire an executable name different from the cargo bin, rename it.
    if ("$CARGO_BIN.exe" -ne $BINARY_NAME) {
        $binarySource = "$CARGO_TARGET_OUTPUT_DIR\$CARGO_BIN.exe"
        Write-Output "Renaming executable $CARGO_BIN.exe to $BINARY_NAME"
        Move-Item -Path "$binarySource" -Destination "$BINARY_PATH" -Force
    }
}

if ($SKIP_BUILD_INSTALLER) {
    # If this is being run within a GitHub action, set an output variable with the
    # location of the binary so it can be referenced by subsequent actions.
    if ($env:GITHUB_ACTIONS -eq 'true') {
        Write-Output '::echo::on'
        Add-GitHubOutput "target_profile_dir=$CARGO_TARGET_OUTPUT_DIR"
        Add-GitHubOutput "binary_path=$BINARY_PATH"
        Write-Output '::echo::off'
    }
    exit 0
}

Write-Output "Built for $ARCH with executable at $BINARY_PATH"

# Prepare bundled resources
$BUNDLED_RESOURCES_DIR = "$CARGO_TARGET_OUTPUT_DIR\resources"
Write-Output "Preparing bundled resources..."
$previousBundledResourcesCargoTarget = $env:BUNDLED_RESOURCES_CARGO_TARGET
$previousBundledResourcesSettingsSchemaPath = $env:BUNDLED_RESOURCES_SETTINGS_SCHEMA_PATH
$env:BUNDLED_RESOURCES_CARGO_TARGET = $PLATFORM_TARGET
if (($env:SKIP_SETTINGS_SCHEMA -ne '1') -and (-not $env:BUNDLED_RESOURCES_SETTINGS_SCHEMA_PATH)) {
    $env:BUNDLED_RESOURCES_SETTINGS_SCHEMA_PATH = $PREGENERATED_SETTINGS_SCHEMA
}
$bundledResourcesPrepared = $false
try {
    & "$WINDOWS_INSTALLER_DIR\prepare_bundled_resources.ps1" -DestinationDir "$BUNDLED_RESOURCES_DIR" -Channel "$CHANNEL" -CargoProfile "$CARGO_PROFILE"
    $bundledResourcesPrepared = $?
} finally {
    $env:BUNDLED_RESOURCES_CARGO_TARGET = $previousBundledResourcesCargoTarget
    $env:BUNDLED_RESOURCES_SETTINGS_SCHEMA_PATH = $previousBundledResourcesSettingsSchemaPath
}
if (-Not $bundledResourcesPrepared) {
    Write-Error "Failed to prepare bundled resources"
    exit 1
}

Write-Output 'Building Loom installer'
$INSTALLER_SCRIPT = Join-Path $WINDOWS_INSTALLER_DIR 'windows-installer.iss'
if (-Not (Test-Path -LiteralPath $INSTALLER_SCRIPT -PathType Leaf)) {
    Write-Error "Installer script not found: $INSTALLER_SCRIPT"
    exit 1
}
if (-Not (Test-Path -LiteralPath $BINARY_PATH -PathType Leaf)) {
    Write-Error "Built binary not found: $BINARY_PATH"
    exit 1
}
if (-Not (Test-Path -LiteralPath $BUNDLED_RESOURCES_DIR -PathType Container)) {
    Write-Error "Bundled resources directory not found: $BUNDLED_RESOURCES_DIR"
    exit 1
}
New-Item -ItemType Directory -Force -Path $INSTALLER_OUTPUT_DIR | Out-Null

$ISCC = Get-Command ISCC -ErrorAction Stop
$ISCC_INSTALLER_SCRIPT = ConvertTo-InnoPath $INSTALLER_SCRIPT
$ISCC_INSTALLER_OUTPUT_DIR = ConvertTo-InnoPath $INSTALLER_OUTPUT_DIR
$ISCC_TARGET_PROFILE_DIR = ConvertTo-InnoPath $CARGO_TARGET_OUTPUT_DIR
$ISCC_WORKSPACE_ROOT_DIR = ConvertTo-InnoPath $WORKSPACE_ROOT_DIR
Write-Output "Using Inno Setup compiler at $($ISCC.Source)"
Write-Output "Using Inno Setup script at $ISCC_INSTALLER_SCRIPT"
Write-Output "Writing installer output to $ISCC_INSTALLER_OUTPUT_DIR\$INSTALLER_NAME.exe"
$ISCC_ARGS = @(
    "$ISCC_INSTALLER_SCRIPT",
    "/O$ISCC_INSTALLER_OUTPUT_DIR",
    "/F$INSTALLER_NAME",
    "/DReleaseChannel=$CHANNEL",
    "/DMyAppExeName=$BINARY_NAME",
    "/DTargetProfileDir=$ISCC_TARGET_PROFILE_DIR",
    "/DWorkspaceRoot=$ISCC_WORKSPACE_ROOT_DIR",
    "/DMyAppName=$APP_NAME",
    "/DMyAppVersion=$env:GIT_RELEASE_TAG",
    "/DArch=$ARCH",
    "/DInstallerArch=$INSTALLER_ARCH",
    "/DOutputName=$INSTALLER_NAME"
)
# Also accept the sign tool command via env var
if (-not $SIGN_TOOL_CMD -and $env:SIGN_TOOL_CMD) {
    $SIGN_TOOL_CMD = $env:SIGN_TOOL_CMD
}
if ($SIGN_TOOL_CMD) {
    $ISCC_ARGS += '/DSIGN_TOOL=1'
    $ISCC_ARGS += "/Scodesign=$SIGN_TOOL_CMD"
}
& $ISCC.Source @ISCC_ARGS
if (-Not $?) {
    Write-Error "Failed to build $APP_NAME installer"
    exit 1
}

# If this is being run within a GitHub action, set an output variable with the
# location of the installer so it can be referenced by subsequent actions.
if ($env:GITHUB_ACTIONS -eq 'true') {
    Write-Output '::echo::on'
    $INSTALLER_PATH = $INSTALLER_PATH -replace '\\', '/'
    $BUNDLED_RESOURCES_DIR_OUTPUT = $BUNDLED_RESOURCES_DIR -replace '\\', '/'
    Add-GitHubOutput "installer_path=$INSTALLER_PATH"
    Add-GitHubOutput "pdb_file_path=$PDB_PATH"
    Add-GitHubOutput "bundled_resources_dir=$BUNDLED_RESOURCES_DIR_OUTPUT"
    Write-Output '::echo::off'
}
