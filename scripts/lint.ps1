$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$failures = @()

. "$PSScriptRoot\native.ps1"

Push-Location $root
try {
    git -c alias.x='!sh .githooks/check-commits' x
    if ($LASTEXITCODE) { $failures += 'commits: see above' }

    $docs = 'AGENTS.md', 'README.md', 'SECURITY.md', '.github/pull_request_template.md'
    $failures += Invoke-Native git ls-files '*.md' '*.mdc' '*.txt' | Where-Object { $_ -notin $docs } |
        ForEach-Object { "${_}: notes, plans and reports stay out of the repo" }

    $patches = Invoke-Native git ls-files patches
    if ("$patches" -ne 'patches/exact-overlay.patch') { $failures += "patches/: one patch, exact-overlay.patch, and Exact's other gaps go upstream" }

    $failures += git grep -n -E 'cfg\(.*(target_os|windows|unix|target_family)|std::os::|windows(_sys)?::' -- data |
        ForEach-Object { "${_}: platform code in the data module" }
    if ($LASTEXITCODE -notin 0, 1) { throw "platform scan: git grep exited with $LASTEXITCODE" }

    $failures += git grep -n -E 'sleep\(' -- data '*.test.contract' |
        ForEach-Object { "${_}: a test that sleeps" }
    if ($LASTEXITCODE -notin 0, 1) { throw "sleep scan: git grep exited with $LASTEXITCODE" }

    $app = (Get-Content -Raw app.json | ConvertFrom-Json).app
    if ($app.id -ne 'com.anthonyla.koma') { $failures += 'app.json: the app id must stay com.anthonyla.koma' }
    if ($app.name -cne 'Koma') { $failures += 'app.json: the app name must stay Koma, which names Koma.exe' }
    $download = 'releases/latest/download/Koma.exe'
    foreach ($file in 'README.md', 'site/index.html') {
        if (-not (Select-String -Quiet -SimpleMatch $download $file)) { $failures += "${file}: no link to $download" }
    }
    if (-not (Select-String -Quiet -SimpleMatch 'dist-windows/Koma.exe' .github/workflows/release.yml)) { $failures += 'release.yml: the release file must stay Koma.exe' }
} finally {
    Pop-Location
}

if ($failures) { throw "lint:`n" + ($failures -join "`n") }
