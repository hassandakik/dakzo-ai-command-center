[CmdletBinding()]
param(
    [switch]$AuthorizeDownloads
)
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$cacheRoot = Join-Path $PSScriptRoot 'caches'
$npmCache = Join-Path $cacheRoot 'npm'
$cargoHome = Join-Path $cacheRoot 'cargo'
$aptCache = Join-Path $cacheRoot 'apt'
$pipCache = Join-Path $cacheRoot 'pip'

$packageLock = Join-Path $repo 'package-lock.json'
$cargoLock = Join-Path $repo 'src-tauri\Cargo.lock'
if (!(Test-Path -LiteralPath $packageLock -PathType Leaf) -or !(Test-Path -LiteralPath $cargoLock -PathType Leaf)) {
    throw 'LOCKFILES_REQUIRED: package-lock.json and src-tauri/Cargo.lock must both exist.'
}

$packageText = Get-Content -Raw -LiteralPath $packageLock
$npmPackages = @([regex]::Matches($packageText,'(?ms)^    "node_modules/(?<name>[^"]+)": \{(?<body>.*?)(?=^    "|^  \}\s*,?\s*$)') | ForEach-Object {
    $body=$_.Groups['body'].Value
    $version=[regex]::Match($body,'(?m)^      "version": "([^"]+)"').Groups[1].Value
    $url=[regex]::Match($body,'(?m)^      "resolved": "([^"]+)"').Groups[1].Value
    $integrity=[regex]::Match($body,'(?m)^      "integrity": "([^"]+)"').Groups[1].Value
    if($url){[ordered]@{ name=$_.Groups['name'].Value; version=$version; url=$url; integrity=$integrity }}
})
$cargoText = Get-Content -Raw -LiteralPath $cargoLock
$cargoPackages = @([regex]::Matches($cargoText,'(?ms)\[\[package\]\]\s*(?<body>.*?)(?=\r?\n\[\[package\]\]|\z)') | ForEach-Object {
    $body=$_.Groups['body'].Value
    $name=[regex]::Match($body,'(?m)^name = "([^"]+)"').Groups[1].Value
    $version=[regex]::Match($body,'(?m)^version = "([^"]+)"').Groups[1].Value
    $source=[regex]::Match($body,'(?m)^source = "([^"]+)"').Groups[1].Value
    $checksum=[regex]::Match($body,'(?m)^checksum = "([^"]+)"').Groups[1].Value
    if($source){[ordered]@{ name=$name; version=$version; source=$source; url=if($source.StartsWith('registry+')){"https://static.crates.io/crates/$name/$name-$version.crate"}else{$source}; checksum=$checksum }}
})
$aptPackages = @('build-essential','pkg-config','libwebkit2gtk-4.1-dev','libgtk-3-dev','libayatana-appindicator3-dev','librsvg2-dev','libssl-dev','libxdo-dev','patchelf')
# Only the test program and what it needs; pure Python, so every system can fetch it.
$pipPackages = @(
    [ordered]@{ name='pytest'; version='8.4.2'; file='pytest-8.4.2-py3-none-any.whl'; sha256='872f880de3fc3a5bdc88a11b39c9710c3497a547cfa9320bc3c5e62fbf272e79' },
    [ordered]@{ name='iniconfig'; version='2.3.1'; file='iniconfig-2.3.1-py3-none-any.whl'; sha256='9121e2c1fdb355232495be3194c8dfe87ccc2d5dee45947b78e68f499790d7a7' },
    [ordered]@{ name='packaging'; version='26.4'; file='packaging-26.4-py3-none-any.whl'; sha256='81383611a09c1bc0b08b76e0fd5829d7c6824c65b27a6aee339da133f4233ea2' },
    [ordered]@{ name='pluggy'; version='1.7.0'; file='pluggy-1.7.0-py3-none-any.whl'; sha256='7dd7b0d8832ba3cb632c306926ded123429211b83641b35dc5c41ad2d34f9bec' },
    [ordered]@{ name='pygments'; version='2.21.1'; file='pygments-2.21.1-py3-none-any.whl'; sha256='25abec17e464ad42ce80606a0f2f9d9097c59868e168ec41f28620c1d74f15e6' }
)
$installerDownloads = @(
    [ordered]@{ name='NSIS 3.13'; url='https://github.com/tauri-apps/binary-releases/releases/download/nsis-3.13/nsis-3.13.zip'; sha1='DB14F8AF2EA346B786C6AE19343F61AAF5E09B8E' },
    [ordered]@{ name='nsis_tauri_utils 0.5.3'; url='https://github.com/tauri-apps/nsis-tauri-utils/releases/download/nsis_tauri_utils-v0.5.3/nsis_tauri_utils.dll'; sha1='75197FEE3C6A814FE035788D1C34EAD39349B860' }
)
$inventory = [ordered]@{
    downloads_authorized=[bool]$AuthorizeDownloads
    immutable_container_bases=@('docker.io/library/node:24-bookworm-slim@sha256:<owner-verified-linux-amd64-digest>','docker.io/library/rust:<owner-selected-bookworm-toolchain>@sha256:<owner-verified-linux-amd64-digest>','docker.io/library/python:3.12-slim-bookworm@sha256:<owner-verified-linux-amd64-digest>')
    pip=$pipPackages
    npm=$npmPackages
    cargo=$cargoPackages
    tauri_debian_package_closure_roots=$aptPackages
    windows_installer=$installerDownloads
    local_cache_presence=[ordered]@{ npm=(Test-Path -LiteralPath $npmCache); cargo=(Test-Path -LiteralPath $cargoHome); apt=(Test-Path -LiteralPath $aptCache); pip=(Test-Path -LiteralPath $pipCache); nsis=(Test-Path -LiteralPath (Join-Path $env:LOCALAPPDATA 'tauri\NSIS\Bin\makensis.exe')) }
}
$inventory | ConvertTo-Json -Depth 6
if (!$AuthorizeDownloads) {
    Write-Host 'Inventory only. No package, crate, Debian package, toolchain, image, or installer download was attempted.'
    Write-Host 'After authorization: populate caches/apt with the complete Debian bookworm dependency closure above, rerun this script with -AuthorizeDownloads for lockfile caches, then use Build-OfflineImages.ps1 with exact base digests.'
    exit 0
}

