# Everything a change must pass: the contract tests, then formatting, lints and unit tests.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot

# Windows PowerShell carries on past a failing native command.
function Invoke-Native {
    & $args[0] @($args | Select-Object -Skip 1)
    if ($LASTEXITCODE) { throw "failed: $args" }
}

Push-Location $root
try {
    # Builds Koma first, which also writes the workspace the data crate joins.
    Invoke-Native bun exact.mjs test windows
    foreach ($crate in 'data', 'tools\peek') {
        $manifest = Join-Path $crate 'Cargo.toml'
        Invoke-Native cargo fmt --manifest-path $manifest --check
        # Quoted: PowerShell drops a bare -- from a function's arguments.
        Invoke-Native cargo clippy --manifest-path $manifest --all-targets '--' -D warnings
        Invoke-Native cargo test --manifest-path $manifest
    }
} finally {
    Pop-Location
}
