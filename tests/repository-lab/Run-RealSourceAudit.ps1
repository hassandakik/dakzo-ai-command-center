# Phase 8E2 reference audit: no Ollama or new inference.
[CmdletBinding(DefaultParameterSetName='Audit')]
param(
    [Parameter(Mandatory=$true,ParameterSetName='Audit')][string]$AnalysisRun,
    [Parameter(Mandatory=$true,ParameterSetName='Review')][string]$ReviewRun
)
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$principal = New-Object Security.Principal.WindowsPrincipal($identity)
if ($principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) { throw 'Use ordinary non-administrator PowerShell.' }
if (Get-Process -Name 'dakzo-foundation' -ErrorAction SilentlyContinue) { throw 'Close DAKZO and its development server.' }
if (Get-ChildItem Env: | Where-Object { $_.Name -match '^DAKZO_(MODEL_|DASHBOARD_|REPO_LAB_|REPO_LIVE_|REAL_SOURCE_|REAL_ANALYSIS_|REAL_AUDIT_)' }) { throw 'Inherited lab activation detected.' }
$vars = @('DAKZO_REAL_AUDIT_RUN','DAKZO_REAL_AUDIT_MODE','DAKZO_REAL_AUDIT_ANALYSIS_RUN','DAKZO_REAL_AUDIT_COMMIT')
Push-Location $repo
try {
    $dirty = & git status --porcelain --untracked-files=no
    if ($LASTEXITCODE -ne 0 -or $dirty) { throw 'A clean tracked checkout is required.' }
    $commit = (& git rev-parse HEAD).Trim()
    if ($LASTEXITCODE -ne 0 -or $commit -cnotmatch '^[a-f0-9]{40}$') { throw 'Cannot identify source commit.' }
    $manifest = Join-Path $repo 'src-tauri\Cargo.toml'
    if ($PSCmdlet.ParameterSetName -eq 'Review') {
        if ($ReviewRun -cnotmatch '^[a-f0-9]{32}$') { throw 'Use original reference-audit run ID.' }
        $env:DAKZO_REAL_AUDIT_RUN = $ReviewRun
        $env:DAKZO_REAL_AUDIT_MODE = 'review'
        & cargo test --locked --manifest-path $manifest repository_lab::real_snapshot::review_analysis::reference_audit::tests::owner_audit_review -- --ignored --exact --nocapture --test-threads=1
        if ($LASTEXITCODE -ne 0) { throw 'Reference audit review failed.' }
        Write-Host 'Status: REAL_SOURCE_AUDIT_REVIEW_PASSED_PENDING_REVIEW'
    } else {
        if ($AnalysisRun -cnotmatch '^[a-f0-9]{32}$') { throw 'Use the original completed analysis run ID.' }
        & cargo test --locked --manifest-path $manifest
        if ($LASTEXITCODE -ne 0) { throw 'Regression tests failed.' }
        $current = (& git rev-parse HEAD).Trim()
        $dirty = & git status --porcelain --untracked-files=no
        if ($LASTEXITCODE -ne 0 -or $dirty -or $current -cne $commit) { throw 'Checkout changed during preparation.' }
        $env:DAKZO_REAL_AUDIT_RUN = [guid]::NewGuid().ToString('N')
        $env:DAKZO_REAL_AUDIT_MODE = 'audit'
        $env:DAKZO_REAL_AUDIT_ANALYSIS_RUN = $AnalysisRun
        $env:DAKZO_REAL_AUDIT_COMMIT = $commit
        Write-Host "real_source_audit_run_id=$env:DAKZO_REAL_AUDIT_RUN"
        & cargo test --locked --manifest-path $manifest repository_lab::real_snapshot::review_analysis::reference_audit::tests::owner_audit -- --ignored --exact --nocapture --test-threads=1
        if ($LASTEXITCODE -ne 0) { throw 'Reference audit not accepted; preserve all evidence.' }
        Write-Host 'Status: REAL_SOURCE_AUDIT_PASSED_PENDING_REVIEW'
    }
} finally {
    foreach ($key in $vars) { Remove-Item "Env:$key" -ErrorAction SilentlyContinue }
    Pop-Location
}
