# Phase 8A: read-only scan of a new fixed synthetic source fixture.
[CmdletBinding()]
param([switch]$FixtureOnly,[string]$ReviewRun)
$ErrorActionPreference = 'Stop'
if ($FixtureOnly.IsPresent -eq [bool]$ReviewRun) { throw 'Select exactly one: -FixtureOnly or -ReviewRun <run_id>.' }
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$principal = New-Object Security.Principal.WindowsPrincipal($identity)
if ($principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) { throw 'Use ordinary non-administrator PowerShell.' }
if (Get-Process -Name 'dakzo-foundation' -ErrorAction SilentlyContinue) { throw 'Close DAKZO and its development server.' }
$vars = @('DAKZO_REPO_LAB_RUN','DAKZO_REPO_LAB_MODE','DAKZO_REPO_LAB_COMMIT')
if (Get-ChildItem Env: | Where-Object { $_.Name -match '^DAKZO_(MODEL_|DASHBOARD_|REPO_LAB_)' }) { throw 'Inherited lab activation detected.' }
Push-Location $repo
try {
    $dirty = & git status --porcelain --untracked-files=no
    if ($LASTEXITCODE -ne 0 -or $dirty) { throw 'A clean tracked checkout is required.' }
    $commit = (& git rev-parse HEAD).Trim()
    if ($LASTEXITCODE -ne 0 -or $commit -cnotmatch '^[a-f0-9]{40}$') { throw 'Cannot identify source commit.' }
    $manifest = Join-Path $repo 'src-tauri\Cargo.toml'
    if ($ReviewRun) {
        if ($ReviewRun -cnotmatch '^[a-f0-9]{32}$') { throw 'Use the exact original run identifier.' }
        $env:DAKZO_REPO_LAB_RUN = $ReviewRun
        $env:DAKZO_REPO_LAB_MODE = 'review'
        & cargo test --locked --manifest-path $manifest repository_lab::tests::owner_review -- --ignored --exact --nocapture --test-threads=1
        if ($LASTEXITCODE -ne 0) { throw 'Offline evidence review failed.' }
        Write-Host 'Status: REPOSITORY_REVIEW_PASSED_PENDING_REVIEW'
    } else {
        & cargo test --locked --manifest-path $manifest
        if ($LASTEXITCODE -ne 0) { throw 'Regression tests failed.' }
        $current = (& git rev-parse HEAD).Trim()
        $dirty = & git status --porcelain --untracked-files=no
        if ($LASTEXITCODE -ne 0 -or $dirty -or $current -cne $commit) { throw 'Checkout changed during preparation.' }
        $env:DAKZO_REPO_LAB_RUN = [guid]::NewGuid().ToString('N')
        $env:DAKZO_REPO_LAB_MODE = 'scan'
        $env:DAKZO_REPO_LAB_COMMIT = $commit
        Write-Host "repository_run_id=$env:DAKZO_REPO_LAB_RUN"
        & cargo test --locked --manifest-path $manifest repository_lab::tests::owner_scan -- --ignored --exact --nocapture --test-threads=1
        if ($LASTEXITCODE -ne 0) { throw 'Repository fixture test failed; retain original evidence.' }
        Write-Host 'Status: REPOSITORY_SNAPSHOT_PASSED_PENDING_REVIEW'
    }
} finally {
    foreach ($key in $vars) { Remove-Item "Env:$key" -ErrorAction SilentlyContinue }
    Pop-Location
}
