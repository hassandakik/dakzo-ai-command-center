# Phase 10A: natural-language planning only; no action dispatch.
[CmdletBinding(DefaultParameterSetName='Generate')]
param(
    [Parameter(Mandatory=$true,ParameterSetName='Generate')][switch]$LocalOnlyConfirmed,
    [Parameter(Mandatory=$true,ParameterSetName='Generate')][string]$Task,
    [Parameter(Mandatory=$true,ParameterSetName='Generate')][ValidateSet('http','run_ids','both','none')][string]$PermittedScope,
    [Parameter(Mandatory=$true,ParameterSetName='Review')][string]$ReviewRun
)
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$principal = New-Object Security.Principal.WindowsPrincipal($identity)
if ($principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) { throw 'Use ordinary non-administrator PowerShell.' }
if (Get-Process -Name 'dakzo-foundation' -ErrorAction SilentlyContinue) { throw 'Close DAKZO and its development server.' }
if (Get-ChildItem Env: | Where-Object { $_.Name -match '^DAKZO_(MODEL_|DASHBOARD_|REPO_LAB_|REPO_LIVE_|REAL_|PATCH_|VALIDATION_|PROPOSAL_|CODE_PROPOSAL_|PLANNER_)' }) { throw 'Inherited lab activation detected.' }
$vars = @('DAKZO_PLANNER_RUN','DAKZO_PLANNER_MODE','DAKZO_PLANNER_COMMIT','DAKZO_PLANNER_TASK','DAKZO_PLANNER_SCOPE')
Push-Location $repo
try {
    $dirty = & git status --porcelain --untracked-files=no
    if ($LASTEXITCODE -ne 0 -or $dirty) { throw 'A clean tracked checkout is required.' }
    $commit = (& git rev-parse HEAD).Trim()
    if ($LASTEXITCODE -ne 0 -or $commit -cnotmatch '^[a-f0-9]{40}$') { throw 'Cannot identify implementation revision.' }
    $manifest = Join-Path $repo 'src-tauri\Cargo.toml'
    $mode = $PSCmdlet.ParameterSetName.ToLowerInvariant()
    if ($mode -eq 'generate') {
        if (!$LocalOnlyConfirmed) { throw 'Explicit consent to send the task and two fixed excerpts to local Ollama is required.' }
        if ($Task.Length -lt 12 -or $Task.Length -gt 400 -or $Task -cnotmatch '^[ -~]+$' -or $Task.Trim() -cne $Task) { throw 'Use one printable ASCII task, 12 to 400 characters, no surrounding whitespace.' }
        & cargo test --locked --manifest-path $manifest
        if ($LASTEXITCODE -ne 0) { throw 'Regression tests failed.' }
        $listeners = @(Get-NetTCPConnection -State Listen -LocalPort 11434 -ErrorAction Stop)
        if (!$listeners -or @($listeners | Where-Object { $_.LocalAddress -notin @('127.0.0.1','::1') }).Count -or
            !(@($listeners | Where-Object { $_.LocalAddress -eq '127.0.0.1' }).Count)) { throw 'Ollama must listen only on loopback with IPv4 available.' }
        foreach ($listener in $listeners) {
            if ((Get-Process -Id $listener.OwningProcess -ErrorAction Stop).ProcessName -ine 'ollama') { throw 'Unexpected model endpoint owner.' }
        }
        $run = [guid]::NewGuid().ToString('N')
    } else { $run = $ReviewRun }
    if ($run -cnotmatch '^[a-f0-9]{32}$') { throw 'Use the original task planning run ID.' }
    $current = (& git rev-parse HEAD).Trim()
    $dirty = & git status --porcelain --untracked-files=no
    if ($LASTEXITCODE -ne 0 -or $dirty -or $current -cne $commit) { throw 'Checkout changed during preparation.' }
    $env:DAKZO_PLANNER_RUN = $run
    $env:DAKZO_PLANNER_MODE = $mode
    if ($mode -eq 'generate') {
        $env:DAKZO_PLANNER_COMMIT = $commit
        $env:DAKZO_PLANNER_TASK = $Task
        $env:DAKZO_PLANNER_SCOPE = $PermittedScope.ToLowerInvariant()
    }
    Write-Host "task_plan_run_id=$run"
    Write-Host "task_plan_mode=$mode"
    Write-Host 'One local planning request with two fixed real source excerpts. No step execution, edits or Git writes.'
    $test = "repository_lab::real_edit::planner::tests::owner_$mode"
    & cargo test --locked --manifest-path $manifest $test -- --ignored --exact --nocapture --test-threads=1
    if ($LASTEXITCODE -ne 0) { throw 'Plan not accepted or uncertain. Preserve original evidence; no automatic retry.' }
    Write-Host "Status: TASK_PLAN_$($mode.ToUpperInvariant())_PASSED_PENDING_REVIEW"
} finally {
    foreach ($key in $vars) { Remove-Item "Env:$key" -ErrorAction SilentlyContinue }
    Pop-Location
}
