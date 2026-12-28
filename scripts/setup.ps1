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
$head = git -C $exact rev-parse --verify --quiet HEAD
Invoke-Native git -C $exact diff --cached --exit-code --name-only
$overlayDiff = Invoke-Native git -C $exact diff --binary
$changes = $overlayDiff | git patch-id --verbatim
$installedPatch = $patch
$scratch = $null
try {
    if ($changes -and $head -ne $commit) {
        $source = if ((Invoke-Native git -C $root show HEAD:exact.mjs) -match $head) {
            'HEAD'
        } else {
            $update = Invoke-Native git -C $root log -1 --min-parents=1 --format=%H "-S$head" -- exact.mjs
            if ($update) { "$update^" }
        }
        if ($source) {
            $scratch = New-Item -ItemType Directory -Path (Join-Path ([IO.Path]::GetTempPath()) ([guid]::NewGuid()))
            Invoke-Native git -C $root "--work-tree=$scratch" restore "--source=$source" --worktree -- patches/exact-overlay.patch
            $installedPatch = Join-Path $scratch 'patches\exact-overlay.patch'
        }
    }
    if ($changes -and $changes -cne (Get-Content -Encoding UTF8 $installedPatch | git patch-id --verbatim)) {
        throw 'Unexpected edits in vendor/exact. Preserve them before setup.'
    }
    if ($head -ne $commit) {
        Invoke-Native git -C $exact fetch --depth 1 origin $commit
        if ($changes) { Invoke-Native git -C $exact apply --reverse $installedPatch }
        Invoke-Native git -C $exact checkout --quiet --detach FETCH_HEAD
    }
} finally {
    if ($scratch) { Remove-Item -LiteralPath $scratch.FullName -Recurse -Force }
}
if (-not $changes -or $head -ne $commit) {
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
