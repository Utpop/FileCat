param(
    [switch]$SkipTests
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

if (-not $SkipTests) {
    cargo +nightly test -p filecat-gpui
    if ($LASTEXITCODE -ne 0) { throw "cargo test failed ($LASTEXITCODE)" }
}

cargo +nightly build --release -p filecat-gpui
if ($LASTEXITCODE -ne 0) { throw "cargo release build failed ($LASTEXITCODE)" }

$version = (Select-String -Path "Cargo.toml" -Pattern '^version = "([^"]+)"').Matches[0].Groups[1].Value
$exe = Join-Path $root "target\release\FileCat.exe"
if (-not (Test-Path $exe)) { throw "missing release binary: $exe" }

$outDir = Join-Path $root "dist\gpui"
New-Item -ItemType Directory -Path $outDir -Force | Out-Null
$stage = Join-Path $outDir "stage"
if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
New-Item -ItemType Directory -Path $stage -Force | Out-Null
Copy-Item $exe (Join-Path $stage "FileCat.exe")
Copy-Item (Join-Path $root "crates\filecat-gpui\README.md") (Join-Path $stage "README.md")

$zip = Join-Path $outDir "FileCat-$version-gpui-win64.zip"
if (Test-Path $zip) { Remove-Item $zip -Force }
Compress-Archive -Path (Join-Path $stage "*") -DestinationPath $zip -CompressionLevel Optimal
Remove-Item $stage -Recurse -Force

$hash = Get-FileHash $zip -Algorithm SHA256
Write-Host "zip: $zip ($([math]::Round((Get-Item $zip).Length / 1MB, 2)) MB)"
Write-Host "sha256: $($hash.Hash)"
