# Phase 8C deterministic fallback; no Ollama or source-code execution.
[CmdletBinding(DefaultParameterSetName='Fallback')]
param(
    [Parameter(Mandatory=$true,ParameterSetName='Fallback')][string]$SingleRun,
    [Parameter(Mandatory=$true,ParameterSetName='Fallback')][string]$FocusedRun,
    [Parameter(Mandatory=$true,ParameterSetName='Review')][string]$ReviewRun
)
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$principal = New-Object Security.Principal.WindowsPrincipal($identity)
if ($principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) { throw 'Use ordinary non-administrator PowerShell.' }
if (Get-Process -Name 'dakzo-foundation' -ErrorAction SilentlyContinue) { throw 'Close DAKZO and its development server.' }
if (Get-ChildItem Env: | Where-Object { $_.Name -match '^DAKZO_(MODEL_|DASHBOARD_|REPO_LAB_)' }) { throw 'Inherited lab activation detected.' }
$vars = @('DAKZO_REPO_LAB_RUN','DAKZO_REPO_LAB_MODE','DAKZO_REPO_LAB_COMMIT','DAKZO_REPO_LAB_SINGLE_RUN','DAKZO_REPO_LAB_FOCUSED_RUN')
Push-Location $repo
try {
    $dirty = & git status --porcelain --untracked-files=no
    if ($LASTEXITCODE -ne 0 -or $dirty) { throw 'A clean tracked checkout is required.' }
    $commit = (& git rev-parse HEAD).Trim()
    if ($LASTEXITCODE -ne 0 -or $commit -cnotmatch '^[a-f0-9]{40}$') { throw 'Cannot identify source commit.' }
    $manifest = Join-Path $repo 'src-tauri\Cargo.toml'
    if ($PSCmdlet.ParameterSetName -eq 'Review') {
        if ($ReviewRun -cnotmatch '^[a-f0-9]{32}$') { throw 'Use original fallback run ID.' }
        $env:DAKZO_REPO_LAB_RUN = $ReviewRun
        $env:DAKZO_REPO_LAB_MODE = 'fallback_review'
        & cargo test --locked --manifest-path $manifest repository_lab::analysis::intelligence::focused::fallback::tests::owner_fallback_review -- --ignored --exact --nocapture --test-threads=1
        if ($LASTEXITCODE -ne 0) { throw 'Fallback evidence review failed.' }
        Write-Host 'Status: REPOSITORY_FALLBACK_REVIEW_PASSED_PENDING_REVIEW'
    } else {
        if ($SingleRun -cnotmatch '^[a-f0-9]{32}$' -or $FocusedRun -cnotmatch '^[a-f0-9]{32}$' -or $SingleRun -ceq $FocusedRun) { throw 'Use the two distinct original failed run IDs.' }
        & cargo test --locked --manifest-path $manifest
        if ($LASTEXITCODE -ne 0) { throw 'Regression tests failed.' }
        $current = (& git rev-parse HEAD).Trim()
        $dirty = & git status --porcelain --untracked-files=no
        if ($LASTEXITCODE -ne 0 -or $dirty -or $current -cne $commit) { throw 'Checkout changed during preparation.' }
        $env:DAKZO_REPO_LAB_RUN = [guid]::NewGuid().ToString('N')
        $env:DAKZO_REPO_LAB_MODE = 'fallback'
        $env:DAKZO_REPO_LAB_COMMIT = $commit
        $env:DAKZO_REPO_LAB_SINGLE_RUN = $SingleRun
        $env:DAKZO_REPO_LAB_FOCUSED_RUN = $FocusedRun
        Write-Host "repository_fallback_run_id=$env:DAKZO_REPO_LAB_RUN"
        & cargo test --locked --manifest-path $manifest repository_lab::analysis::intelligence::focused::fallback::tests::owner_fallback -- --ignored --exact --nocapture --test-threads=1
        if ($LASTEXITCODE -ne 0) { throw 'Fallback not accepted; preserve the original run.' }
        Write-Host 'Status: REPOSITORY_FALLBACK_PASSED_PENDING_REVIEW'
    }
} finally {
    foreach ($key in $vars) { Remove-Item "Env:$key" -ErrorAction SilentlyContinue }
    Pop-Location
}
