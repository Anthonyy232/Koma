# The repo's rules that a machine can check. The commit rules are in .githooks.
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

    # Koma's storage and login item are keyed by the id; the README and the site link to the file by name.
    if ((Get-Content -Raw app.json | ConvertFrom-Json).app.id -ne 'com.anthonyla.koma') { $failures += 'app.json: the app id must stay com.anthonyla.koma' }
    $download = 'releases/latest/download/Koma.exe'
    foreach ($file in 'README.md', 'site/index.html') {
        if (-not (Select-String -Quiet -SimpleMatch $download $file)) { $failures += "${file}: no link to $download" }
    }
    if (-not (Select-String -Quiet -SimpleMatch 'dist-windows/Koma.exe' .github/workflows/release.yml)) { $failures += 'release.yml: the release file must stay Koma.exe' }
} finally {
    Pop-Location
}

if ($failures) { throw "lint:`n" + ($failures -join "`n") }
