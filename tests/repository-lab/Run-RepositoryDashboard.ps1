# Phase 8D1: explicitly owner-selected historical repository review.
[CmdletBinding()]
param([Parameter(Mandatory=$true)][string]$ReviewRun)
$ErrorActionPreference = 'Stop'
if ($ReviewRun -cnotmatch '^[a-f0-9]{32}$') { throw 'Use the original fallback run ID.' }
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$principal = New-Object Security.Principal.WindowsPrincipal($identity)
if ($principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) { throw 'Use ordinary non-administrator PowerShell.' }
if (Get-Process -Name 'dakzo-foundation' -ErrorAction SilentlyContinue) { throw 'Close DAKZO and its development server.' }
if (Get-ChildItem Env: | Where-Object { $_.Name -match '^DAKZO_(MODEL_|DASHBOARD_|REPO_LAB_)' }) { throw 'Inherited lab activation detected.' }
$vars = @('DAKZO_REPO_LAB_RUN','DAKZO_REPO_LAB_MODE')
Push-Location $repo
try {
    $dirty = & git status --porcelain --untracked-files=no
    if ($LASTEXITCODE -ne 0 -or $dirty) { throw 'A clean tracked checkout is required.' }
    $env:DAKZO_REPO_LAB_RUN = $ReviewRun
    $env:DAKZO_REPO_LAB_MODE = 'dashboard_review'
    Write-Host "Repository dashboard review only: $ReviewRun"
    Write-Host 'No source scan, inference or execution authorized. Incomplete or modified evidence displays UNCERTAIN.'
    & npm.cmd run tauri dev
    if ($LASTEXITCODE -ne 0) { throw 'Application exit unsuccessful.' }
} finally {
    foreach ($key in $vars) { Remove-Item "Env:$key" -ErrorAction SilentlyContinue }
    Pop-Location
}
