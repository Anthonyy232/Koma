$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot

# Windows PowerShell carries on past a failing native command.
function Invoke-Native {
    & $args[0] @($args | Select-Object -Skip 1)
    if ($LASTEXITCODE) { throw "failed: $args" }
}

Push-Location $root
try {
    & $PSScriptRoot\lint.ps1
    Invoke-Native bun exact.mjs test windows
    Invoke-Native bun exact.mjs test rust
    # Its own workspace, which test rust doesn't reach.
    $manifest = 'tools\peek\Cargo.toml'
    Invoke-Native cargo fmt --manifest-path $manifest --check
    # Quoted: PowerShell drops a bare -- from a function's arguments.
    Invoke-Native cargo clippy --manifest-path $manifest --all-targets '--' -D warnings
    Invoke-Native cargo test --manifest-path $manifest
} finally {
    Pop-Location
}
