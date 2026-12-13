# Builds the Windows preview of Nasti (debug, NSIS installer) and runs it.
# Usage: .\script\build_and_run.ps1 [-Build] [-Verify]
#   -Build   build only (the installer lands in .nasti-build\target\debug\bundle\nsis)
#   -Verify  run, and fail unless Nasti is still running after a few seconds
param(
    [switch]$Build,
    [switch]$Verify
)
# Native tools report progress on stderr, which Windows PowerShell 5.1 turns into errors under
# "Stop": failures are read from their exit codes instead.
$ErrorActionPreference = "Continue"

if ([Environment]::OSVersion.Version.Build -lt 22000) {
    Write-Error "The Windows preview of Nasti requires Windows 11."
    exit 1
}

$root = Split-Path -Parent $PSScriptRoot
if (-not $env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR = Join-Path $root ".nasti-build\target" }
if (-not $env:CARGO_INCREMENTAL) { $env:CARGO_INCREMENTAL = "0" }
if (-not $env:CARGO_PROFILE_DEV_DEBUG) { $env:CARGO_PROFILE_DEV_DEBUG = "0" }
$binary = Join-Path $env:CARGO_TARGET_DIR "debug\nasti.exe"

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
    if (-not (Test-Path "node_modules\.bin\tauri.cmd")) {
        pnpm install --frozen-lockfile
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    }
    Push-Location (Join-Path $root "hosts\macos")
    try {
        & (Join-Path $root "node_modules\.bin\tauri.cmd") build --debug --bundles nsis
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    } finally {
        Pop-Location
    }
} finally {
    Pop-Location
}

$installer = Get-ChildItem (Join-Path $env:CARGO_TARGET_DIR "debug\bundle\nsis") -Filter "*-setup.exe" -ErrorAction SilentlyContinue |
    Sort-Object LastWriteTime -Descending | Select-Object -First 1
if (-not (Test-Path $binary) -or -not $installer) {
    Write-Error "The build did not produce Nasti."
    exit 1
}
Write-Output $installer.FullName
if ($Build) { exit 0 }

$process = Start-Process -FilePath $binary -PassThru
if ($Verify) {
    Start-Sleep -Seconds 5
    if ($process.HasExited) {
        Write-Error "Nasti did not stay running."
        exit 1
    }
}
