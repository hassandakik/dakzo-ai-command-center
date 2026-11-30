# Phase 8C: focused two-request intelligence of an accepted fixed snapshot analysis.
[CmdletBinding(DefaultParameterSetName='Analyze')]
param(
    [Parameter(Mandatory=$true,ParameterSetName='Analyze')][string]$AnalysisRun,
    [Parameter(Mandatory=$true,ParameterSetName='Analyze')][switch]$LocalOnlyConfirmed,
    [Parameter(Mandatory=$true,ParameterSetName='Review')][string]$ReviewRun
)
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$principal = New-Object Security.Principal.WindowsPrincipal($identity)
if ($principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) { throw 'Use ordinary non-administrator PowerShell.' }
if (Get-Process -Name 'dakzo-foundation' -ErrorAction SilentlyContinue) { throw 'Close DAKZO and its development server.' }
if (Get-ChildItem Env: | Where-Object { $_.Name -match '^DAKZO_(MODEL_|DASHBOARD_|REPO_LAB_)' }) { throw 'Inherited lab activation detected.' }
$vars = @('DAKZO_REPO_LAB_RUN','DAKZO_REPO_LAB_MODE','DAKZO_REPO_LAB_COMMIT','DAKZO_REPO_LAB_PRIOR_RUN')
Push-Location $repo
try {
    $dirty = & git status --porcelain --untracked-files=no
    if ($LASTEXITCODE -ne 0 -or $dirty) { throw 'A clean tracked checkout is required.' }
    $commit = (& git rev-parse HEAD).Trim()
    if ($LASTEXITCODE -ne 0 -or $commit -cnotmatch '^[a-f0-9]{40}$') { throw 'Cannot identify source commit.' }
    $manifest = Join-Path $repo 'src-tauri\Cargo.toml'
    if ($PSCmdlet.ParameterSetName -eq 'Review') {
        if ($ReviewRun -cnotmatch '^[a-f0-9]{32}$') { throw 'Use original intelligence run ID.' }
        $env:DAKZO_REPO_LAB_RUN = $ReviewRun
        $env:DAKZO_REPO_LAB_MODE = 'focused_review'
        & cargo test --locked --manifest-path $manifest repository_lab::analysis::intelligence::focused::tests::owner_focused_review -- --ignored --exact --nocapture --test-threads=1
        if ($LASTEXITCODE -ne 0) { throw 'Intelligence evidence review failed.' }
        Write-Host 'Status: REPOSITORY_INTELLIGENCE_REVIEW_PASSED_PENDING_REVIEW'
    } else {
        if (!$LocalOnlyConfirmed) { throw 'Confirm the dedicated Ollama server is loopback-only with cloud disabled.' }
        if ($AnalysisRun -cnotmatch '^[a-f0-9]{32}$') { throw 'Use original passed analysis run ID, not a filesystem path.' }
        & cargo test --locked --manifest-path $manifest
        if ($LASTEXITCODE -ne 0) { throw 'Regression tests failed.' }
        $current = (& git rev-parse HEAD).Trim()
        $dirty = & git status --porcelain --untracked-files=no
        if ($LASTEXITCODE -ne 0 -or $dirty -or $current -cne $commit) { throw 'Checkout changed during preparation.' }
        $listeners = @(Get-NetTCPConnection -State Listen -LocalPort 11434 -ErrorAction Stop)
        if (!$listeners -or @($listeners | Where-Object { $_.LocalAddress -notin @('127.0.0.1','::1') }).Count -or
            !(@($listeners | Where-Object { $_.LocalAddress -eq '127.0.0.1' }).Count)) { throw 'Ollama must listen only on loopback with IPv4 available.' }
        foreach ($listener in $listeners) {
            $proc = Get-Process -Id $listener.OwningProcess -ErrorAction Stop
            if ($proc.ProcessName -ine 'ollama') { throw 'Unexpected process owns the model endpoint.' }
        }
        $env:DAKZO_REPO_LAB_RUN = [guid]::NewGuid().ToString('N')
        $env:DAKZO_REPO_LAB_MODE = 'focused'
        $env:DAKZO_REPO_LAB_COMMIT = $commit
        $env:DAKZO_REPO_LAB_PRIOR_RUN = $AnalysisRun
        Write-Host "repository_intelligence_run_id=$env:DAKZO_REPO_LAB_RUN"
        Write-Host 'Two focused bounded local intelligence requests; no source code execution. Retain every outcome.'
        & cargo test --locked --manifest-path $manifest repository_lab::analysis::intelligence::focused::tests::owner_focused -- --ignored --exact --nocapture --test-threads=1
        if ($LASTEXITCODE -ne 0) { throw 'Intelligence not accepted; preserve original run and report, do not retry automatically.' }
        Write-Host 'Status: REPOSITORY_INTELLIGENCE_PASSED_PENDING_REVIEW'
    }
} finally {
    foreach ($key in $vars) { Remove-Item "Env:$key" -ErrorAction SilentlyContinue }
    Pop-Location
}
