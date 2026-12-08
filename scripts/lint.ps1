# The repo's rules that a machine can check. -Base: the commit the branch left, whose later commits are checked.
# -Message: a commit message file, checked alone, for the commit-msg hook.
param([string]$Base = $env:LINT_BASE, [string]$Title = $env:PR_TITLE, [string]$Message)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$failures = @()

$subject = '^((feat|fix|refactor|perf|test|docs|style|build|ci|chore)(\([a-z0-9-]+\))?|merge): [^A-Z\s].*[^.\s]$'
$attribution = 'co-authored-by:.*(claude|copilot|cursor|codex|gemini|\bai\b)|generated (with|by)|noreply@anthropic'
function Test-Subject([string]$text, [string]$where) {
    if ($text -cnotmatch $subject) { "${where}: '$text' is not 'type: summary' or 'type(scope): summary', lowercase, with no full stop" }
    if ($text.Length -gt 72) { "${where}: '$text' is over 72 characters" }
}
function Test-Message([string[]]$lines, [string]$where) {
    Test-Subject $lines[0] $where
    if ($lines -join "`n" -match $attribution) { "${where}: names an AI as an author" }
}
if ($Message) {
    $failures += Test-Message (Get-Content $Message) 'commit message'
    if ($failures) { throw "lint:`n" + ($failures -join "`n") }
    return
}

Push-Location $root
try {
    if (-not $Base) { $Base = 'origin/main' }
    # A force push leaves nothing of what it replaced.
    git rev-parse --verify --quiet "$Base^{commit}" | Out-Null
    if ($LASTEXITCODE) { $Base = 'HEAD~1' }
    # Dependabot words its own.
    $commits = git log --no-merges --author='^(?!dependabot)' --perl-regexp --format=%H "$Base..HEAD"
    foreach ($commit in $commits) { $failures += Test-Message (git log -1 --format=%B $commit) $commit.Substring(0, 7) }
    if ($Title) { $failures += Test-Subject $Title 'pull request title' }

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
