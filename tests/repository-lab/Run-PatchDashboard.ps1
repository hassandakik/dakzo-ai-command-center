# Phase 9D: one accepted AI proposal, disposable GUI editing only.
[CmdletBinding(DefaultParameterSetName='Live')]
param(
    [Parameter(Mandatory=$true,ParameterSetName='Live')][switch]$DisposableOnlyConfirmed,
    [Parameter(Mandatory=$true,ParameterSetName='Review')][string]$ReviewRun
)
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$principal = New-Object Security.Principal.WindowsPrincipal($identity)
if ($principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) { throw 'Use ordinary non-administrator PowerShell.' }
if (Get-Process -Name 'dakzo-foundation' -ErrorAction SilentlyContinue) { throw 'Close DAKZO and its development server.' }
if (Get-ChildItem Env: | Where-Object { $_.Name -match '^DAKZO_(MODEL_|DASHBOARD_|REPO_LAB_|REPO_LIVE_|REAL_|PATCH_|VALIDATION_|PROPOSAL_|CODE_PROPOSAL_)' }) { throw 'Inherited lab activation detected.' }
$vars = @('DAKZO_PATCH_UI_RUN','DAKZO_PATCH_UI_MODE','DAKZO_PATCH_UI_COMMIT','DAKZO_PATCH_UI_PYTHON')
Push-Location $repo
try {
    $dirty = & git status --porcelain --untracked-files=no
    if ($LASTEXITCODE -ne 0 -or $dirty) { throw 'A clean tracked checkout is required.' }
    $commit = (& git rev-parse HEAD).Trim()
    if ($LASTEXITCODE -ne 0 -or $commit -cnotmatch '^[a-f0-9]{40}$') { throw 'Cannot identify implementation revision.' }
    if ($PSCmdlet.ParameterSetName -eq 'Review') {
        if ($ReviewRun -cnotmatch '^[a-f0-9]{32}$') { throw 'Use the original GUI patch run ID.' }
        $env:DAKZO_PATCH_UI_RUN = $ReviewRun
        $env:DAKZO_PATCH_UI_MODE = 'review'
    } else {
        if (!$DisposableOnlyConfirmed) { throw 'Explicit disposable-only confirmation required.' }
        $python = Get-Command python.exe -All -CommandType Application -ErrorAction SilentlyContinue |
            Where-Object { $_.Source -notmatch '[\\/]WindowsApps[\\/]' } | Select-Object -First 1
        if (!$python) { throw 'The previously validated local CPython python.exe must be on PATH.' }
        $item = Get-Item -LiteralPath $python.Source -Force
        if ($item.PSIsContainer -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) { throw 'Python executable is not a plain file.' }
        $hash = (Get-FileHash -LiteralPath $item.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
        if ($hash -cne '03168c01b7b7491423350e82c26fee71f35b43694d1319d3c668bda6903a0c38') { throw 'Python differs from the accepted 9B executable.' }
        $current = (& git rev-parse HEAD).Trim()
        $dirty = & git status --porcelain --untracked-files=no
        if ($LASTEXITCODE -ne 0 -or $dirty -or $current -cne $commit) { throw 'Checkout changed during preparation.' }
        $env:DAKZO_PATCH_UI_RUN = [guid]::NewGuid().ToString('N')
        $env:DAKZO_PATCH_UI_MODE = 'live'
        $env:DAKZO_PATCH_UI_COMMIT = $commit
        $env:DAKZO_PATCH_UI_PYTHON = $item.FullName
    }
    Write-Host "patch_dashboard_run_id=$env:DAKZO_PATCH_UI_RUN"
    Write-Host "patch_dashboard_mode=$env:DAKZO_PATCH_UI_MODE"
    Write-Host "patch_dashboard_directory=$env:LOCALAPPDATA\com.dakzo.foundationpreview\patch-dashboard-lab\$env:DAKZO_PATCH_UI_RUN"
    Write-Host 'One verified AI patch, disposable workspace only. No inference or real project edits.'
    & npm.cmd run tauri dev
    if ($LASTEXITCODE -ne 0) { throw 'Application exit unsuccessful; preserve the run evidence.' }
} finally {
    foreach ($key in $vars) { Remove-Item "Env:$key" -ErrorAction SilentlyContinue }
    Pop-Location
}
