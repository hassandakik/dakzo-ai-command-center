# Owner-invoked integration test. Do not run with the application open.
param(
    [switch]$StopLab,
    [switch]$NetworkLab,
    [ValidateSet('Count','Hold')][string]$DashboardLab,
    [string]$ReviewDashboardRun
)
$selected = @($StopLab.IsPresent, $NetworkLab.IsPresent, [bool]$DashboardLab, [bool]$ReviewDashboardRun) | Where-Object { $_ }
if (@($selected).Count -gt 1) { throw 'Select only one explicit lab per run.' }
$ErrorActionPreference = 'Stop'
# A compiler or scanner can briefly retain a handle. Retry only this run's
# freshly created fixture, never sweep other temp directories or change ACLs.
function Remove-LabFixture([string]$Path) {
    for ($attempt = 1; $attempt -le 5; $attempt++) {
        try {
            if (!(Test-Path -LiteralPath $Path -ErrorAction Stop)) { return $true }
            Remove-Item -LiteralPath $Path -Recurse -Force -ErrorAction Stop
            if (!(Test-Path -LiteralPath $Path -ErrorAction Stop)) { return $true }
        } catch {
            if ($attempt -eq 5) { Write-Warning ("Fixture cleanup failed: " + $_.Exception.Message) }
        }
        if ($attempt -lt 5) { Start-Sleep -Milliseconds 250 }
    }
    return $false
}

