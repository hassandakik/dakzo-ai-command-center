[CmdletBinding()]
param(
    [switch]$SkipInstaller,
    [switch]$LiveSelfDevelopment,
    [switch]$LocalOnlyConfirmed,
    [switch]$AuthorizePrerequisiteDownloads,
    [ValidatePattern('^$|^.+@sha256:[0-9a-f]{64}$')][string]$NodeBase = '',
    [ValidatePattern('^$|^.+@sha256:[0-9a-f]{64}$')][string]$RustBase = '',
    [ValidatePattern('^[A-Za-z0-9._:-]{1,64}$')][string]$Model = 'qwen2.5-coder:3b'
)
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$manifest = Join-Path $repo 'src-tauri\Cargo.toml'

function Invoke-OwnerStep([string]$Label,[scriptblock]$Action) {
    Write-Host "`n=== $Label ==="
    & $Action
    if ($LASTEXITCODE -ne 0) { throw "$Label failed with exit code $LASTEXITCODE." }
}

function Test-LoopbackOllama {
    if (!$LocalOnlyConfirmed) { throw 'Live self-development requires -LocalOnlyConfirmed after verifying cloud routing is disabled.' }
    $listeners = @(Get-NetTCPConnection -State Listen -LocalPort 11434 -ErrorAction Stop)
    if (!$listeners -or @($listeners | Where-Object { $_.LocalAddress -notin @('127.0.0.1','::1') }).Count) { throw 'Ollama must listen only on 127.0.0.1 or ::1.' }
    foreach ($listener in $listeners) { if ((Get-Process -Id $listener.OwningProcess -ErrorAction Stop).ProcessName -ine 'ollama') { throw 'An unexpected process owns port 11434.' } }
    $models = Invoke-RestMethod -Method Get -Uri 'http://127.0.0.1:11434/api/tags' -TimeoutSec 5
    if (!@($models.models | Where-Object { $_.name -ceq $Model })) { throw "Required installed Ollama model is missing: $Model. No model was downloaded." }
}

function Get-ProfilePrerequisites {
    & wsl.exe --distribution Ubuntu-24.04 --user dakzo -- /usr/bin/podman --version *> $null
    if ($LASTEXITCODE -ne 0) {
        Write-Warning 'WSL2/PODMAN_OWNER_ACCESS_UNAVAILABLE: could not enter Ubuntu-24.04 as dakzo and execute /usr/bin/podman. No image identity was inferred.'
        return @('docker.io/library/node:24-bookworm-slim','localhost/dakzo/typescript-vite-build:1','localhost/dakzo/rust-build:1','localhost/dakzo/tauri-build:1')
    }
    $images = @(
        'docker.io/library/node:24-bookworm-slim',
        'localhost/dakzo/typescript-vite-build:1',
        'localhost/dakzo/rust-build:1',
        'localhost/dakzo/tauri-build:1'
    )
    $missing = @()
    foreach ($image in $images) {
        $raw = & wsl.exe --distribution Ubuntu-24.04 --user dakzo -- /usr/bin/podman image inspect --format json $image 2>$null
        if ($LASTEXITCODE -ne 0) { $missing += $image; continue }
        try {
            $records = @($raw -join "`n" | ConvertFrom-Json)
            $record = $records[0]
            $repository = $image -replace ':[^/:]+$',''
            if ($image -like 'docker.io/library/node:*') { $profile = 'NODE_VERSION=24.23.0' }
            elseif ($image -like '*typescript-vite*') { $profile = 'DAKZO_PROFILE=typescript-vite-v1' }
            elseif ($image -like '*rust-build*') { $profile = 'DAKZO_PROFILE=rust-v1' }
            else { $profile = 'DAKZO_PROFILE=tauri-v1' }
            $repoDigestBound = @($record.RepoDigests | Where-Object { $_ -match ('^' + [regex]::Escape($repository) + '@sha256:[0-9a-f]{64}$') }).Count -eq 1
            $localManifestBound = $repository.StartsWith('localhost/dakzo/') -and $record.Digest -match '^sha256:[0-9a-f]{64}$'
            $digestBound = $repoDigestBound -or $localManifestBound
            $identityBound = $record.Id -match '^sha256:[0-9a-f]{64}$'
            $platformBound = $record.Os -ceq 'linux' -and $record.Architecture -ceq 'amd64'
            $profileBound = @($record.Config.Env | Where-Object { $_ -ceq $profile }).Count -eq 1
            if (!$digestBound -or !$identityBound -or !$platformBound -or !$profileBound) { $missing += $image }
        } catch { $missing += $image }
    }
    return $missing
}

