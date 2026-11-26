#requires -Version 5.1
<#
.SYNOPSIS
  Build DNG Optimizer and collect a runnable copy in .\release

.DESCRIPTION
  Works with either the MSVC or the GNU Rust toolchain. With the GNU toolchain
  the linker's windres step breaks on paths that contain spaces, so the Rust
  build is performed through a temporary junction without spaces.

  For an installer instead of a portable folder run:
      npx tauri build
#>
[CmdletBinding()]
param([switch]$SkipTests)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $MyInvocation.MyCommand.Path

function Find-Tool([string]$name, [string[]]$fallbacks) {
  $cmd = Get-Command $name -ErrorAction SilentlyContinue
  if ($cmd) { return $cmd.Source }
  foreach ($f in $fallbacks) { if (Test-Path $f) { return $f } }
  return $null
}

$cargo = Find-Tool 'cargo' @("$env:USERPROFILE\.cargo\bin\cargo.exe")
if (-not $cargo) { throw 'Rust (cargo) not found. Install it from https://rustup.rs' }
$env:PATH = "$(Split-Path $cargo);$env:PATH"

if (-not (Get-Command node -ErrorAction SilentlyContinue)) { throw 'Node.js not found.' }

# The GNU target needs a linker on PATH.
if (-not (Find-Tool 'gcc' @())) {
  $wingetRoot = Join-Path $env:LOCALAPPDATA 'Microsoft\WinGet\Packages'
  $candidate = Get-ChildItem $wingetRoot -Recurse -Filter 'gcc.exe' -ErrorAction SilentlyContinue |
    Where-Object { $_.FullName -like '*\bin\gcc.exe' } | Select-Object -First 1
  if ($candidate) {
    $env:PATH = "$($candidate.Directory.FullName);$env:PATH"
    Write-Host "Using MinGW from $($candidate.Directory.FullName)"
  }
}

Push-Location $root
try {
  if (-not (Test-Path 'node_modules')) {
    npm install
    if ($LASTEXITCODE) { throw 'npm install failed' }
  }
  npm run build
  if ($LASTEXITCODE) { throw 'frontend build failed' }

  $buildRoot = $root
  if ($root -match '\s') {
    $buildRoot = Join-Path $env:TEMP 'dng-optimizer-build'
    if (Test-Path $buildRoot) { (Get-Item $buildRoot).Delete() }
    New-Item -ItemType Junction -Path $buildRoot -Target $root | Out-Null
    Write-Host "Building through junction $buildRoot"
  }
  $manifest = Join-Path $buildRoot 'src-tauri\Cargo.toml'

  if (-not $SkipTests) {
    cargo test -p dng-core --manifest-path $manifest --quiet
    if ($LASTEXITCODE) { throw 'core tests failed' }
  }

  cargo build --release --features custom-protocol --manifest-path $manifest
  if ($LASTEXITCODE) { throw 'Rust build failed' }

  $release = Join-Path $buildRoot 'src-tauri\target\release'
  $exe = Join-Path $release 'dng-optimizer.exe'
  if (-not (Test-Path $exe)) { throw "built exe not found: $exe" }

  $outDir = Join-Path $root 'release'
  New-Item -ItemType Directory -Force $outDir | Out-Null
  Copy-Item $exe (Join-Path $outDir 'DNG Optimizer.exe') -Force

  $loader = Get-ChildItem (Join-Path $release 'build\webview2-com-sys') -Recurse -Filter 'WebView2Loader.dll' -ErrorAction SilentlyContinue |
    Where-Object { $_.FullName -like '*\x64\*' } | Select-Object -First 1
  if ($loader) { Copy-Item $loader.FullName $outDir -Force }
  if (Test-Path (Join-Path $root 'README.md')) {
    Copy-Item (Join-Path $root 'README.md') (Join-Path $outDir 'README.md') -Force
  }
  if (Test-Path (Join-Path $root 'docs')) {
    Copy-Item (Join-Path $root 'docs') (Join-Path $outDir 'docs') -Recurse -Force
  }

  # If an installer was produced by `npx tauri build`, keep it beside the exe.
  $setup = Get-ChildItem (Join-Path $release 'bundle\nsis') -Filter '*setup.exe' -ErrorAction SilentlyContinue |
    Select-Object -First 1
  if ($setup) { Copy-Item $setup.FullName $outDir -Force }
  Write-Host "Done: $outDir"
}
finally {
  Pop-Location
}
