$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$exact = Join-Path $root 'vendor\exact'
$commit = [regex]::Match((Get-Content -Raw (Join-Path $root 'exact.mjs')), 'const commit = "([0-9a-f]{40})"').Groups[1].Value
if (-not $commit) { throw 'exact.mjs records no Exact commit' }

. "$PSScriptRoot\native.ps1"

git -C $root config --get core.hooksPath | Out-Null
if ($LASTEXITCODE -eq 1) {
    Invoke-Native git -C $root config --local core.hooksPath .githooks
}

$patch = Join-Path $root 'patches\exact-overlay.patch'
if (-not (Test-Path $exact)) {
    Invoke-Native git init --quiet $exact
    Invoke-Native git -C $exact remote add origin https://github.com/expo/exact.git
}
$ErrorActionPreference = 'Continue'
$head = git -C $exact rev-parse --verify --quiet HEAD
$patched = $false
if ($head -eq $commit) {
    git -C $exact apply --reverse --check $patch 2>&1 | Out-Null
    $patched = $LASTEXITCODE -eq 0 -and @(git -C $exact diff --name-only HEAD).Count -eq @(git -C $exact apply --numstat $patch).Count
}
$ErrorActionPreference = 'Stop'
if (-not $patched) {
    Invoke-Native git -C $exact fetch --depth 1 origin $commit
    Invoke-Native git -C $exact checkout --quiet --force FETCH_HEAD
    Invoke-Native git -C $exact apply --whitespace=nowarn $patch
}

Invoke-Native bun install --cwd $exact --frozen-lockfile
Push-Location $root
try {
    # Exact's generated exact.mjs links .exact/checkout before running any command.
    Invoke-Native bun exact.mjs --help
    Invoke-Native bun install --frozen-lockfile
} finally {
    Pop-Location
}
