$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$exact = Join-Path $root 'vendor\exact3'
$commit = (Get-Content -Raw (Join-Path $root 'exact3.commit')).Trim()
if ($commit -notmatch '^[0-9a-f]{40}$') { throw 'exact3.commit must contain one full commit SHA' }

. "$PSScriptRoot\native.ps1"

git -C $root config --get core.hooksPath | Out-Null
if ($LASTEXITCODE -eq 1) {
    Invoke-Native git -C $root config --local core.hooksPath .githooks
} elseif ($LASTEXITCODE) {
    throw 'Could not read the Git hooks path.'
}

if (-not (Test-Path (Join-Path $exact '.git'))) {
    if (Test-Path $exact) { throw "Cannot set up Exact 3 over a non-Git directory: $exact" }
    New-Item -ItemType Directory -Path $exact | Out-Null
    Invoke-Native git init --quiet $exact
    Invoke-Native git -C $exact remote add origin https://github.com/expo/exact.git
}

Invoke-Native git -C $exact config --local core.longpaths true
$head = git -C $exact rev-parse --verify --quiet HEAD
if ($LASTEXITCODE -notin 0, 1) { throw 'Could not read the Exact 3 checkout revision.' }
if ($head -ne $commit) {
    Invoke-Native git -C $exact fetch --depth 1 origin $commit
    if ($head) {
        $changes = git -C $exact status --porcelain
        if ($LASTEXITCODE) { throw 'Could not check the Exact 3 checkout.' }
        if ($changes) { throw 'vendor/exact3 has local changes. Preserve them before setup.' }
    }
    Invoke-Native git -C $exact checkout --quiet --detach FETCH_HEAD
}
$head = git -C $exact rev-parse --verify HEAD
if ($LASTEXITCODE -or $head -ne $commit) { throw "Exact 3 setup did not reach pinned commit $commit." }

& "$PSScriptRoot\modules.ps1"
if ($LASTEXITCODE) { throw 'Exact 3 module setup failed.' }
Invoke-Native bun install --cwd $exact --frozen-lockfile
Invoke-Native rustup toolchain install (Get-ExactToolchain) --profile minimal --component 'clippy,rustfmt' --target wasm32-unknown-unknown
