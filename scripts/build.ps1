$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\native.ps1"

$previousToolchain = $env:RUSTUP_TOOLCHAIN
Push-Location (Split-Path $PSScriptRoot)
try {
    $version = (Get-Content -Raw app.json | ConvertFrom-Json).app.version
    if (-not $version) { throw 'app.json has no version' }
    $env:RUSTUP_TOOLCHAIN = Get-ExactToolchain
    Invoke-Native cargo fetch --locked --manifest-path vendor/exact3/Cargo.toml
    Invoke-Exact build windows --release --out dist-windows/Koma.exe

    $exe = Join-Path (Get-Location) 'dist-windows\Koma.exe'
    Invoke-Native $exe --verify

    $info = (Get-Item $exe).VersionInfo
    if ($info.FileVersion -cne $version -or $info.ProductVersion -cne $version) {
        throw "Koma.exe has FileVersion '$($info.FileVersion)' and ProductVersion '$($info.ProductVersion)', expected '$version' for both"
    }
} finally {
    $env:RUSTUP_TOOLCHAIN = $previousToolchain
    Pop-Location
}