if (!(Test-Path -LiteralPath $aptCache -PathType Container) -or !(Get-ChildItem -LiteralPath $aptCache -Filter '*.deb' -File -ErrorAction SilentlyContinue)) {
    throw 'APT_CACHE_MISSING: owner-authorized Debian bookworm .deb closure must be staged in caches/apt before image preparation.'
}
New-Item -ItemType Directory -Force -Path $npmCache,$cargoHome,$pipCache | Out-Null
foreach ($package in $pipPackages) {
    $target = Join-Path $pipCache $package.file
    if (!(Test-Path -LiteralPath $target -PathType Leaf)) {
        $index = Invoke-RestMethod -Uri "https://pypi.org/pypi/$($package.name)/$($package.version)/json"
        $source = @($index.urls | Where-Object { $_.filename -ceq $package.file })
        if ($source.Count -ne 1 -or !$source[0].url.StartsWith('https://files.pythonhosted.org/')) { throw "PIP_PACKAGE_NOT_FOUND: $($package.file)" }
        Invoke-WebRequest -Uri $source[0].url -OutFile $target
    }
    if ((Get-FileHash -LiteralPath $target -Algorithm SHA256).Hash -ne $package.sha256) { Remove-Item -LiteralPath $target -Force; throw "PIP_PACKAGE_CHANGED: $($package.file)" }
}
$priorNpmCache = $env:npm_config_cache
$priorCargoHome = $env:CARGO_HOME
$npmWork = Join-Path ([IO.Path]::GetTempPath()) ('dakzo-npm-cache-' + [guid]::NewGuid().ToString('N'))
try {
    New-Item -ItemType Directory -Path $npmWork | Out-Null
    Copy-Item -LiteralPath (Join-Path $repo 'package.json'),$packageLock -Destination $npmWork
    $env:npm_config_cache = $npmCache
    Push-Location $npmWork
    try {
        & npm.cmd ci --ignore-scripts --prefer-online
        if ($LASTEXITCODE -ne 0) { throw "npm cache preparation failed: $LASTEXITCODE" }
    } finally { Pop-Location }
    $env:CARGO_HOME = $cargoHome
    & cargo fetch --locked --manifest-path (Join-Path $repo 'src-tauri\Cargo.toml')
    if ($LASTEXITCODE -ne 0) { throw "Cargo cache preparation failed: $LASTEXITCODE" }
} finally {
    $env:npm_config_cache = $priorNpmCache
    $env:CARGO_HOME = $priorCargoHome
    if (Test-Path -LiteralPath $npmWork) { Remove-Item -LiteralPath $npmWork -Recurse -Force }
}
