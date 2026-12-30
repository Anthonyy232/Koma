$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\native.ps1"

$previousToolchain = $env:RUSTUP_TOOLCHAIN
Push-Location (Split-Path $PSScriptRoot)
$output = Join-Path (Get-Location) 'dist-windows'
$exe = Join-Path $output "$([guid]::NewGuid()).exe"
try {
    $version = (Get-Content -Raw app.json | ConvertFrom-Json).app.version
    if (-not $version) { throw 'app.json has no version' }
    $env:RUSTUP_TOOLCHAIN = Get-ExactToolchain
    Invoke-Native cargo fetch --locked --manifest-path vendor/exact3/Cargo.toml
    Invoke-Exact build windows --release --out $exe
    Invoke-Native $exe --verify

    $info = (Get-Item $exe).VersionInfo
    if ($info.FileVersion -cne $version -or $info.ProductVersion -cne $version) {
        throw "Koma.exe has FileVersion '$($info.FileVersion)' and ProductVersion '$($info.ProductVersion)', expected '$version' for both"
    }
    $destination = Join-Path $output 'Koma.exe'
    if (Test-Path -LiteralPath $destination) {
        [IO.File]::Replace($exe, $destination, [NullString]::Value)
    } else {
        [IO.File]::Move($exe, $destination)
    }
} finally {
    $env:RUSTUP_TOOLCHAIN = $previousToolchain
    Pop-Location
    if (Test-Path -LiteralPath $exe) { Remove-Item -LiteralPath $exe }
}
