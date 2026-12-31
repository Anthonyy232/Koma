# Windows PowerShell carries on past a failing native command.
function Invoke-Native {
    & $args[0] @($args | Select-Object -Skip 1)
    if ($LASTEXITCODE) { throw "failed: $args" }
}

function Get-ExactToolchain {
    $pin = Join-Path $PSScriptRoot '..\vendor\exact3\rust-toolchain.toml'
    $version = [regex]::Match((Get-Content -Raw $pin), 'channel\s*=\s*"([^"]+)"').Groups[1].Value
    if (-not $version) { throw 'Exact 3 has no pinned Rust toolchain' }
    $version
}

function Invoke-Exact {
    $root = Split-Path $PSScriptRoot
    Invoke-Native cargo run --locked --manifest-path (Join-Path $root 'vendor\exact3\cli\Cargo.toml') '--' @args
}
