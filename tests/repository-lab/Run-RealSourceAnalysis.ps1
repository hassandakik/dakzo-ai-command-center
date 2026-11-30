# Phase 8E2: bounded local model analysis of an approved real-source snapshot.
[CmdletBinding(DefaultParameterSetName='Analyze')]
param(
    [Parameter(Mandatory=$true,ParameterSetName='Analyze')][string]$SnapshotRun,
    [Parameter(Mandatory=$true,ParameterSetName='Analyze')][switch]$LocalOnlyConfirmed,
    [Parameter(Mandatory=$true,ParameterSetName='Review')][string]$ReviewRun
)
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$principal = New-Object Security.Principal.WindowsPrincipal($identity)
if ($principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) { throw 'Use ordinary non-administrator PowerShell.' }
if (Get-Process -Name 'dakzo-foundation' -ErrorAction SilentlyContinue) { throw 'Close DAKZO and its development server.' }
if (Get-ChildItem Env: | Where-Object { $_.Name -match '^DAKZO_(MODEL_|DASHBOARD_|REPO_LAB_|REPO_LIVE_|REAL_SOURCE_|REAL_ANALYSIS_)' }) { throw 'Inherited lab activation detected.' }
$vars = @('DAKZO_REAL_ANALYSIS_RUN','DAKZO_REAL_ANALYSIS_MODE','DAKZO_REAL_ANALYSIS_SOURCE_RUN','DAKZO_REAL_ANALYSIS_COMMIT')
Push-Location $repo
try {
    $dirty = & git status --porcelain --untracked-files=no
    if ($LASTEXITCODE -ne 0 -or $dirty) { throw 'A clean tracked checkout is required.' }
    $commit = (& git rev-parse HEAD).Trim()
    if ($LASTEXITCODE -ne 0 -or $commit -cnotmatch '^[a-f0-9]{40}$') { throw 'Cannot identify source commit.' }
    $manifest = Join-Path $repo 'src-tauri\Cargo.toml'
    if ($PSCmdlet.ParameterSetName -eq 'Review') {
        if ($ReviewRun -cnotmatch '^[a-f0-9]{32}$') { throw 'Use original real-source analysis run ID.' }
        $env:DAKZO_REAL_ANALYSIS_RUN = $ReviewRun
        $env:DAKZO_REAL_ANALYSIS_MODE = 'review'
        & cargo test --locked --manifest-path $manifest repository_lab::real_snapshot::review_analysis::tests::owner_analysis_review -- --ignored --exact --nocapture --test-threads=1
        if ($LASTEXITCODE -ne 0) { throw 'Real-source analysis review failed.' }
        Write-Host 'Status: REAL_SOURCE_ANALYSIS_REVIEW_PASSED_PENDING_REVIEW'
    } else {
        if (!$LocalOnlyConfirmed -or $SnapshotRun -cnotmatch '^[a-f0-9]{32}$') { throw 'Confirm local-only Ollama and the approved snapshot run ID.' }
        & cargo test --locked --manifest-path $manifest
        if ($LASTEXITCODE -ne 0) { throw 'Regression tests failed.' }
        $current = (& git rev-parse HEAD).Trim()
        $dirty = & git status --porcelain --untracked-files=no
        if ($LASTEXITCODE -ne 0 -or $dirty -or $current -cne $commit) { throw 'Checkout changed during preparation.' }
        $listeners = @(Get-NetTCPConnection -State Listen -LocalPort 11434 -ErrorAction Stop)
        if (!$listeners -or @($listeners | Where-Object { $_.LocalAddress -notin @('127.0.0.1','::1') }).Count -or
            !(@($listeners | Where-Object { $_.LocalAddress -eq '127.0.0.1' }).Count)) { throw 'Ollama must listen only on loopback with IPv4 available.' }
        foreach ($listener in $listeners) {
            if ((Get-Process -Id $listener.OwningProcess -ErrorAction Stop).ProcessName -ine 'ollama') { throw 'Unexpected model endpoint owner.' }
        }
        $env:DAKZO_REAL_ANALYSIS_RUN = [guid]::NewGuid().ToString('N')
        $env:DAKZO_REAL_ANALYSIS_MODE = 'analyze'
        $env:DAKZO_REAL_ANALYSIS_SOURCE_RUN = $SnapshotRun
        $env:DAKZO_REAL_ANALYSIS_COMMIT = $commit
        Write-Host "real_source_analysis_run_id=$env:DAKZO_REAL_ANALYSIS_RUN"
        Write-Host 'Three approved source excerpts only; no arbitrary path, execution, or edit authorization.'
        & cargo test --locked --manifest-path $manifest repository_lab::real_snapshot::review_analysis::tests::owner_analyze -- --ignored --exact --nocapture --test-threads=1
        if ($LASTEXITCODE -ne 0) { throw 'Real-source model analysis not accepted; preserve the original report. Do not retry automatically.' }
        Write-Host 'Status: REAL_SOURCE_ANALYSIS_PASSED_PENDING_REVIEW'
    }
} finally {
    foreach ($key in $vars) { Remove-Item "Env:$key" -ErrorAction SilentlyContinue }
    Pop-Location
}
