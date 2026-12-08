[CmdletBinding()]
param(
    [switch]$SkipInstaller,
    [switch]$LiveSelfDevelopment,
    [switch]$FocusedLiveSelfDevelopment,
    [switch]$LocalOnlyConfirmed,
    [switch]$AuthorizePrerequisiteDownloads,
    [ValidatePattern('^$|^.+@sha256:[0-9a-f]{64}$')][string]$NodeBase = '',
    [ValidatePattern('^$|^.+@sha256:[0-9a-f]{64}$')][string]$RustBase = '',
    [ValidatePattern('^[A-Za-z0-9._:-]{1,64}$')][string]$Model = 'qwen2.5-coder:3b'
)
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$manifest = Join-Path $repo 'src-tauri\Cargo.toml'
. (Join-Path $PSScriptRoot 'Phase4AcceptanceStatus.ps1')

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

function Get-ProfileImageIdentityRejection([object]$Record,[string]$Image,[string]$Profile) {
    if ($null -eq $Record) { return 'inspect JSON did not contain exactly one image record' }
    $repository = $Image -replace ':[^/:]+$',''
    $repoDigestBound = @($Record.RepoDigests | Where-Object { $_ -cmatch ('^' + [regex]::Escape($repository) + '@sha256:[0-9a-f]{64}$') }).Count -ge 1
    $localManifestBound = $repository.StartsWith('localhost/dakzo/',[StringComparison]::Ordinal) -and ([string]$Record.Digest -cmatch '^sha256:[0-9a-f]{64}$')
    if (!$repoDigestBound -and !$localManifestBound) { return 'neither the exact repository digest nor an allowed local manifest digest was present' }

    # Podman reports Id as 64 lowercase hex; some compatible producers prefix it with sha256:.
    # Production Rust normalizes either exact representation before using the immutable ID.
    if ([string]$Record.Id -cnotmatch '^(?:sha256:)?[0-9a-f]{64}$') { return 'Id was not an exact Podman/Docker SHA-256 image identity' }
    if ([string]$Record.Os -cne 'linux' -or [string]$Record.Architecture -cne 'amd64') { return 'platform was not exactly linux/amd64' }
    if (@($Record.Config.Env | Where-Object { $_ -ceq $Profile }).Count -ne 1) { return "required environment identity was not present exactly once: $Profile" }
    return $null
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
            # Parenthesize the joined native output before conversion. In Windows PowerShell 5.1,
            # the unparenthesized expression wraps Podman's JSON array as a nested Object[].
            $records = @( (($raw -join "`n") | ConvertFrom-Json) )
            if ($records.Count -ne 1) {
                Write-Warning "$image rejected: inspect JSON contained $($records.Count) records; exactly one is required."
                $missing += $image
                continue
            }
            if ($image -like 'docker.io/library/node:*') { $profile = 'NODE_VERSION=24.23.0' }
            elseif ($image -like '*typescript-vite*') { $profile = 'DAKZO_PROFILE=typescript-vite-v1' }
            elseif ($image -like '*rust-build*') { $profile = 'DAKZO_PROFILE=rust-v1' }
            else { $profile = 'DAKZO_PROFILE=tauri-v1' }
            $rejection = Get-ProfileImageIdentityRejection $records[0] $image $profile
            if ($rejection) {
                Write-Warning "$image rejected: $rejection."
                $missing += $image
            }
        } catch {
            Write-Warning "$image rejected: Podman inspect JSON could not be parsed or validated: $($_.Exception.Message)"
            $missing += $image
        }
    }
    return $missing
}

