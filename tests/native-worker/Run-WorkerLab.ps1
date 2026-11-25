# Run from the checked-out repository with normal, non-elevated Windows PowerShell.
$ErrorActionPreference = 'Stop'
$src = Join-Path $PSScriptRoot 'worker-probe.cpp'
$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$principal = New-Object Security.Principal.WindowsPrincipal($identity)
if ($principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    throw 'Use normal non-elevated PowerShell for this probe.'
}
$root = Join-Path $env:TEMP ('DakzoWorkerLab-' + [guid]::NewGuid().ToString('N'))
$profile = 'DakzoWorkerLab.' + [guid]::NewGuid().ToString('N')
$report = [ordered]@{
    scope='synthetic native worker lab only'; status='FAILED'; nativeExit=$null
    hostIntegrity=$false; fixtureCleanup=$false; profileCleanup=$false
    output=@(); integratedDispatchVerified=$false; networkRuntimeVerified=$false
}
$created = $false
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
    Push-Location $root
    try {
        & cmd.exe /d /c build.cmd
        if ($LASTEXITCODE -ne 0) { throw 'Compiler failed' }
        $report.output = @(& "$root\worker-probe.exe" $root $profile)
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
        $missing = @($required | Where-Object { $report.output -notcontains $_ })
        if ($report.nativeExit -eq 0 -and $report.hostIntegrity -and $report.profileCleanup -and $missing.Count -eq 0) {
            $report.status = 'NATIVE_SMOKE_PASSED_PENDING_REVIEW'
        }
    } finally { Pop-Location }
} catch {
    # Keep raw exception text in the local console, not the shareable report.
    $report.errorType = $_.Exception.GetType().FullName
    Write-Warning $_.Exception.Message
} finally {
    if ($created) {
        try { Remove-Item -LiteralPath $root -Recurse -Force; $report.fixtureCleanup = !(Test-Path -LiteralPath $root) }
        catch { Write-Warning 'Fixture cleanup failed' }
    }
    if (!$report.fixtureCleanup) { $report.status = 'CLEANUP_INCOMPLETE' }
    if (!$report.profileCleanup -and $report.output.Count -gt 0) {
        Write-Warning "Profile cleanup not confirmed: $profile"
    }
    $out = Join-Path $HOME ('F04A-WORKER-SHARE-' + [guid]::NewGuid().ToString('N') + '.json')
    $report | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath $out -Encoding UTF8
    Write-Host "Status: $($report.status)"
    Write-Host "Report: $out"
}
