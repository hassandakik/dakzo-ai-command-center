[CmdletBinding()]
param(
    [Parameter(Mandatory)][ValidatePattern('^.+@sha256:[0-9a-f]{64}$')][string]$NodeBase,
    [Parameter(Mandatory)][ValidatePattern('^.+@sha256:[0-9a-f]{64}$')][string]$RustBase,
    # Without it the image for Python projects is left out.
    [ValidatePattern('^.+@sha256:[0-9a-f]{64}$')][string]$PythonBase
)
$ErrorActionPreference = 'Stop'
$caches = @('caches\npm','caches\cargo','caches\apt')
if ($PythonBase) { $caches += 'caches\pip' }
foreach ($cache in $caches) {
    if (!(Test-Path -LiteralPath (Join-Path $PSScriptRoot $cache) -PathType Container)) {
        throw "OFFLINE_CACHE_MISSING: $cache must be prepared first."
    }
}
$linuxRoot = (& wsl.exe --distribution Ubuntu-24.04 --user dakzo -- /usr/bin/wslpath -a $PSScriptRoot).Trim()
if ($LASTEXITCODE -ne 0 -or !$linuxRoot.StartsWith('/')) { throw 'WSL_PATH_TRANSLATION_FAILED' }
$builds = @(
    @{ File='Containerfile.typescript-vite'; Tag='localhost/dakzo/typescript-vite-build:1'; Args=@('--build-arg',"NODE_BASE=$NodeBase") },
    @{ File='Containerfile.rust'; Tag='localhost/dakzo/rust-build:1'; Args=@('--build-arg',"NODE_BASE=$NodeBase",'--build-arg',"RUST_BASE=$RustBase") },
    @{ File='Containerfile.tauri'; Tag='localhost/dakzo/tauri-build:1'; Args=@('--build-arg',"NODE_BASE=$NodeBase",'--build-arg',"RUST_BASE=$RustBase") }
)
if ($PythonBase) {
    $builds += @{ File='Containerfile.python'; Tag='localhost/dakzo/python-build:1'; Args=@('--build-arg',"NODE_BASE=$NodeBase",'--build-arg',"PYTHON_BASE=$PythonBase") }
}
foreach ($build in $builds) {
    $linuxFile = "$linuxRoot/$($build.File)"
    & wsl.exe --distribution Ubuntu-24.04 --user dakzo -- /usr/bin/podman build --pull=never --network=none --file $linuxFile --tag $build.Tag @($build.Args) $linuxRoot
    if ($LASTEXITCODE -ne 0) { throw "Offline image build failed: $($build.Tag)" }
    & wsl.exe --distribution Ubuntu-24.04 --user dakzo -- /usr/bin/podman image inspect --format json $build.Tag
    if ($LASTEXITCODE -ne 0) { throw "Built image identity inspection failed: $($build.Tag)" }
}
