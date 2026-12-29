$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$exact = Join-Path $root 'vendor\exact'
$commit = [regex]::Match((Get-Content -Raw (Join-Path $root 'exact.mjs')), 'const commit = "([0-9a-f]{40})"').Groups[1].Value
if (-not $commit) { throw 'exact.mjs records no Exact commit' }

. "$PSScriptRoot\native.ps1"

function Get-OverlayPatchId([string]$Path) {
    $OutputEncoding = [Text.UTF8Encoding]::new($false)
    $id = Get-Content -LiteralPath $Path -Encoding UTF8 | git patch-id --verbatim
    if ($LASTEXITCODE) { throw 'Could not identify the Exact overlay patch.' }
    $id
}

git -C $root config --get core.hooksPath | Out-Null
if ($LASTEXITCODE -eq 1) {
    Invoke-Native git -C $root config --local core.hooksPath .githooks
} elseif ($LASTEXITCODE) {
    throw 'Could not read the Git hooks path.'
}

$patch = Join-Path $root 'patches\exact-overlay.patch'
if (-not (Test-Path $exact)) {
    Invoke-Native git init --quiet $exact
    Invoke-Native git -C $exact remote add origin https://github.com/expo/exact.git
}
$head = git -C $exact rev-parse --verify --quiet HEAD
if ($LASTEXITCODE -notin 0, 1) { throw 'Could not read the Exact checkout revision.' }
$changingPin = $head -ne $commit
Invoke-Native git -C $exact diff --cached --exit-code --name-only
$scratch = New-Item -ItemType Directory -Path (Join-Path ([IO.Path]::GetTempPath()) ([guid]::NewGuid()))
try {
    $overlayDiff = Join-Path $scratch 'working.patch'
    Invoke-Native git -C $exact diff --binary "--output=$overlayDiff"
    $overlayId = Get-OverlayPatchId $overlayDiff
    $installedPatch = $patch
    if ($overlayId -and $changingPin) {
        $source = if ((Invoke-Native git -C $root show HEAD:exact.mjs) -match $head) {
            'HEAD'
        } else {
            $update = Invoke-Native git -C $root log -1 --min-parents=1 --format=%H "-S$head" -- exact.mjs
            if ($update) { "$update^" }
        }
        if ($source) {
            Invoke-Native git -C $root "--work-tree=$scratch" restore "--source=$source" --worktree -- patches/exact-overlay.patch
            $installedPatch = Join-Path $scratch 'patches\exact-overlay.patch'
        }
    }
    if ($overlayId -and $overlayId -cne (Get-OverlayPatchId $installedPatch)) {
        throw 'Unexpected edits in vendor/exact. Preserve them before setup.'
    }
    if ($changingPin) {
        Invoke-Native git -C $exact fetch --depth 1 origin $commit
        if ($overlayId) { Invoke-Native git -C $exact apply --reverse $installedPatch }
        Invoke-Native git -C $exact checkout --quiet --detach FETCH_HEAD
    }
} finally {
    Remove-Item -LiteralPath $scratch.FullName -Recurse -Force
}
if (-not $overlayId -or $changingPin) {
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
