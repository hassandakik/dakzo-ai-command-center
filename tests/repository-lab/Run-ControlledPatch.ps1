# Phase 9A: fixed disposable patch only. No live project mutation.
[CmdletBinding(DefaultParameterSetName='Preview')]
param(
    [Parameter(Mandatory=$true,ParameterSetName='Preview')][switch]$Preview,
    [Parameter(Mandatory=$true,ParameterSetName='Apply')][string]$ApplyRun,
    [Parameter(Mandatory=$true,ParameterSetName='Rollback')][string]$RollbackRun,
    [Parameter(Mandatory=$true,ParameterSetName='Apply')]
    [Parameter(Mandatory=$true,ParameterSetName='Rollback')][string]$ApprovedPlanSha256,
    [Parameter(Mandatory=$true,ParameterSetName='Review')][string]$ReviewRun
)
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$principal = New-Object Security.Principal.WindowsPrincipal($identity)
if ($principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) { throw 'Use ordinary non-administrator PowerShell.' }
if (Get-Process -Name 'dakzo-foundation' -ErrorAction SilentlyContinue) { throw 'Close DAKZO and its development server.' }
if (Get-ChildItem Env: | Where-Object { $_.Name -match '^DAKZO_(MODEL_|DASHBOARD_|REPO_LAB_|REPO_LIVE_|REAL_|PATCH_)' }) { throw 'Inherited lab activation detected.' }
$vars = @('DAKZO_PATCH_RUN','DAKZO_PATCH_MODE','DAKZO_PATCH_COMMIT','DAKZO_PATCH_APPROVAL')
Push-Location $repo
try {
    $dirty = & git status --porcelain --untracked-files=no
    if ($LASTEXITCODE -ne 0 -or $dirty) { throw 'A clean tracked checkout is required.' }
    $commit = (& git rev-parse HEAD).Trim()
    if ($LASTEXITCODE -ne 0 -or $commit -cnotmatch '^[a-f0-9]{40}$') { throw 'Cannot identify implementation revision.' }
    $manifest = Join-Path $repo 'src-tauri\Cargo.toml'
    $mode = $PSCmdlet.ParameterSetName.ToLowerInvariant()
    if ($mode -eq 'preview') {
        if (!$Preview) { throw 'Explicit preview selection required.' }
        & cargo test --locked --manifest-path $manifest
        if ($LASTEXITCODE -ne 0) { throw 'Regression tests failed.' }
        $run = [guid]::NewGuid().ToString('N')
    } elseif ($mode -eq 'apply') {
        $run = $ApplyRun
    } elseif ($mode -eq 'rollback') {
        $run = $RollbackRun
    } else {
        $run = $ReviewRun
    }
    if ($run -cnotmatch '^[a-f0-9]{32}$') { throw 'Use the exact original controlled patch run ID.' }
    if ($mode -in @('apply','rollback')) {
        if ($ApprovedPlanSha256 -cnotmatch '^[a-f0-9]{64}$') { throw 'Supply the exact preview plan SHA-256.' }
        $env:DAKZO_PATCH_APPROVAL = $ApprovedPlanSha256
    }
    $current = (& git rev-parse HEAD).Trim()
    $dirty = & git status --porcelain --untracked-files=no
    if ($LASTEXITCODE -ne 0 -or $dirty -or $current -cne $commit) { throw 'Checkout changed during preparation.' }
    $env:DAKZO_PATCH_RUN = $run
    $env:DAKZO_PATCH_MODE = $mode
    $env:DAKZO_PATCH_COMMIT = $commit
    Write-Host "controlled_patch_run_id=$run"
    Write-Host "controlled_patch_mode=$mode"
    Write-Host 'Disposable fixed fixture only. No project edits, source execution or model call.'
    $test = "repository_lab::analysis::intelligence::focused::fallback::controlled_edit::tests::owner_$mode"
    & cargo test --locked --manifest-path $manifest $test -- --ignored --exact --nocapture --test-threads=1
    if ($LASTEXITCODE -ne 0) { throw 'Patch operation rejected or uncertain. Preserve evidence and workspace; no automatic retry.' }
    Write-Host "Status: CONTROLLED_PATCH_$($mode.ToUpperInvariant())_PASSED_PENDING_REVIEW"
} finally {
    foreach ($key in $vars) { Remove-Item "Env:$key" -ErrorAction SilentlyContinue }
    Pop-Location
}
