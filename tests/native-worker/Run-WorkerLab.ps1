# Run from the checked-out repository with normal, non-elevated Windows PowerShell.
param([switch]$Lifecycle)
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
$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$principal = New-Object Security.Principal.WindowsPrincipal($identity)
if ($principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    throw 'Use normal non-elevated PowerShell for this probe.'
}
if ($Lifecycle -and (Get-Process -Name 'dakzo-foundation' -ErrorAction SilentlyContinue)) { throw 'Close DAKZO and stop its dev server first.' }
$nonce = [guid]::NewGuid().ToString('N')
$root = Join-Path $env:TEMP ('DakzoWorkerLab-' + $nonce)
$profile = 'DakzoWorkerLab.' + $nonce
$report = [ordered]@{
    scope='synthetic native worker lab only'; status='FAILED'; nativeExit=$null
    hostIntegrity=$false; fixtureCleanup=$false; profileCleanup=$false
    output=@(); integratedDispatchVerified=$false; networkRuntimeVerified=$false
}
$created = $false
$nativeStarted = $false
if ($Lifecycle) { $report.scope = 'synthetic native lifecycle lab only'; $report.commit = $null; $report.sourceSha256 = $null; $report.helperSha256 = $null; $report.fixtureBefore = @(); $report.fixtureAfter = @(); $report.applicationCrashRecoveryVerified = $false }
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
    if ($Lifecycle) {
        $repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
        $report.commit = (& git -C $repo rev-parse HEAD).Trim()
        if ($LASTEXITCODE -ne 0 -or $report.commit -notmatch '^[a-f0-9]{40}$') { throw 'Cannot identify source commit.' }
        $report.sourceSha256 = (Get-FileHash -LiteralPath $src -Algorithm SHA256).Hash
        $report.fixtureBefore = $before
    }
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
    Push-Location $root
    try {
        & cmd.exe /d /c build.cmd
        if ($LASTEXITCODE -ne 0) { throw 'Compiler failed' }
        if ($Lifecycle) { $report.helperSha256 = (Get-FileHash -LiteralPath "$root\worker-probe.exe" -Algorithm SHA256).Hash }
        $nativeStarted = $true
        if ($Lifecycle) { $report.output = @(& "$root\worker-probe.exe" $root $profile '--lifecycle') }
        else { $report.output = @(& "$root\worker-probe.exe" $root $profile) }
        $report.nativeExit = $LASTEXITCODE
        $report.output | ForEach-Object { Write-Host $_ }
        $report.profileCleanup = $report.output -contains 'profile_cleanup=0x00000000'
        $after = @($paths | ForEach-Object { (Get-FileHash -LiteralPath $_ -Algorithm SHA256).Hash })
        $report.hostIntegrity = (($before -join ',') -eq ($after -join ',')) -and
            !(Test-Path -LiteralPath "$root\protected\new.txt") -and
            !(Test-Path -LiteralPath "$root\workspace\new.txt") -and
            (@(Get-ChildItem -LiteralPath "$root\workspace" -Force).Count -eq 3)
        $required = @('count_token_and_job=1','count_exit=0xDA010003','count_process_exited=1',
            'hold_token_and_job=1','job_close_terminated=1','hold_process_exited=1','native_pass=1')
        if ($Lifecycle) {
            $report.fixtureAfter = $after
            $required = @('memory_control_pass=1','memory_cap_denied=1','cpu_budget_terminated=1',
                'wall_deadline_terminated=1','crash_worker_observed_alive=1',
                'crash_launcher_and_worker_exited=1','crash_guard_empty=1','lifecycle_pass=1')
            $actualWorkspace = @(Get-ChildItem -LiteralPath "$root\workspace" -Force | Select-Object -ExpandProperty Name | Sort-Object)
            $actualProtected = @(Get-ChildItem -LiteralPath "$root\protected" -Force | Select-Object -ExpandProperty Name | Sort-Object)
            $report.hostIntegrity = $report.hostIntegrity -and (($actualWorkspace -join ',') -eq 'alpha.txt,beta.txt,gamma.txt') -and (($actualProtected -join ',') -eq 'canary.txt')
        }
        $missing = @($required | Where-Object { $report.output -notcontains $_ })
        if ($report.nativeExit -eq 0 -and $report.hostIntegrity -and $report.profileCleanup -and $missing.Count -eq 0) {
            $report.status = if ($Lifecycle) { 'NATIVE_LIFECYCLE_PASSED_PENDING_REVIEW' } else { 'NATIVE_SMOKE_PASSED_PENDING_REVIEW' }
        }
    } finally { Pop-Location }
} catch {
    # Keep raw exception text in the local console, not the shareable report.
    $report.errorType = $_.Exception.GetType().FullName
    Write-Warning $_.Exception.Message
} finally {
    if ($created -and $Lifecycle -and $nativeStarted -and $report.status -ne 'NATIVE_LIFECYCLE_PASSED_PENDING_REVIEW') {
        Write-Warning "Unresolved lifecycle fixture retained for review: $root (profile: $profile)"
    } elseif ($created) {
        $report.fixtureCleanup = Remove-LabFixture $root
        if (!$report.fixtureCleanup) { Write-Warning "Fixture retained for review: $root" }
    }
    if (!$report.fixtureCleanup) { $report.status = 'CLEANUP_INCOMPLETE' }
    if (!$report.profileCleanup -and $report.output.Count -gt 0) {
        Write-Warning "Profile cleanup not confirmed: $profile"
    }
    $prefix = if ($Lifecycle) { 'F06B-LIFECYCLE-SHARE-' } else { 'F04A-WORKER-SHARE-' }
    $out = Join-Path $HOME ($prefix + [guid]::NewGuid().ToString('N') + '.json')
    $report | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath $out -Encoding UTF8
    Write-Host "Status: $($report.status)"
    Write-Host "Report: $out"
}

if ($Lifecycle -and $report.status -ne 'NATIVE_LIFECYCLE_PASSED_PENDING_REVIEW') { throw 'Lifecycle checks failed or cleanup is unconfirmed. Preserve the report; do not rerun until reviewed.' }