function Get-RequiredBuildInputInventory([string]$Root,[string]$Stage) {
    $paths = @('package.json','package-lock.json','src-tauri\Cargo.toml','src-tauri\Cargo.lock')
    $inventory = [ordered]@{}
    foreach ($relative in $paths) {
        $path = Join-Path $Root $relative
        if (!(Test-Path -LiteralPath $path -PathType Leaf)) {
            throw "BUILD_INPUT_MISSING: stage=$Stage cwd=$Root path=$relative reason=missing"
        }
        $bytes = [IO.File]::ReadAllBytes($path)
        if ($bytes.Length -eq 0 -or $bytes.Length -gt 16MB) {
            throw "BUILD_INPUT_INVALID: stage=$Stage cwd=$Root path=$relative reason=size"
        }
        $text = [Text.Encoding]::UTF8.GetString($bytes)
        try {
            if ($relative -like '*.json') {
                Add-Type -AssemblyName System.Web.Extensions
                $serializer = New-Object System.Web.Script.Serialization.JavaScriptSerializer
                $serializer.MaxJsonLength = 16777216
                $serializer.RecursionLimit = 256
                $value = $serializer.DeserializeObject($text)
                if ($value -isnot [System.Collections.IDictionary]) { throw 'root must be an object' }
                if ($relative -ceq 'package-lock.json') {
                    if ([int]$value.lockfileVersion -le 0 -or ($null -eq $value.packages -and $null -eq $value.dependencies)) {
                        throw 'lockfileVersion and packages/dependencies are required'
                    }
                }
            } elseif ($relative -like '*Cargo.toml') {
                if ($text -cnotmatch '(?m)^\s*\[(?:package|workspace)\]\s*$') { throw 'package/workspace table is required' }
            } elseif ($relative -like '*Cargo.lock') {
                if ($text -cnotmatch '(?m)^\s*version\s*=\s*[1-4]\s*$' -or $text -cnotmatch '(?m)^\s*\[\[package\]\]\s*$') {
                    throw 'supported lockfile version and package records are required'
                }
            }
        } catch {
            throw "BUILD_INPUT_INVALID: stage=$Stage cwd=$Root path=$relative reason=structure detail=$($_.Exception.Message)"
        }
        $hash = (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant()
        $inventory[$relative] = [pscustomobject]@{ Bytes=$bytes.Length; Sha256=$hash }
        Write-Host "build_input stage=$Stage cwd=$Root path=$relative bytes=$($bytes.Length) sha256=$hash"
    }
    return $inventory
}

function Assert-RequiredBuildInputCopy([string]$Original,[string]$Copy) {
    $expected = Get-RequiredBuildInputInventory $Original 'original-repository'
    $actual = Get-RequiredBuildInputInventory $Copy 'owner-disposable-source'
    foreach ($relative in $expected.Keys) {
        if ($expected[$relative].Bytes -ne $actual[$relative].Bytes -or $expected[$relative].Sha256 -cne $actual[$relative].Sha256) {
            throw "BUILD_INPUT_CHANGED: stage=owner-disposable-source cwd=$Copy path=$relative reason=sha256"
        }
    }
}

function New-DisposableSelfDevelopmentCopy {
    $sessionRoot = Join-Path ([IO.Path]::GetTempPath()) ('dakzo-phase4-selfdev-' + [guid]::NewGuid().ToString('N'))
    $source = Join-Path $sessionRoot 'source'
    $runs = Join-Path $sessionRoot 'runs'
    New-Item -ItemType Directory -Force -Path $source,$runs | Out-Null
    & robocopy.exe $repo $source /E /R:1 /W:1 /XD .git node_modules target dist .superpowers release /NFL /NDL /NJH /NJS /NP
    if ($LASTEXITCODE -gt 7) { throw "Disposable DAKZO copy failed with robocopy exit code $LASTEXITCODE." }
    Assert-RequiredBuildInputCopy $repo $source
    $acceptance = @'

test('reports the Linux verification boundary for mixed desktop repositories',async()=>{
 const module=await import('../../src/development.ts');
 assert.equal(typeof module.verificationPlatformNotice,'function');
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
    $process = $null
    try {
        $env:LOCALAPPDATA = Join-Path $isolatedData 'Local'
        $env:APPDATA = Join-Path $isolatedData 'Roaming'
        New-Item -ItemType Directory -Force -Path $env:LOCALAPPDATA,$env:APPDATA | Out-Null
        $process = Start-Process -FilePath $Executable -PassThru -WindowStyle Hidden
        $database = Join-Path $env:LOCALAPPDATA 'com.dakzo.autonomous\synthetic-preview.sqlite'
        $deadline = [DateTime]::UtcNow.AddSeconds(20)
        do {
            Start-Sleep -Milliseconds 200
            $process.Refresh()
            if ($process.HasExited) { throw "Release executable exited during startup verification with code $($process.ExitCode)." }
            $title = $process.MainWindowTitle
            if ($title -like '*Controller unavailable*') { throw "Release desktop exposed an unavailable controller window: $title" }
            $ready = $title -ceq 'DAKZO | Autonomous Development' -and (Test-Path -LiteralPath $database -PathType Leaf)
        } until ($ready -or [DateTime]::UtcNow -ge $deadline)
        if (!$ready) { throw "Release desktop startup was not ready: title='$title'; database_present=$(Test-Path -LiteralPath $database -PathType Leaf)." }
        Write-Host 'Release desktop reached the exact ready title and initialized its fixed isolated application database.'
    } finally {
        if ($process -and !$process.HasExited) {
            Stop-Process -Id $process.Id -Force
            $process.WaitForExit()
        }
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
if ($FocusedLiveSelfDevelopment -and $Model -cne 'qwen2.5-coder:7b') { throw '-FocusedLiveSelfDevelopment requires -Model qwen2.5-coder:7b for final Phase 4 acceptance.' }
if ($FocusedLiveSelfDevelopment -and ($AuthorizePrerequisiteDownloads -or $NodeBase -or $RustBase)) { throw '-FocusedLiveSelfDevelopment reuses existing prerequisites and does not accept download or image-build arguments.' }
$runLiveSelfDevelopment = $LiveSelfDevelopment -or $FocusedLiveSelfDevelopment

Push-Location $repo
try {
    Assert-Phase4AcceptanceStatusContract
    Write-Host 'Phase 4 acceptance status contract verified.'
    $null = Get-RequiredBuildInputInventory $repo 'owner-acceptance-preflight'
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
    if (!$FocusedLiveSelfDevelopment) {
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
    } else {
        Write-Host 'Focused live mode: reusing the owner-verified regression, release, startup, installer, cache, and image results.'
    }

    $missingImages = @(Get-ProfilePrerequisites)
    if ($missingImages.Count) {
        Write-Warning ('Missing verified local build images (no pulls attempted): ' + ($missingImages -join ', '))
    } else {
        Write-Host 'Verified image references are installed; runtime identity and containment are still rechecked by DAKZO before each authorized run.'
    }

    if ($runLiveSelfDevelopment) {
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
    $status = Get-Phase4AcceptanceStatus $runLiveSelfDevelopment $FocusedLiveSelfDevelopment $SkipInstaller
    Write-Host "`nStatus: $status"
    if ($status -ceq 'PHASE4_FOCUSED_LIVE_SELF_DEVELOPMENT_PASSED') {
        Write-Host 'Focused live verification passed, but the non-live regression, release, startup, and installer gates were not executed in this invocation.'
    } elseif ($status -ceq 'PHASE4_PARTIAL_CHECKS_PASSED') {
        Write-Host 'Live verification and non-installer gates passed, but final acceptance is incomplete because installer packaging was skipped.'
    } elseif ($status -ceq 'PHASE4_NON_LIVE_CHECKS_PASSED') {
        Write-Host 'Phase 4 acceptance remains incomplete until the production-controller live self-development test passes.'
        Write-Host "Run: & .\tests\repository-lab\Run-Phase4Acceptance.ps1 -FocusedLiveSelfDevelopment -LocalOnlyConfirmed -Model 'qwen2.5-coder:7b'"
    }
} finally {
    Pop-Location
}
