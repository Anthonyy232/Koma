$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot

. "$PSScriptRoot\native.ps1"

$previousToolchain = $env:RUSTUP_TOOLCHAIN
Push-Location $root
try {
    & $PSScriptRoot\lint.ps1
    $env:RUSTUP_TOOLCHAIN = Get-ExactToolchain
    foreach ($file in Invoke-Native git ls-files '*.contract' ':(exclude)**/module.contract') {
        Invoke-Exact fmt $file --check
    }
    Invoke-Exact check windows --release
    Invoke-Exact test --target windows
    Invoke-Native bun scripts/benchmark.mjs --check
    foreach ($manifest in 'Cargo.toml', 'tools/peek/Cargo.toml') {
        Invoke-Native cargo fmt --manifest-path $manifest --check
        # Quoted because PowerShell drops a bare -- from a function's arguments.
        Invoke-Native cargo clippy --manifest-path $manifest --locked --all-targets '--' -D warnings
        Invoke-Native cargo test --manifest-path $manifest --locked
    }
} finally {
    $env:RUSTUP_TOOLCHAIN = $previousToolchain
    Pop-Location
}
