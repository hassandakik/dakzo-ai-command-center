# Phase 9C: revised fixed-target single-code-string proposal; preview only.
[CmdletBinding(DefaultParameterSetName='Generate')]
param(
    [Parameter(Mandatory=$true,ParameterSetName='Generate')][switch]$LocalOnlyConfirmed,
    [Parameter(Mandatory=$true,ParameterSetName='Review')][string]$ReviewRun
)
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$principal = New-Object Security.Principal.WindowsPrincipal($identity)
if ($principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) { throw 'Use ordinary non-administrator PowerShell.' }
if (Get-Process -Name 'dakzo-foundation' -ErrorAction SilentlyContinue) { throw 'Close DAKZO and its development server.' }
if (Get-ChildItem Env: | Where-Object { $_.Name -match '^DAKZO_(MODEL_|DASHBOARD_|REPO_LAB_|REPO_LIVE_|REAL_|PATCH_|VALIDATION_|PROPOSAL_|CODE_PROPOSAL_)' }) { throw 'Inherited lab activation detected.' }
$vars = @('DAKZO_CODE_PROPOSAL_RUN','DAKZO_CODE_PROPOSAL_MODE','DAKZO_CODE_PROPOSAL_COMMIT')
Push-Location $repo
try {
    $dirty = & git status --porcelain --untracked-files=no
    if ($LASTEXITCODE -ne 0 -or $dirty) { throw 'A clean tracked checkout is required.' }
    $commit = (& git rev-parse HEAD).Trim()
    if ($LASTEXITCODE -ne 0 -or $commit -cnotmatch '^[a-f0-9]{40}$') { throw 'Cannot identify implementation revision.' }
    $manifest = Join-Path $repo 'src-tauri\Cargo.toml'
    $mode = $PSCmdlet.ParameterSetName.ToLowerInvariant()
    if ($mode -eq 'generate') {
        if (!$LocalOnlyConfirmed) { throw 'Explicit local-only proposal consent required.' }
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
    if ($run -cnotmatch '^[a-f0-9]{32}$') { throw 'Use the original AI proposal run ID.' }
    $current = (& git rev-parse HEAD).Trim()
    $dirty = & git status --porcelain --untracked-files=no
    if ($LASTEXITCODE -ne 0 -or $dirty -or $current -cne $commit) { throw 'Checkout changed during preparation.' }
    $env:DAKZO_CODE_PROPOSAL_RUN = $run
    $env:DAKZO_CODE_PROPOSAL_MODE = $mode
    $env:DAKZO_CODE_PROPOSAL_COMMIT = $commit
    Write-Host "ai_patch_run_id=$run"
    Write-Host "ai_patch_mode=$mode"
    Write-Host 'One revised single-code-string synthetic test proposal only. No source execution, patch application or project edit.'
    $test = "repository_lab::analysis::intelligence::focused::fallback::controlled_edit::validation::proposal::single_code::tests::owner_$mode"
    & cargo test --locked --manifest-path $manifest $test -- --ignored --exact --nocapture --test-threads=1
    if ($LASTEXITCODE -ne 0) { throw 'Proposal not accepted or uncertain. Preserve original evidence; no automatic retry.' }
    Write-Host "Status: AI_PATCH_$($mode.ToUpperInvariant())_PASSED_PENDING_REVIEW"
} finally {
    foreach ($key in $vars) { Remove-Item "Env:$key" -ErrorAction SilentlyContinue }
    Pop-Location
}
