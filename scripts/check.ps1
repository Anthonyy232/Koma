# Everything a change must pass: the contract tests, then formatting, lints and unit tests.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot

Push-Location $root
try {
    # Builds Koma first, which also writes the workspace the data crate joins.
    bun exact.mjs test windows
    if ($LASTEXITCODE) { throw 'contract tests failed' }
    foreach ($crate in 'data', 'tools\peek') {
        $manifest = Join-Path $crate 'Cargo.toml'
        cargo fmt --manifest-path $manifest --check
        if ($LASTEXITCODE) { throw "cargo fmt found unformatted code in $crate" }
        cargo clippy --manifest-path $manifest --all-targets -- -D warnings
        if ($LASTEXITCODE) { throw "clippy failed in $crate" }
        cargo test --manifest-path $manifest
        if ($LASTEXITCODE) { throw "unit tests failed in $crate" }
    }
} finally {
    Pop-Location
}
