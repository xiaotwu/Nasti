# Builds Nasti for Windows 11 and its installer, then runs the app.
# Usage: .\script\build_and_run.ps1 [-Build] [-Verify] [-Release]
#   -Build    build only
#   -Verify   run, and fail unless Nasti is still running after a few seconds
#   -Release  optimised build (the default is a debug build)
# The installer lands in .nasti-build\out\Nasti-x64-setup.exe. With TAURI_SIGNING_PRIVATE_KEY
# (and TAURI_SIGNING_PRIVATE_KEY_PASSWORD) set, it is also signed for the in-app updater
# (Nasti-x64-setup.exe.sig next to it).
param(
    [switch]$Build,
    [switch]$Verify,
    [switch]$Release
)
# Native tools report progress on stderr, which Windows PowerShell 5.1 turns into errors under
# "Stop": failures are read from their exit codes instead.
$ErrorActionPreference = "Continue"

if ([Environment]::OSVersion.Version.Build -lt 22000) {
    Write-Error "Nasti for Windows requires Windows 11."
    exit 1
}

$root = Split-Path -Parent $PSScriptRoot
if (-not $env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR = Join-Path $root ".nasti-build\target" }
if (-not $env:CARGO_INCREMENTAL) { $env:CARGO_INCREMENTAL = "0" }
if (-not $env:CARGO_PROFILE_DEV_DEBUG) { $env:CARGO_PROFILE_DEV_DEBUG = "0" }
$profileDir = if ($Release) { "release" } else { "debug" }
$binary = Join-Path $env:CARGO_TARGET_DIR "$profileDir\nasti.exe"
$tauri = Join-Path $root "node_modules\.bin\tauri.cmd"

# Relaunch only the executable built in this run directory.
if (-not $Build) {
    Get-Process -Name nasti -ErrorAction SilentlyContinue |
        Where-Object { $_.Path -eq $binary } |
        Stop-Process -Force
}

# The Tauri build runs `pnpm` itself (beforeBuildCommand), so it has to be on PATH.
if (-not (Get-Command pnpm -ErrorAction SilentlyContinue)) {
    Write-Error "pnpm was not found. Install it first: winget install pnpm.pnpm (or corepack enable)"
    exit 1
}

Push-Location $root
try {
    if (-not (Test-Path $tauri)) {
        pnpm install --frozen-lockfile
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    }

    # 1. The app (Tauri bundling is off on Windows: hosts\windows-setup is the installer).
    Push-Location (Join-Path $root "hosts\macos")
    try {
        $tauriArgs = @("build", "--no-bundle")
        if (-not $Release) { $tauriArgs += "--debug" }
        & $tauri @tauriArgs
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    } finally {
        Pop-Location
    }
    if (-not (Test-Path $binary)) {
        Write-Error "The build did not produce Nasti."
        exit 1
    }

    # 2. What the installer carries: nasti.exe and the bundle resources of tauri.conf.json,
    #    laid out as they are installed.
    $config = Get-Content (Join-Path $root "hosts\macos\src-tauri\tauri.conf.json") -Raw -Encoding UTF8 | ConvertFrom-Json
    $stage = Join-Path $root ".nasti-build\stage\$profileDir"
    if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
    New-Item -ItemType Directory -Force $stage | Out-Null
    Copy-Item $binary $stage
    foreach ($resource in $config.bundle.resources.PSObject.Properties) {
        $source = Join-Path (Join-Path $root "hosts\macos\src-tauri") $resource.Name
        $target = Join-Path $stage $resource.Value
        New-Item -ItemType Directory -Force (Split-Path -Parent $target) | Out-Null
        Copy-Item $source $target
    }

    # 3. The installer, with the stage packed in.
    $env:NASTI_SETUP_STAGE = $stage
    $cargoArgs = @("build", "-p", "nasti-setup")
    if ($Release) { $cargoArgs += "--release" }
    cargo @cargoArgs
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    Remove-Item Env:\NASTI_SETUP_STAGE

    $out = Join-Path $root ".nasti-build\out"
    New-Item -ItemType Directory -Force $out | Out-Null
    $installer = Join-Path $out "Nasti-x64-setup.exe"
    Copy-Item (Join-Path $env:CARGO_TARGET_DIR "$profileDir\nasti-setup.exe") $installer -Force
    Remove-Item "$installer.sig" -ErrorAction SilentlyContinue
    if ($env:TAURI_SIGNING_PRIVATE_KEY) {
        # Bind the signature to the version: Nasti requires it (requireSignedVersion).
        & $tauri signer sign --app-version $config.version $installer
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    }
} finally {
    Pop-Location
}

Write-Output $installer
if ($Build) { exit 0 }

$process = Start-Process -FilePath $binary -PassThru
if ($Verify) {
    Start-Sleep -Seconds 5
    if ($process.HasExited) {
        Write-Error "Nasti did not stay running."
        exit 1
    }
}
