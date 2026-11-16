<#
.SYNOPSIS
  Builds Oxitune and packages the installer into dist/.

.DESCRIPTION
  1. cargo build --release -p oxitune          -> target/release/oxitune.exe
  2. cargo build --release -p oxitune-installer -> target/release/oxitune-setup.exe
     (the installer build embeds the freshly built oxitune.exe)
  3. Copies the installer to dist/Oxitune-Setup-<version>.exe and writes
     dist/SHA256SUMS.txt, which the in-app updater uses to verify downloads.

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File scripts/build-installer.ps1
#>
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

$version = (Select-String -Path "Cargo.toml" -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
Write-Host "Building Oxitune $version" -ForegroundColor Cyan

cargo build --release -p oxitune
if ($LASTEXITCODE -ne 0) { throw "app build failed" }
cargo build --release -p oxitune-installer
if ($LASTEXITCODE -ne 0) { throw "installer build failed" }

New-Item -ItemType Directory -Force dist | Out-Null
$name = "Oxitune-Setup-$version.exe"
Copy-Item "target/release/oxitune-setup.exe" "dist/$name" -Force

$hash = (Get-FileHash "dist/$name" -Algorithm SHA256).Hash.ToLower()
# sha256sum format: "<hash> *<file>" (LF line endings, no BOM)
[System.IO.File]::WriteAllText((Join-Path $root "dist/SHA256SUMS.txt"), "$hash *$name`n")

Write-Host "`nDone:" -ForegroundColor Green
Write-Host "  dist/$name"
Write-Host "  dist/SHA256SUMS.txt  ($hash)"