function New-DisposableSelfDevelopmentCopy {
    $sessionRoot = Join-Path ([IO.Path]::GetTempPath()) ('dakzo-phase4-selfdev-' + [guid]::NewGuid().ToString('N'))
    $source = Join-Path $sessionRoot 'source'
    $runs = Join-Path $sessionRoot 'runs'
    New-Item -ItemType Directory -Force -Path $source,$runs | Out-Null
    & robocopy.exe $repo $source /E /R:1 /W:1 /XD .git node_modules target dist .superpowers release /NFL /NDL /NJH /NJS /NP
    if ($LASTEXITCODE -gt 7) { throw "Disposable DAKZO copy failed with robocopy exit code $LASTEXITCODE." }
    $acceptance = @'

test('reports the Linux verification boundary for mixed desktop repositories',async()=>{
 const module=await import('../../src/development.ts');
 assert.equal(module.verificationPlatformNotice('TAURI'),'Linux verification does not verify Windows-specific Rust/Tauri behavior.');
 assert.equal(module.verificationPlatformNotice('cargo'),'Linux verification does not verify Windows-specific Rust/Tauri behavior.');
 assert.equal(module.verificationPlatformNotice('NODE'),'');
});
'@
    Add-Content -LiteralPath (Join-Path $source 'tests\frontend\command-center.test.ts') -Value $acceptance -Encoding utf8
    return @{ Root=$sessionRoot; Source=$source; Runs=$runs }
}

