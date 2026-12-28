$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\native.ps1"

$previousVersion = $env:EXACT_VERSION
Push-Location (Split-Path $PSScriptRoot)
try {
    $version = (Get-Content -Raw app.json | ConvertFrom-Json).version
    if (-not $version) { throw 'app.json has no version' }
    $env:EXACT_VERSION = $version
    Invoke-Native bun exact.mjs windows --release --out dist-windows

    $embedded = (Get-Content -Raw dist-windows/compat.json | ConvertFrom-Json).embedded
    if ($embedded.version -cne $version) {
        throw "Built Koma $($embedded.version), expected $version"
    }
    if ($embedded.trust -cne 'production') { throw 'Expected a production build of Koma' }

    $info = (Get-Item dist-windows/Koma.exe).VersionInfo
    if ($info.FileVersion -cne $version -or $info.ProductVersion -cne $version) {
        throw "Koma.exe has FileVersion '$($info.FileVersion)' and ProductVersion '$($info.ProductVersion)', expected '$version' for both"
    }

    $build = (Get-Content -Raw dist-windows/receipt.json | ConvertFrom-Json).build
    if ($build.products.Count -ne 1 -or $build.products[0].path -cne 'Koma.exe') {
        throw 'The Windows release must ship as Koma.exe alone'
    }
    if ((Get-FileHash dist-windows/Koma.exe).Hash -ne $build.products[0].sha256 -or
        (Get-FileHash dist-windows/compat.json).Hash -ne $build.compatSha256) {
        throw 'Koma.exe or its metadata differs from the build receipt'
    }
} finally {
    $env:EXACT_VERSION = $previousVersion
    Pop-Location
}
