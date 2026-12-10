$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$exact = Join-Path $root 'vendor\exact'
$commit = [regex]::Match((Get-Content -Raw (Join-Path $root 'exact.mjs')), 'const commit = "([0-9a-f]{40})"').Groups[1].Value
if (-not $commit) { throw 'exact.mjs records no Exact commit' }

# Windows PowerShell carries on past a failing native command.
function Invoke-Native {
    & $args[0] @($args | Select-Object -Skip 1)
    if ($LASTEXITCODE) { throw "failed: $args" }
}

$patch = Join-Path $root 'patches\exact-overlay.patch'
if (-not (Test-Path $exact)) {
    Invoke-Native git init --quiet $exact
    Invoke-Native git -C $exact remote add origin https://github.com/expo/exact.git
}
$ErrorActionPreference = 'Continue'
$head = git -C $exact rev-parse --verify --quiet HEAD
git -C $exact apply --reverse --check $patch 2>&1 | Out-Null
$patched = -not $LASTEXITCODE
$changed = @(git -C $exact diff --name-only HEAD)
$ErrorActionPreference = 'Stop'
# Left as it is when already patched at the commit: rewriting the sources would make Cargo rebuild them.
if ($head -ne $commit -or -not $patched -or $changed.Count -ne @(git -C $exact apply --numstat $patch).Count) {
    Invoke-Native git -C $exact fetch --depth 1 origin $commit
    Invoke-Native git -C $exact checkout --quiet --force FETCH_HEAD
    Invoke-Native git -C $exact apply --whitespace=nowarn $patch
}

Invoke-Native bun install --cwd $exact --frozen-lockfile
Push-Location $root
try {
    # Links .exact/checkout to the checkout, which the packages' paths go through.
    Invoke-Native bun exact.mjs --help
    Invoke-Native bun install --frozen-lockfile
} finally {
    Pop-Location
}
