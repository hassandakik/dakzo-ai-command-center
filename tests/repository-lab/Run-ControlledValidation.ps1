# Phase 9B: fixed synthetic Python validation, no live project execution.
[CmdletBinding(DefaultParameterSetName='Validate')]
param(
    [Parameter(Mandatory=$true,ParameterSetName='Validate')][switch]$ValidateFixedFixture,
    [Parameter(Mandatory=$true,ParameterSetName='Review')][string]$ReviewRun
)
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$principal = New-Object Security.Principal.WindowsPrincipal($identity)
if ($principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) { throw 'Use ordinary non-administrator PowerShell.' }
if (Get-Process -Name 'dakzo-foundation' -ErrorAction SilentlyContinue) { throw 'Close DAKZO and its development server.' }
if (Get-ChildItem Env: | Where-Object { $_.Name -match '^DAKZO_(MODEL_|DASHBOARD_|REPO_LAB_|REPO_LIVE_|REAL_|PATCH_|VALIDATION_)' }) { throw 'Inherited lab activation detected.' }
$vars = @('DAKZO_VALIDATION_RUN','DAKZO_VALIDATION_MODE','DAKZO_VALIDATION_COMMIT','DAKZO_VALIDATION_PYTHON')
Push-Location $repo
try {
    $dirty = & git status --porcelain --untracked-files=no
    if ($LASTEXITCODE -ne 0 -or $dirty) { throw 'A clean tracked checkout is required.' }
    $commit = (& git rev-parse HEAD).Trim()
    if ($LASTEXITCODE -ne 0 -or $commit -cnotmatch '^[a-f0-9]{40}$') { throw 'Cannot identify implementation revision.' }
    $manifest = Join-Path $repo 'src-tauri\Cargo.toml'
    $mode = $PSCmdlet.ParameterSetName.ToLowerInvariant()
    if ($mode -eq 'validate') {
        if (!$ValidateFixedFixture) { throw 'Explicit fixed-fixture validation consent required.' }
        $python = Get-Command python.exe -All -CommandType Application -ErrorAction SilentlyContinue |
            Where-Object { $_.Source -notmatch '[\\/]WindowsApps[\\/]' } | Select-Object -First 1
        if (!$python) { throw 'A trusted installed CPython python.exe on PATH is required; no automatic installation.' }
        $item = Get-Item -LiteralPath $python.Source -Force
        if ($item.PSIsContainer -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) { throw 'Python executable is not a plain file.' }
        Write-Host "Trusted local Python selected from PATH: $($item.FullName)"
        & cargo test --locked --manifest-path $manifest
        if ($LASTEXITCODE -ne 0) { throw 'Regression tests failed.' }
        $run = [guid]::NewGuid().ToString('N')
        $env:DAKZO_VALIDATION_PYTHON = $item.FullName
    } else {
        $run = $ReviewRun
    }
    if ($run -cnotmatch '^[a-f0-9]{32}$') { throw 'Use the original validation run ID.' }
    $current = (& git rev-parse HEAD).Trim()
    $dirty = & git status --porcelain --untracked-files=no
    if ($LASTEXITCODE -ne 0 -or $dirty -or $current -cne $commit) { throw 'Checkout changed during preparation.' }
    $env:DAKZO_VALIDATION_RUN = $run
    $env:DAKZO_VALIDATION_MODE = $mode
    $env:DAKZO_VALIDATION_COMMIT = $commit
    Write-Host "controlled_validation_run_id=$run"
    Write-Host "controlled_validation_mode=$mode"
    Write-Host 'Three fixed disposable cases only; no model, arbitrary command or project edit.'
    $test = "repository_lab::analysis::intelligence::focused::fallback::controlled_edit::validation::tests::owner_$mode"
    & cargo test --locked --manifest-path $manifest $test -- --ignored --exact --nocapture --test-threads=1
    if ($LASTEXITCODE -ne 0) { throw 'Validation failed, rejected or uncertain. Preserve original files and evidence; no automatic retry.' }
    Write-Host "Status: CONTROLLED_VALIDATION_$($mode.ToUpperInvariant())_PASSED_PENDING_REVIEW"
} finally {
    foreach ($key in $vars) { Remove-Item "Env:$key" -ErrorAction SilentlyContinue }
    Pop-Location
}
