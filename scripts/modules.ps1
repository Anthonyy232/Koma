$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$templates = Join-Path $root 'vendor/exact3/modules/schema/src/local/install'
foreach ($name in 'global-shortcuts', 'screen-capture', 'screenshots') {
    $module = Join-Path $root "modules/$name"
    New-Item -ItemType Directory -Force "$module/windows" | Out-Null
    Copy-Item -LiteralPath "$templates/$name/module.contract" -Destination $module
    Copy-Item -LiteralPath "$templates/$name/lib.rs" -Destination "$module/windows"
}