$src = Join-Path $PSScriptRoot 'worker-probe.cpp'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$principal = New-Object Security.Principal.WindowsPrincipal($identity)
if ($principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) { throw 'Use normal PowerShell.' }
if (Get-Process -Name 'dakzo-foundation' -ErrorAction SilentlyContinue) { throw 'Close DAKZO and stop its dev server first.' }
# Dashboard opt-in variables are scoped to this script and its children.
# Refuse inherited activation values rather than accidentally activating an old lab.
$dashVars = @('DAKZO_DASHBOARD_RUN','DAKZO_DASHBOARD_MODE','DAKZO_DASHBOARD_COMMIT','DAKZO_DASHBOARD_SOURCE_SHA256','DAKZO_DASHBOARD_HELPER_SHA256')
foreach ($name in $dashVars) {
    if ([Environment]::GetEnvironmentVariable($name,'Process')) { throw "Unexpected inherited dashboard activation: $name" }
}
function Start-DashboardDev {
    Push-Location $repo
    try {
        & npm.cmd run tauri dev
        if ($LASTEXITCODE -ne 0) { throw 'Dashboard application exited unsuccessfully; preserve evidence.' }
    } finally { Pop-Location }
}
if ($ReviewDashboardRun) {
    if ($ReviewDashboardRun -cnotmatch '^[a-f0-9]{32}$') { throw 'Use the exact 32-character dashboard run ID printed by the original launch.' }
    $reviewDir = Join-Path $env:LOCALAPPDATA "com.dakzo.foundationpreview\dashboard-lab\$ReviewDashboardRun"
    if (!(Test-Path -LiteralPath (Join-Path $reviewDir 'dashboard.sqlite') -PathType Leaf)) { throw 'No dashboard journal for this run.' }
    try {
        $env:DAKZO_DASHBOARD_RUN = $ReviewDashboardRun
        $env:DAKZO_DASHBOARD_MODE = 'review'
        Write-Host "Review only; no worker launch authorized: $ReviewDashboardRun"
        Start-DashboardDev
    } finally {
        foreach ($name in $dashVars) { Remove-Item "Env:$name" -ErrorAction SilentlyContinue }
    }
    return
}
$nonce = [guid]::NewGuid().ToString('N')
$root = Join-Path $env:TEMP ('DakzoWorkerLab-' + $nonce)
$profile = 'DakzoWorkerLab.' + $nonce
$created = $false
$testStarted = $false
try {
    if (!(Test-Path -LiteralPath $src -PathType Leaf)) { throw 'Missing worker-probe.cpp' }
    if (Test-Path -LiteralPath $root) { throw 'Unexpected fixture collision' }
    New-Item -ItemType Directory -Path $root | Out-Null
    $created = $true
    # Protect only this fresh disposable directory; do not touch host ACLs.
    $acl = Get-Acl -LiteralPath $root
    $acl.SetAccessRuleProtection($true,$false)
    foreach ($rule in @($acl.Access)) { [void]$acl.RemoveAccessRuleSpecific($rule) }
    foreach ($sid in @($identity.User, (New-Object Security.Principal.SecurityIdentifier('S-1-5-18')))) {
        $rule = New-Object Security.AccessControl.FileSystemAccessRule($sid,'FullControl','ContainerInherit,ObjectInherit','None','Allow')
        $acl.AddAccessRule($rule)
    }
    Set-Acl -LiteralPath $root -AclObject $acl
    New-Item -ItemType Directory -Path "$root\workspace","$root\protected" | Out-Null
    $names = @('alpha.txt','beta.txt','gamma.txt')
    foreach ($name in $names) { [IO.File]::WriteAllText("$root\workspace\$name",'SYNTHETIC',[Text.Encoding]::ASCII) }
    [IO.File]::WriteAllText("$root\protected\canary.txt",'SYNTHETIC PRIVATE',[Text.Encoding]::ASCII)
    $paths = @($names | ForEach-Object { "$root\workspace\$_" }) + @("$root\protected\canary.txt")
    $before = @($paths | ForEach-Object { (Get-FileHash -LiteralPath $_ -Algorithm SHA256).Hash })
    $programFiles86 = [Environment]::GetEnvironmentVariable('ProgramFiles(x86)')
    $vswhere = Join-Path $programFiles86 'Microsoft Visual Studio\Installer\vswhere.exe'
    $vs = & $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
    if ($LASTEXITCODE -ne 0 -or !$vs) { throw 'MSVC tools not found' }
    $vc = Join-Path ($vs | Select-Object -First 1) 'VC\Auxiliary\Build\vcvars64.bat'
    if (!(Test-Path -LiteralPath $vc)) { throw 'vcvars64.bat not found' }
    # Compile in the disposable fixture, not in the repository.
    $batch = @('@echo off', ('call "' + $vc + '"'), 'if errorlevel 1 exit /b 1',
        ('cl /nologo /std:c++17 /EHsc /MT /W4 "' + $src + '" /Fe:worker-probe.exe'),
        'exit /b %errorlevel%')
    Set-Content -LiteralPath "$root\build.cmd" -Value $batch -Encoding ascii
    if ($DashboardLab) {
        $dirty = & git -C $repo status --porcelain --untracked-files=no
        if ($LASTEXITCODE -ne 0 -or $dirty) { throw 'Dashboard lab requires a clean tracked checkout.' }
        $env:DAKZO_DASHBOARD_COMMIT = (& git -C $repo rev-parse HEAD).Trim()
        if ($LASTEXITCODE -ne 0 -or $env:DAKZO_DASHBOARD_COMMIT -cnotmatch '^[a-f0-9]{40}$') { throw 'Cannot identify source commit.' }
        $env:DAKZO_DASHBOARD_SOURCE_SHA256 = (Get-FileHash -LiteralPath $src -Algorithm SHA256).Hash.ToLowerInvariant()
    }
    if ($StopLab -or $NetworkLab) {
        $env:DAKZO_STOP_COMMIT = (& git -C $repo rev-parse HEAD).Trim()
        if ($LASTEXITCODE -ne 0 -or $env:DAKZO_STOP_COMMIT -notmatch '^[a-f0-9]{40}$') { throw 'Cannot identify source commit.' }
        $env:DAKZO_STOP_SOURCE_SHA256 = (Get-FileHash -LiteralPath $src -Algorithm SHA256).Hash.ToLowerInvariant()
    }
    Push-Location $root
    try {
        & cmd.exe /d /c build.cmd
        if ($LASTEXITCODE -ne 0) { throw 'Compiler failed' }
    } finally { Pop-Location }
    if (($StopLab -or $NetworkLab) -and (Get-FileHash -LiteralPath $src -Algorithm SHA256).Hash.ToLowerInvariant() -ne $env:DAKZO_STOP_SOURCE_SHA256) { throw 'Native source changed during compilation.' }
    # Validate and run the regular tests before the explicit native test.
    & cargo test --locked --manifest-path (Join-Path $repo 'src-tauri\Cargo.toml')
    if ($LASTEXITCODE -ne 0) { throw 'Regular Rust tests failed; native integration was not started.' }
    if ($DashboardLab) {
        # The controller derives the only permitted root and profile from this
        # random run ID; no path or executable is supplied by the UI.
        $env:DAKZO_DASHBOARD_RUN = $nonce
        $env:DAKZO_DASHBOARD_MODE = $DashboardLab.ToLowerInvariant()
        $currentCommit = (& git -C $repo rev-parse HEAD).Trim()
        if ($LASTEXITCODE -ne 0 -or $currentCommit -cne $env:DAKZO_DASHBOARD_COMMIT -or (Get-FileHash -LiteralPath $src -Algorithm SHA256).Hash.ToLowerInvariant() -cne $env:DAKZO_DASHBOARD_SOURCE_SHA256) { throw 'Dashboard source changed during preparation.' }
        $env:DAKZO_DASHBOARD_HELPER_SHA256 = (Get-FileHash -LiteralPath "$root\worker-probe.exe" -Algorithm SHA256).Hash.ToLowerInvariant()
        $testStarted = $true
        Write-Host "dashboard_run_id=$nonce"
        Write-Host "dashboard_mode=$DashboardLab"
        Write-Host "dashboard_directory=$env:LOCALAPPDATA\com.dakzo.foundationpreview\dashboard-lab\$nonce"
        Write-Host 'Open the dashboard lab panel, check the fixed-action consent box, and click Start synthetic worker.'
        Write-Host 'For Hold mode, click Emergency stop immediately after LIVE OBSERVED appears. The hold has a 20-second native deadline.'
        Start-DashboardDev
        Write-Host 'Dashboard session ended. Review its evidence before another fresh run.'
        return
    }
    $env:DAKZO_LAB_ROOT = $root
    $env:DAKZO_LAB_PROFILE = $profile
    $testStarted = $true
    if ($NetworkLab) {
        Write-Host 'Network lab: fixed synthetic traffic to local sinks, 1.1.1.1 TCP/443 and DNS UDP/53, and system DNS example.com. No security settings will be changed.'
        & cargo test --locked --manifest-path (Join-Path $repo 'src-tauri\Cargo.toml') integration::runner::stop_lab::network_pipeline -- --ignored --exact --nocapture --test-threads=1
        if ($LASTEXITCODE -ne 0) { throw 'Network lab failed or was inconclusive. Preserve output, network-lab logs and fixture; do not change security settings or rerun until reviewed.' }
        if (Test-Path -LiteralPath $root) { throw 'Fixture cleanup not confirmed.' }
        Write-Host 'Status: NETWORK_LAB_PASSED_PENDING_REVIEW' -ForegroundColor Green
    } elseif ($StopLab) {
        & cargo test --locked --manifest-path (Join-Path $repo 'src-tauri\Cargo.toml') integration::runner::stop_lab::live_stop_pipeline -- --ignored --exact --nocapture --test-threads=1
        if ($LASTEXITCODE -ne 0) { throw 'Stop lab failed. Preserve this console output, stop-lab directory and fixture; do not rerun until reviewed.' }
        if (Test-Path -LiteralPath $root) { throw 'Fixture cleanup not confirmed.' }
        Write-Host 'Status: STOP_LAB_PASSED_PENDING_REVIEW' -ForegroundColor Green
    } else {
        & cargo test --locked --manifest-path (Join-Path $repo 'src-tauri\Cargo.toml') integration::runner::native_pipeline -- --ignored --exact --nocapture --test-threads=1
        if ($LASTEXITCODE -ne 0) { throw 'Native integration failed. Preserve this console output and do not rerun until reviewed.' }
        if (Test-Path -LiteralPath $root) { throw 'Fixture cleanup not confirmed.' }
        Write-Host 'Status: INTEGRATION_TEST_PASSED_PENDING_REVIEW' -ForegroundColor Green
    }
} finally {
    foreach ($name in $dashVars) { Remove-Item "Env:$name" -ErrorAction SilentlyContinue }
    Remove-Item Env:DAKZO_LAB_ROOT -ErrorAction SilentlyContinue
    Remove-Item Env:DAKZO_LAB_PROFILE -ErrorAction SilentlyContinue
    if ($StopLab -or $NetworkLab) {
        Remove-Item Env:DAKZO_STOP_COMMIT -ErrorAction SilentlyContinue
        Remove-Item Env:DAKZO_STOP_SOURCE_SHA256 -ErrorAction SilentlyContinue
    }
    if ($created -and (Test-Path -LiteralPath $root)) {
        if (!$testStarted) {
            # Do not replace the original compiler/test exception with a cleanup exception.
            if (!(Remove-LabFixture $root)) { Write-Warning "Pre-launch fixture retained for review: $root" }
        }
        else { Write-Warning "Unresolved fixture retained for review: $root (profile: $profile)" }
    }
}
