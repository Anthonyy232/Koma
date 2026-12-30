$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot

. "$PSScriptRoot\native.ps1"

$previousToolchain = $env:RUSTUP_TOOLCHAIN
Push-Location $root
try {
    & $PSScriptRoot\lint.ps1
    $env:RUSTUP_TOOLCHAIN = Get-ExactToolchain
    Invoke-Exact check windows --release
    Invoke-Exact test --target windows
    Invoke-Native bun scripts/benchmark.mjs --check
    Invoke-Native cargo fmt --check
    # Quoted because PowerShell drops a bare -- from a function's arguments.
    Invoke-Native cargo clippy --locked --all-targets '--' -D warnings
    Invoke-Native cargo test --locked
} finally {
    $env:RUSTUP_TOOLCHAIN = $previousToolchain
    Pop-Location
}