function Test-DesktopStartup([string]$Executable) {
    if (!(Test-Path -LiteralPath $Executable -PathType Leaf)) { throw "Release executable missing: $Executable" }
    $isolatedData = Join-Path ([IO.Path]::GetTempPath()) ('dakzo-startup-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Force -Path $isolatedData | Out-Null
    $priorLocalData = $env:LOCALAPPDATA
    $priorRoamingData = $env:APPDATA
    try {
        $env:LOCALAPPDATA = Join-Path $isolatedData 'Local'
        $env:APPDATA = Join-Path $isolatedData 'Roaming'
        New-Item -ItemType Directory -Force -Path $env:LOCALAPPDATA,$env:APPDATA | Out-Null
        $process = Start-Process -FilePath $Executable -PassThru -WindowStyle Hidden
        Start-Sleep -Seconds 5
        if ($process.HasExited) { throw "Release executable exited during startup verification with code $($process.ExitCode)." }
        Stop-Process -Id $process.Id -Force
        $process.WaitForExit()
        Write-Host 'Release desktop process remained alive for the startup observation window using isolated temporary application data.'
    } finally {
        $env:LOCALAPPDATA = $priorLocalData
        $env:APPDATA = $priorRoamingData
    }
}

function Assert-LocalNsisPrerequisite {
    $nsisRoot = Join-Path $env:LOCALAPPDATA 'tauri\NSIS'
    $required = @('Bin\makensis.exe','Stubs\lzma-x86-unicode','Stubs\lzma_solid-x86-unicode','Plugins\x86-unicode\additional\nsis_tauri_utils.dll')
    $missing = @($required | Where-Object { !(Test-Path -LiteralPath (Join-Path $nsisRoot $_) -PathType Leaf) })
    if ($missing.Count) {
        throw "Windows installer prerequisite is incomplete: Tauri's verified NSIS 3.13 cache is missing $($missing -join ', ') below $nsisRoot. No download was attempted by this owner gate. Pre-seed the exact Tauri-verified bundle only after owner authorization, or use -SkipInstaller."
    }
}

$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$principal = New-Object Security.Principal.WindowsPrincipal($identity)
if ($principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) { throw 'Run from the ordinary owner account, not elevated PowerShell.' }

Push-Location $repo
try {
    if ($AuthorizePrerequisiteDownloads) {
        if (!$NodeBase -or !$RustBase) { throw '-AuthorizePrerequisiteDownloads requires exact -NodeBase and -RustBase references ending in @sha256:<64 lowercase hex>.' }
        Invoke-OwnerStep 'Owner-authorized lockfile cache preparation' {
            & (Join-Path $repo 'tools\build-images\Prepare-OfflineCaches.ps1') -AuthorizeDownloads
        }
        Invoke-OwnerStep 'Offline digest-pinned verification image builds' {
            & (Join-Path $repo 'tools\build-images\Build-OfflineImages.ps1') -NodeBase $NodeBase -RustBase $RustBase
        }
    } elseif ($NodeBase -or $RustBase) {
        throw '-NodeBase and -RustBase are accepted only with -AuthorizePrerequisiteDownloads.'
    }
    Invoke-OwnerStep 'Frontend tests' { & npm.cmd test }
    Invoke-OwnerStep 'Frontend production build' { & npm.cmd run build }
    Invoke-OwnerStep 'Locked offline Rust regression suite' { & cargo test --locked --offline --manifest-path $manifest -- --test-threads=1 }
    $priorCargoOffline = $env:CARGO_NET_OFFLINE
    $priorHttpsProxy = $env:HTTPS_PROXY
    $priorHttpProxy = $env:HTTP_PROXY
    $priorAllProxy = $env:ALL_PROXY
    try {
        $env:CARGO_NET_OFFLINE = 'true'
        $env:HTTPS_PROXY = 'http://127.0.0.1:9'
        $env:HTTP_PROXY = 'http://127.0.0.1:9'
        $env:ALL_PROXY = 'http://127.0.0.1:9'
        Invoke-OwnerStep 'Offline packaged Windows release executable' { & npm.cmd run tauri -- build --no-bundle --ci }
    } finally {
        $env:CARGO_NET_OFFLINE = $priorCargoOffline
        $env:HTTPS_PROXY = $priorHttpsProxy
        $env:HTTP_PROXY = $priorHttpProxy
        $env:ALL_PROXY = $priorAllProxy
    }
    Test-DesktopStartup (Join-Path $repo 'src-tauri\target\release\dakzo-foundation.exe')
    if (!$SkipInstaller) {
        Assert-LocalNsisPrerequisite
        $priorCargoOffline = $env:CARGO_NET_OFFLINE
        $priorHttpsProxy = $env:HTTPS_PROXY
        $priorHttpProxy = $env:HTTP_PROXY
        $priorAllProxy = $env:ALL_PROXY
        try {
            $env:CARGO_NET_OFFLINE = 'true'
            $env:HTTPS_PROXY = 'http://127.0.0.1:9'
            $env:HTTP_PROXY = 'http://127.0.0.1:9'
            $env:ALL_PROXY = 'http://127.0.0.1:9'
            Invoke-OwnerStep 'Offline Windows NSIS installer build' { & npm.cmd run tauri -- build --bundles nsis }
        } finally {
            $env:CARGO_NET_OFFLINE = $priorCargoOffline
            $env:HTTPS_PROXY = $priorHttpsProxy
            $env:HTTP_PROXY = $priorHttpProxy
            $env:ALL_PROXY = $priorAllProxy
        }
    }

    $missingImages = @(Get-ProfilePrerequisites)
    if ($missingImages.Count) {
        Write-Warning ('Missing verified local build images (no pulls attempted): ' + ($missingImages -join ', '))
    } else {
        Write-Host 'Verified image references are installed; runtime identity and containment are still rechecked by DAKZO before each authorized run.'
    }

    if ($LiveSelfDevelopment) {
        Test-LoopbackOllama
        if ($missingImages.Count) { throw ('Live self-development is blocked by missing images: ' + ($missingImages -join ', ')) }
        $session = New-DisposableSelfDevelopmentCopy
        Write-Host "Disposable self-development source: $($session.Source)"
        Write-Host "Persistent acceptance evidence: $($session.Runs)"
        $priorSource = $env:DAKZO_PHASE4_SELF_DEV_SOURCE
        $priorRuns = $env:DAKZO_PHASE4_SELF_DEV_RUNS
        $priorModel = $env:DAKZO_OWNER_ACCEPTANCE_MODEL
        $priorBudget = $env:DAKZO_OWNER_ACCEPTANCE_BUDGET_SECONDS
        try {
            $env:DAKZO_PHASE4_SELF_DEV_SOURCE = $session.Source
            $env:DAKZO_PHASE4_SELF_DEV_RUNS = $session.Runs
            $env:DAKZO_OWNER_ACCEPTANCE_MODEL = $Model
            $env:DAKZO_OWNER_ACCEPTANCE_BUDGET_SECONDS = '3600'
            Invoke-OwnerStep 'Production controller self-development in contained Tauri profile' {
                & cargo test --locked --offline --manifest-path $manifest development::tests::owner_phase4_self_development_in_production_controller -- --ignored --exact --nocapture --test-threads=1
            }
        } finally {
            $env:DAKZO_PHASE4_SELF_DEV_SOURCE = $priorSource
            $env:DAKZO_PHASE4_SELF_DEV_RUNS = $priorRuns
            $env:DAKZO_OWNER_ACCEPTANCE_MODEL = $priorModel
            $env:DAKZO_OWNER_ACCEPTANCE_BUDGET_SECONDS = $priorBudget
        }
    }
    Write-Host "`nStatus: PHASE4_ACCEPTANCE_PASSED"
    Write-Host 'For remaining live verification, rerun this same command with -LiveSelfDevelopment -LocalOnlyConfirmed and the exact installed model.'
} finally {
    Pop-Location
}
