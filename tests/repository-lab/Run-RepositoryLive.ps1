# Phase 8D2: one-shot fixed repository analysis or offline evidence review.
[CmdletBinding(DefaultParameterSetName='Live')]
param(
    [Parameter(Mandatory=$true,ParameterSetName='Live')][string]$AnalysisRun,
    [Parameter(Mandatory=$true,ParameterSetName='Live')][switch]$LocalOnlyConfirmed,
    [Parameter(Mandatory=$true,ParameterSetName='Review')][string]$ReviewRun
)
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$principal = New-Object Security.Principal.WindowsPrincipal($identity)
if ($principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) { throw 'Use ordinary non-administrator PowerShell.' }
if (Get-Process -Name 'dakzo-foundation' -ErrorAction SilentlyContinue) { throw 'Close DAKZO and its development server.' }
if (Get-ChildItem Env: | Where-Object { $_.Name -match '^DAKZO_(MODEL_|DASHBOARD_|REPO_LAB_|REPO_LIVE_)' }) { throw 'Inherited lab activation detected.' }
$vars = @('DAKZO_REPO_LIVE_RUN','DAKZO_REPO_LIVE_MODE','DAKZO_REPO_LIVE_PRIOR','DAKZO_REPO_LIVE_COMMIT')
Push-Location $repo
try {
    $dirty = & git status --porcelain --untracked-files=no
    if ($LASTEXITCODE -ne 0 -or $dirty) { throw 'A clean tracked checkout is required.' }
    $commit = (& git rev-parse HEAD).Trim()
    if ($LASTEXITCODE -ne 0 -or $commit -cnotmatch '^[a-f0-9]{40}$') { throw 'Cannot identify source commit.' }
    if ($PSCmdlet.ParameterSetName -eq 'Review') {
        if ($ReviewRun -cnotmatch '^[a-f0-9]{32}$') { throw 'Use the original live run ID.' }
        $env:DAKZO_REPO_LIVE_RUN = $ReviewRun
        $env:DAKZO_REPO_LIVE_MODE = 'review'
    } else {
        if (!$LocalOnlyConfirmed -or $AnalysisRun -cnotmatch '^[a-f0-9]{32}$') { throw 'Confirm local-only Ollama and supply the verified analysis run ID.' }
        $listeners = @(Get-NetTCPConnection -State Listen -LocalPort 11434 -ErrorAction Stop)
        if (!$listeners -or @($listeners | Where-Object { $_.LocalAddress -notin @('127.0.0.1','::1') }).Count -or
            !(@($listeners | Where-Object { $_.LocalAddress -eq '127.0.0.1' }).Count)) { throw 'Ollama must listen only on loopback with IPv4 available.' }
        foreach ($listener in $listeners) {
            if ((Get-Process -Id $listener.OwningProcess -ErrorAction Stop).ProcessName -ine 'ollama') { throw 'Unexpected process owns model endpoint.' }
        }
        & cargo test --locked --manifest-path (Join-Path $repo 'src-tauri\Cargo.toml')
        if ($LASTEXITCODE -ne 0) { throw 'Regression tests failed.' }
        $current = (& git rev-parse HEAD).Trim()
        $dirty = & git status --porcelain --untracked-files=no
        if ($LASTEXITCODE -ne 0 -or $dirty -or $current -cne $commit) { throw 'Checkout changed during preparation.' }
        $env:DAKZO_REPO_LIVE_RUN = [guid]::NewGuid().ToString('N')
        $env:DAKZO_REPO_LIVE_MODE = 'live'
        $env:DAKZO_REPO_LIVE_PRIOR = $AnalysisRun
        $env:DAKZO_REPO_LIVE_COMMIT = $commit
    }
    Write-Host "repository_live_run_id=$env:DAKZO_REPO_LIVE_RUN"
    Write-Host "repository_live_mode=$env:DAKZO_REPO_LIVE_MODE"
    Write-Host "repository_live_directory=$env:LOCALAPPDATA\com.dakzo.foundationpreview\repository-lab\$env:DAKZO_REPO_LIVE_RUN"
    & npm.cmd run tauri dev
    if ($LASTEXITCODE -ne 0) { throw 'Application exit unsuccessful; preserve the run evidence.' }
} finally {
    foreach ($key in $vars) { Remove-Item "Env:$key" -ErrorAction SilentlyContinue }
    Pop-Location
}
