$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot

. "$PSScriptRoot\native.ps1"

$previousBin = $env:EXACT_WINDOWS_BIN
Push-Location $root
try {
    & $PSScriptRoot\lint.ps1
    $env:EXACT_WINDOWS_BIN = $null
    Invoke-Native bun exact.mjs test windows
    Invoke-Native bun scripts/benchmark.mjs --check
    Invoke-Native bun exact.mjs test rust
    $manifest = 'tools\peek\Cargo.toml'
    Invoke-Native cargo fmt --manifest-path $manifest --check
    # Quoted: PowerShell drops a bare -- from a function's arguments.
    Invoke-Native cargo clippy --manifest-path $manifest --all-targets '--' -D warnings
    Invoke-Native cargo test --manifest-path $manifest
} finally {
    $env:EXACT_WINDOWS_BIN = $previousBin
    Pop-Location
}
