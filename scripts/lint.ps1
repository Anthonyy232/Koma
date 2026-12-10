$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$failures = @()

Push-Location $root
try {
    # Through git, for its sh.
    git -c alias.x='!sh .githooks/check-commits' x
    if ($LASTEXITCODE) { $failures += 'commits: see above' }

    $docs = 'AGENTS.md', 'README.md', 'SECURITY.md', '.github/pull_request_template.md'
    $failures += git ls-files '*.md' '*.mdc' '*.txt' | Where-Object { $_ -notin $docs } |
        ForEach-Object { "${_}: notes, plans and reports stay out of the repo" }

    $patches = git ls-files patches
    if ("$patches" -ne 'patches/exact-overlay.patch') { $failures += "patches/: one patch, exact-overlay.patch, and Exact's other gaps go upstream" }

    $failures += git grep -n -E 'cfg\(.*(target_os|windows|unix|target_family)|std::os::|windows(_sys)?::' -- data |
        ForEach-Object { "${_}: platform code in the data module" }
    $failures += git grep -n -E 'sleep\(' -- data '*.test.contract' |
        ForEach-Object { "${_}: a test that sleeps" }

    $app = (Get-Content -Raw app.json | ConvertFrom-Json).app
    if ($app.id -ne 'com.anthonyla.koma') { $failures += 'app.json: the app id must stay com.anthonyla.koma' }
    if ($app.name -cne 'Koma') { $failures += 'app.json: the app name must stay Koma, which names Koma.exe' }
    $download = 'releases/latest/download/Koma.exe'
    foreach ($file in 'README.md', 'site/index.html') {
        if (-not (Select-String -Quiet -SimpleMatch $download $file)) { $failures += "${file}: no link to $download" }
    }
    if (-not (Select-String -Quiet -SimpleMatch 'dist-windows/Koma.exe' .github/workflows/release.yml)) { $failures += 'release.yml: the release file must stay Koma.exe' }

    $failures += git grep -n -E '^\s*(- )?uses:' -- .github | Where-Object { $_ -notmatch 'uses: (\./|[^@\s]+@[0-9a-f]{40} # v\d+\.\d+\.\d+$)' } |
        ForEach-Object { "${_}: pin an action to a full commit SHA and name its full version" }
    $exactBun = [regex]::Match((Get-Content -Raw exact.mjs), '\.bun-(\d+\.\d+\.\d+)/').Groups[1].Value
    if (-not (Select-String -Quiet -SimpleMatch "bun-version: $exactBun" .github/actions/setup/action.yml)) { $failures += "setup action: bun-version must be $exactBun, the one exact.mjs runs" }
    foreach ($workflow in git ls-files .github/workflows) {
        $text = Get-Content -Raw $workflow
        if ([regex]::Matches($text, '(?m)^\s+runs-on:').Count -ne [regex]::Matches($text, '(?m)^\s+timeout-minutes:').Count) { $failures += "${workflow}: every job needs timeout-minutes" }
    }
} finally {
    Pop-Location
}

if ($failures) { throw "lint:`n" + ($failures -join "`n") }
