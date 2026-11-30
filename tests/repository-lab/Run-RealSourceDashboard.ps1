# Phase 8E3: owner-selected historical real-source reference audit review only.
[CmdletBinding()]
param([Parameter(Mandatory=$true)][string]$ReviewRun)
$ErrorActionPreference = 'Stop'
if ($ReviewRun -cnotmatch '^[a-f0-9]{32}$') { throw 'Use the original reference audit run ID.' }
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$principal = New-Object Security.Principal.WindowsPrincipal($identity)
if ($principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) { throw 'Use ordinary non-administrator PowerShell.' }
if (Get-Process -Name 'dakzo-foundation' -ErrorAction SilentlyContinue) { throw 'Close DAKZO and its development server.' }
if (Get-ChildItem Env: | Where-Object { $_.Name -match '^DAKZO_(MODEL_|DASHBOARD_|REPO_LAB_|REPO_LIVE_|REAL_SOURCE_|REAL_ANALYSIS_|REAL_AUDIT_|REAL_REVIEW_)' }) { throw 'Inherited lab activation detected.' }
Push-Location $repo
try {
    $dirty = & git status --porcelain --untracked-files=no
    if ($LASTEXITCODE -ne 0 -or $dirty) { throw 'A clean tracked checkout is required.' }
    $env:DAKZO_REAL_REVIEW_RUN = $ReviewRun
    Write-Host "Real-source dashboard review only: $ReviewRun"
    Write-Host 'Retained evidence and source copies only. No model invocation, live project read, execution or editing authorized.'
    & npm.cmd run tauri dev
    if ($LASTEXITCODE -ne 0) { throw 'Application exit unsuccessful.' }
} finally {
    Remove-Item Env:DAKZO_REAL_REVIEW_RUN -ErrorAction SilentlyContinue
    Pop-Location
}
