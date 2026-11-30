# Phase 10F correction v2 / 11A-11B bounded security candidate.
# Run outside the repository, with ordinary Windows PowerShell and DAKZO closed.
[CmdletBinding()]
param([Parameter(Mandatory=$true)][switch]$SecurityLabConfirmed)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
if (!$SecurityLabConfirmed) { throw 'Explicit owner confirmation is required for the synthetic security lab.' }
if ($env:OS -cne 'Windows_NT') { throw 'This is a Windows-only owner qualification.' }
$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$principal = New-Object Security.Principal.WindowsPrincipal($identity)
if ($principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) { throw 'Use ordinary non-elevated PowerShell.' }
if (Get-Process -Name 'dakzo-foundation','dakzo_phase10d' -ErrorAction SilentlyContinue) { throw 'Close DAKZO and stop its dev server first.' }
if (@(Get-ChildItem Env: | Where-Object { $_.Name -match '^(GIT_|DAKZO_)' }).Count) { throw 'Inherited Git or DAKZO override detected.' }
$repo = (Resolve-Path -LiteralPath (Join-Path $env:USERPROFILE 'Documents\Codex\2026-11-26\task\phase10-worktree')).Path
$kit = (Resolve-Path -LiteralPath $PSScriptRoot).Path
if ($kit -ieq $repo -or $kit.StartsWith($repo + '\',[StringComparison]::OrdinalIgnoreCase)) { throw 'Extract this kit outside the worktree, e.g. Downloads.' }
$acceptedRun = 'a8e9ccaba0424cdd8535cb86f43f39f4'
$acceptedReport = 'd938196108e6428ebf5d563eed6a7b3583e8e9b1abd7399acc424a7ad5453152'
$acceptedCommit = '47c268bd73407e4dda2b611e1f1892768e45c144'
$previousRun = '5b0803e5b8d446c5af2be74f9e2545eb'
$pins = [ordered]@{
    'accepted-source-manifest.json' = 'ff26bccb6e35900dbaa3e16de62d9f0691b3bf99e224e72f746384e24a855eeb'
    'legacy-worker-probe.cpp' = '1b1d754c3809a9ac6b3df428f6cd23f57f8a1e7a6c90185fac3877a6118270e9'
    'phase10f-probe.cpp' = '33bafc77cc52617142186530c5cd99574e7a400f549a8a7affa65a700942ef1c'
    'policy-tests.cpp' = 'd2bc96aa468e7ea636a96cd9131ff3ef41388391f5918ab8f719975b78d74d07'
    'security-policy.hpp' = '58f6a6b9396bbb66d10b2a79e392f8e2573faacaeeed9a896ce18983d9a8a7d7'
}
function Get-Sha([string]$Path) { (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant() }
function Assert-Plain([string]$Path,[bool]$Directory) {
    $item=Get-Item -LiteralPath $Path -Force
    if ($item.PSIsContainer -ne $Directory -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) { throw "Unexpected file type or reparse point: $Path" }
}
function Plain-Relative([string]$Base,[string]$Relative) {
    if ($Relative -cnotmatch '^[A-Za-z0-9_./-]+$' -or $Relative.StartsWith('/') -or $Relative -match '(^|/)(\.|\.\.|\.git)(/|$)') { throw 'Invalid manifest path.' }
    $parts=$Relative.Split('/');$p=$Base
    Assert-Plain $p $true
    for($i=0;$i -lt $parts.Length;$i++) { $p=Join-Path $p $parts[$i];Assert-Plain $p ($i -lt $parts.Length-1) }
    return $p
}
function Save-NewText([string]$Path,[string]$Text) {
    $f=[IO.File]::Open($Path,[IO.FileMode]::CreateNew,[IO.FileAccess]::Write,[IO.FileShare]::None)
    try { $b=[Text.Encoding]::UTF8.GetBytes($Text);$f.Write($b,0,$b.Length);$f.Flush($true) } finally { $f.Dispose() }
}
function Assert-Kit {
    foreach($p in $pins.Keys) { if ((Get-Sha (Plain-Relative $kit $p)) -cne $pins[$p]) { throw "Kit checksum mismatch: $p" } }
}
Assert-Kit
$manifest=[IO.File]::ReadAllText((Join-Path $kit 'accepted-source-manifest.json')) | ConvertFrom-Json
if ($manifest.schema -ne 1 -or $manifest.implementation_commit -cne $acceptedCommit -or $manifest.accepted_10e_run -cne $acceptedRun -or $manifest.accepted_10e_report_sha256_from_review_log -cne $acceptedReport -or @($manifest.source_files).Count -ne 76) { throw 'Unexpected accepted source manifest.' }
function Assert-Sources {
    $seen=@{}
    foreach($entry in $manifest.source_files) {
        if($seen.ContainsKey($entry.path)) { throw 'Duplicate source path.' };$seen[$entry.path]=$true
        $p=Plain-Relative $repo $entry.path
        if((Get-Item -LiteralPath $p).Length -ne $entry.bytes -or (Get-Sha $p) -cne $entry.sha256) { throw "Accepted source differs: $($entry.path)" }
    }
    Write-Host 'phase10f_accepted_sources_verified=76/76'
}
$local=[Environment]::GetFolderPath([Environment+SpecialFolder]::LocalApplicationData)
if((Resolve-Path -LiteralPath $local).Path -ine (Resolve-Path -LiteralPath $env:LOCALAPPDATA).Path) { throw 'Local application data mismatch.' }
Assert-Plain $local $true
$app=Join-Path $local 'com.dakzo.foundationpreview';Assert-Plain $app $true
$oldBase=Join-Path $app 'phase10e-supervised-lab';Assert-Plain $oldBase $true
$oldRunDir=Join-Path $oldBase $acceptedRun;Assert-Plain $oldRunDir $true
$oldReport=Join-Path $oldRunDir 'workflow-final.json'
function Assert-AcceptedReport {
    Assert-Plain $oldReport $false
    if((Get-Sha $oldReport) -cne $acceptedReport) { throw 'Accepted 10E final report bytes differ. Preserve evidence.' }
    $old=[IO.File]::ReadAllText($oldReport)|ConvertFrom-Json
    if($old.run_id -cne $acceptedRun -or $old.status -cne 'PHASE_10E_SUPERVISED_VERIFIED' -or $old.restored_tracked_files -ne 78 -or $old.validation_passed -ne 1 -or $old.external_transmission -ne $false) { throw 'Accepted 10E report content differs.' }
    Write-Host "phase10f_accepted_10e_report_verified=$acceptedReport"
}
Assert-Sources;Assert-AcceptedReport
$git=(Get-Command git.exe -CommandType Application -ErrorAction Stop | Select-Object -First 1).Source
$head=@(& $git --no-optional-locks --no-replace-objects -C $repo -c core.fsmonitor=false rev-parse --verify HEAD)
if($LASTEXITCODE -ne 0 -or $head.Count -ne 1 -or $head[0] -cne $acceptedCommit){throw 'Unexpected Phase 10 worktree HEAD. Do not reset or clean.'}
$nonce=[Guid]::NewGuid().ToString('N');$base=Join-Path $app 'phase10f-security-lab'
Assert-Plain $base $true
$previousDir=Join-Path $base $previousRun;Assert-Plain $previousDir $true
function Previous-Records {
    $items=@(Get-ChildItem -LiteralPath $previousDir -Force | Sort-Object Name)
    if($items.Count -eq 0 -or $items.Count -gt 32){throw 'Previous failed attempt evidence inventory unexpected; do not delete it.'}
    foreach($item in $items){
        if($item.Name -cnotmatch '^[A-Za-z0-9_.-]+$'){throw 'Unexpected previous evidence name.'}
        Assert-Plain $item.FullName $false
        [pscustomobject]@{name=$item.Name;bytes=$item.Length;sha256=(Get-Sha $item.FullName)}
    }
}
$previousBefore=@(Previous-Records)
Write-Host "phase10f_previous_attempt_preserved=$previousRun"
$evidence=Join-Path $base $nonce
$temp=(Resolve-Path -LiteralPath $env:TEMP).Path;Assert-Plain $temp $true
$fixture=Join-Path $temp ('DakzoPhase10F-'+$nonce);$profile='DakzoPhase10F.'+$nonce
if((Test-Path -LiteralPath $evidence) -or (Test-Path -LiteralPath $fixture)){throw 'Unexpected run collision.'}
[void](New-Item -ItemType Directory -Path $evidence)
Write-Host "phase10f_run_id=$nonce"
Write-Host "phase10f_evidence=$evidence"
$report=[ordered]@{
    schema=2;candidate_revision='v2';run_id=$nonce;previous_attempt_run=$previousRun;previous_attempt_evidence_before=$previousBefore;previous_attempt_evidence_after=@();previous_attempt_unchanged=$false;scope='standalone bounded Windows synthetic security lab; preparation for 11A/11B';status='PHASE_10F_FAILED_OR_INCONCLUSIVE';
    accepted_10e_run=$acceptedRun;accepted_10e_report_sha256=$acceptedReport;implementation_commit=$acceptedCommit;
    source_bundle_sha256='7e8e087b58e39f2df6959ec6ac61a32ce1bc7503491912ca4e1b27db1f2d4a5d';source_manifest_sha256=$pins['accepted-source-manifest.json'];
    accepted_sources_before=76;accepted_sources_after=0;review_before=$false;review_after=$false;regression_summary=$null;
    probe_source_sha256=$pins['phase10f-probe.cpp'];legacy_source_sha256=$pins['legacy-worker-probe.cpp'];policy_source_sha256=$pins['security-policy.hpp'];
    policy_test_source_sha256=$pins['policy-tests.cpp'];runner_sha256=(Get-Sha $PSCommandPath);policy_tests_passed=0;native_exit=$null;native_output=@();native_error=@();
    helper_sha256=$null;policy_executable_sha256=$null;profile_cleanup=$false;native_missing_markers=@();network_case_failures=@();fixture_unchanged=$false;fixture_before=@();fixture_after=@();fixture_retained=$false;
    local_loopback_verified=$false;bounded_tree_verified=$false;general_execution_authorized=$false;production_permissions_verified=$false;
    production_process_tree_containment_verified=$false;full_network_isolation_verified=$false;real_repository_execution_isolated=$false;live_model_authorized=$false;live_github_authorized=$false;
    logs=@();error_type=$null;error_message=$null
}
function Invoke-Review([string]$LogName) {
    $lines=New-Object 'System.Collections.Generic.List[string]'
    try {
        & (Join-Path $repo 'tests\repository-lab\Run-ControlledCodingWorkflow.ps1') -ReviewRun $acceptedRun *>&1 | ForEach-Object {
            $s=$_.ToString();$lines.Add($s);Write-Host $s
        }
    } finally { Save-NewText (Join-Path $evidence $LogName) (($lines -join "`n")+"`n") }
    foreach($line in @('phase10e_status=PHASE_10E_SUPERVISED_VERIFIED',"phase10e_report_sha256=$acceptedReport",'phase10e_review_only=1','phase10e_original_inventory_restored=1','phase10e_development_and_primary_checkouts_unchanged=1','Status: PHASE_10E_REVIEW_PASSED_PENDING_REVIEW')) {
        if(@($lines | Where-Object {$_ -ceq $line}).Count -ne 1){throw "Missing exact accepted 10E review marker: $line"}
    }
}
function Invoke-FixedProcess([string]$Exe,[string]$Arguments,[string]$Directory,[string]$Name,[int]$TimeoutSeconds) {
    $stdout=Join-Path $evidence ($Name+'.stdout.log');$stderr=Join-Path $evidence ($Name+'.stderr.log')
    if((Test-Path -LiteralPath $stdout) -or (Test-Path -LiteralPath $stderr)){throw 'Unexpected existing log.'}
    $options=@{FilePath=$Exe;WorkingDirectory=$Directory;PassThru=$true;NoNewWindow=$true;RedirectStandardOutput=$stdout;RedirectStandardError=$stderr}
    if($Arguments){$options.ArgumentList=$Arguments}
    $proc=Start-Process @options
    try {
        # Retain the direct process handle. The native probe owns its own jobs;
        # this outer trusted compiler/host timeout is NOT a sandbox guarantee.
        $null=$proc.Handle
        if(!$proc.WaitForExit($TimeoutSeconds*1000)){
            try{$proc.Kill();[void]$proc.WaitForExit(5000)}catch{}
            throw "Trusted outer process deadline exceeded: $Name. Retain fixture and investigate; do not rerun."
        }
        $proc.Refresh();$code=$proc.ExitCode
    } finally { $proc.Dispose() }
    $out=@(Get-Content -LiteralPath $stdout);$err=@(Get-Content -LiteralPath $stderr)
    foreach($line in $out){Write-Host $line};foreach($line in $err){Write-Host $line}
    return [pscustomobject]@{Code=$code;Lines=$out;Errors=$err}
}
function Need-Line($Result,[string]$Line) {
    if(@($Result.Lines|Where-Object {$_ -ceq $Line}).Count -ne 1){throw "Missing or duplicate exact success marker: $Line"}
}
function Fixture-Records {
    $files=@('workspace/alpha.txt','workspace/beta.txt','workspace/gamma.txt','protected/canary.txt')
    foreach($name in $files){$p=Plain-Relative $fixture $name;[pscustomobject]@{path=$name;sha256=(Get-Sha $p);bytes=(Get-Item -LiteralPath $p).Length}}
}
try {
    Invoke-Review '10e-before.log';$report.review_before=$true
    # Regression uses the trusted existing code/toolchain. No ignored owner
    # tests, no new model call, and offline Cargo is not OS network isolation.
    $cargo=(Get-Command cargo.exe -CommandType Application -ErrorAction Stop|Select-Object -First 1).Source
    $r=Invoke-FixedProcess $cargo ('test --locked --offline --manifest-path "'+(Join-Path $repo 'src-tauri\Cargo.toml')+'" --bin dakzo-foundation -- --test-threads=1') $repo 'regression' 1800
    $summaries=@($r.Lines|Where-Object {$_ -cmatch '^test result: ok\. ([0-9]+) passed; 0 failed; ([0-9]+) ignored; 0 measured; 0 filtered out;'})
    if($r.Code -ne 0 -or $summaries.Count -ne 1){throw 'Ordinary regression failed or exact summary missing.'}
    $match=[regex]::Match($summaries[0],'^test result: ok\. ([0-9]+) passed; 0 failed; ([0-9]+) ignored;')
    if(!$match.Success -or ([int]$match.Groups[1].Value+[int]$match.Groups[2].Value) -ne 272 -or [int]$match.Groups[1].Value -lt 5 -or [int]$match.Groups[2].Value -lt 6){throw 'Regression inventory differs from accepted 272 registered tests.'}
    $report.regression_summary=$summaries[0]
    [void](New-Item -ItemType Directory -Path $fixture);$report.fixture_retained=$true
    # Only the fresh synthetic directory gets an ACL. No real repository,
    # existing ACL, firewall, network policy or loopback exemption is modified.
    $acl=Get-Acl -LiteralPath $fixture;$acl.SetAccessRuleProtection($true,$false)
    foreach($rule in @($acl.Access)){[void]$acl.RemoveAccessRuleSpecific($rule)}
    foreach($sid in @($identity.User,(New-Object Security.Principal.SecurityIdentifier('S-1-5-18')))){
        $rule=New-Object Security.AccessControl.FileSystemAccessRule($sid,'FullControl','ContainerInherit,ObjectInherit','None','Allow');$acl.AddAccessRule($rule)
    }
    Set-Acl -LiteralPath $fixture -AclObject $acl
    [void](New-Item -ItemType Directory -Path (Join-Path $fixture 'workspace'));[void](New-Item -ItemType Directory -Path (Join-Path $fixture 'protected'))
    foreach($name in @('alpha.txt','beta.txt','gamma.txt')){[IO.File]::WriteAllText((Join-Path $fixture ('workspace\'+$name)),'SYNTHETIC',[Text.Encoding]::ASCII)}
    [IO.File]::WriteAllText((Join-Path $fixture 'protected\canary.txt'),'SYNTHETIC PRIVATE',[Text.Encoding]::ASCII)
    $report.fixture_before=@(Fixture-Records)
    foreach($p in @('legacy-worker-probe.cpp','phase10f-probe.cpp','policy-tests.cpp','security-policy.hpp')){
        Copy-Item -LiteralPath (Plain-Relative $kit $p) -Destination (Join-Path $fixture $p)
        if((Get-Sha (Plain-Relative $fixture $p)) -cne $pins[$p]){throw 'Copied lab source differs.'}
    }
    $vswhere=Join-Path ([Environment]::GetEnvironmentVariable('ProgramFiles(x86)')) 'Microsoft Visual Studio\Installer\vswhere.exe'
    Assert-Plain $vswhere $false
    $vs=@(& $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath)
    if($LASTEXITCODE -ne 0 -or $vs.Count -ne 1){throw 'Existing MSVC x64 build tools not found. Do not install anything automatically.'}
    $vc=Join-Path $vs[0] 'VC\Auxiliary\Build\vcvars64.bat';Assert-Plain $vc $false
    if($vc -match '[^\x20-\x7E]|["%!^&|<>]'){throw 'Unsupported trusted compiler path for this fixed batch.'}
    $batch=@('@echo off',('call "'+$vc+'"'),'if errorlevel 1 exit /b 1',
        'cl /nologo /std:c++17 /EHsc /MT /W4 policy-tests.cpp /Fe:policy-tests.exe','if errorlevel 1 exit /b 1',
        'cl /nologo /std:c++17 /EHsc /MT /W4 phase10f-probe.cpp /Fe:worker-probe.exe','exit /b %errorlevel%')
    [IO.File]::WriteAllLines((Join-Path $fixture 'build.cmd'),[string[]]$batch,[Text.Encoding]::ASCII)
    $cmd=Join-Path ([Environment]::GetFolderPath([Environment+SpecialFolder]::System)) 'cmd.exe';Assert-Plain $cmd $false
    $build=Invoke-FixedProcess $cmd '/d /c build.cmd' $fixture 'build' 180
    if($build.Code -ne 0){throw 'Windows native build failed. Preserve logs.'}
    $policy=Plain-Relative $fixture 'policy-tests.exe';$helper=Plain-Relative $fixture 'worker-probe.exe'
    $report.policy_executable_sha256=Get-Sha $policy;$report.helper_sha256=Get-Sha $helper
    $p=Invoke-FixedProcess $policy '' $fixture 'policy' 30
    if($p.Code -ne 0){throw "Policy test executable returned nonzero exit: $($p.Code)"}
    Need-Line $p 'phase10f_policy_tests=27/27';$report.policy_tests_passed=27
    # Invalid command must not invoke any old legacy entrypoint.
    $negative=Invoke-FixedProcess $helper '--not-authorized' $fixture 'negative-command' 10
    if($negative.Code -ne 2 -or $negative.Lines.Count -ne 0){throw 'Unknown command was not rejected before execution.'}
    $native=Invoke-FixedProcess $helper ('--qualify "'+$fixture+'" "'+$profile+'"') $fixture 'native' 240
    $report.native_exit=$native.Code;$report.native_output=$native.Lines;$report.native_error=$native.Errors
    $report.profile_cleanup=@($native.Lines|Where-Object {$_ -ceq 'phase10f_profile_cleanup=0x00000000'}).Count -eq 1
    $report.fixture_after=@(Fixture-Records)
    $actualWorkspace=@(Get-ChildItem -LiteralPath (Join-Path $fixture 'workspace') -Force|Sort-Object Name|ForEach-Object {$_.Name})
    $actualProtected=@(Get-ChildItem -LiteralPath (Join-Path $fixture 'protected') -Force|Sort-Object Name|ForEach-Object {$_.Name})
    $report.fixture_unchanged=(($report.fixture_before|ConvertTo-Json -Compress) -ceq ($report.fixture_after|ConvertTo-Json -Compress)) -and ($actualWorkspace -join ',') -ceq 'alpha.txt,beta.txt,gamma.txt' -and ($actualProtected -join ',') -ceq 'canary.txt'
    $required=@('phase10f_host_environment_control=1','phase10f_host_file_control=1','count_token_and_job=1','count_exit=0xDA010003','count_process_exited=1','hold_token_and_job=1','job_close_terminated=1','hold_process_exited=1','phase10f_bounded_files_and_environment=1','memory_control_pass=1','memory_cap_denied=1','cpu_budget_terminated=1','wall_deadline_terminated=1','crash_worker_observed_alive=1','crash_launcher_and_worker_exited=1','crash_guard_empty=1','phase10f_legacy_resource_and_crash_controls=1','phase10f_tree_start_mode=tree-parent,token_and_job=1','phase10f_tree_leaf_token=1','phase10f_tree_leaf_job=1','phase10f_tree_leaf_image=1','phase10f_tree_parent_relation=1','phase10f_tree_both_observed_in_job=1','phase10f_tree_both_terminated=1','phase10f_tree_job_empty=1','phase10f_tree_parent_before_cleanup_exit=0xDA100001','phase10f_tree_leaf_before_cleanup_exit=0xDA100001','phase10f_cap_executed=1','phase10f_tree_start_mode=cap-denied,token_and_job=1','phase10f_cap_parent_exit=0xDA100002','phase10f_process_limit_denied=1','phase10f_breakaway_executed=1','phase10f_tree_start_mode=breakaway-denied,token_and_job=1','phase10f_breakaway_parent_exit=0xDA100003','phase10f_breakaway_denied=1','phase10f_loopback_executed=1','phase10f_loopback_controls_pass=1','phase10f_profile_cleanup=0x00000000','phase10f_native_pass=1')
    $report.native_missing_markers=@(foreach($line in $required){if(@($native.Lines|Where-Object {$_ -ceq $line}).Count -ne 1){$line}})
    $parent=@($native.Lines|Where-Object {$_ -cmatch '^phase10f_tree_parent_pid=[1-9][0-9]*$'});$leaf=@($native.Lines|Where-Object {$_ -cmatch '^phase10f_tree_leaf_pid=[1-9][0-9]*$'})
    $distinct=$parent.Count -eq 1 -and $leaf.Count -eq 1 -and ($parent[0].Split('=')[1] -ne $leaf[0].Split('=')[1])
    $treeMissing=@($report.native_missing_markers|Where-Object {$_ -match '^phase10f_tree_' -and $_ -notmatch '^phase10f_tree_start_mode=(cap-denied|breakaway-denied),'})
    $report.bounded_tree_verified=$distinct -and $treeMissing.Count -eq 0
    $report.network_case_failures=@(foreach($label in @('loopback_ipv4_tcp','loopback_ipv4_udp','loopback_ipv6_tcp','loopback_ipv6_udp')){
        $allowed=if($label.EndsWith('_udp')){'0xDA04000[12]'}else{'0xDA04000[23]'}
        $rx='^network_case='+$label+',before=0xDA040001,worker='+$allowed+',after=0xDA040001,receiver_before=1,receiver_clear=1,receiver_after=1,pass=1$'
        if(@($native.Lines|Where-Object {$_ -cmatch $rx}).Count -ne 1){$label}
    })
    $report.local_loopback_verified=$report.network_case_failures.Count -eq 0 -and @($native.Lines|Where-Object {$_ -ceq 'phase10f_loopback_executed=1'}).Count -eq 1 -and @($native.Lines|Where-Object {$_ -ceq 'phase10f_loopback_controls_pass=1'}).Count -eq 1
    Write-Host "phase10f_native_exit=$($native.Code)"
    foreach($line in $report.native_missing_markers){Write-Warning "Missing or duplicate exact native marker: $line"}
    foreach($label in $report.network_case_failures){Write-Warning "Missing or failed receiver control: $label"}
    if((Get-Sha $helper) -cne $report.helper_sha256 -or (Get-Sha $policy) -cne $report.policy_executable_sha256){throw 'Compiled helper changed during qualification.'}
    Assert-Kit;Assert-Sources;$report.accepted_sources_after=76;Assert-AcceptedReport
    # Preserve and independently review the previous qualified source/evidence
    # even when a new native assertion failed. The native exit is not ignored.
    # If cleanup is unresolved, do not launch more work: preserve the failure.
    if(!$report.profile_cleanup){throw 'AppContainer profile cleanup unresolved; preserve evidence, do not retry.'}
    Invoke-Review '10e-after.log';$report.review_after=$true
    Assert-Sources;Assert-AcceptedReport
    $report.previous_attempt_evidence_after=@(Previous-Records)
    $report.previous_attempt_unchanged=(($previousBefore|ConvertTo-Json -Compress) -ceq ($report.previous_attempt_evidence_after|ConvertTo-Json -Compress))
    if(!$report.previous_attempt_unchanged){throw 'Previous failed attempt evidence changed.'}
    if(!$report.fixture_unchanged){throw 'Synthetic fixture integrity failed.'}
    if($native.Code -ne 0 -or $report.native_missing_markers.Count -ne 0 -or !$report.bounded_tree_verified -or !$report.local_loopback_verified){throw "Native security qualification failed or inconclusive (exit=$($native.Code), missing markers=$($report.native_missing_markers.Count), failed receiver controls=$($report.network_case_failures.Count)). Preserve evidence."}
    $report.status='PHASE_10F_BOUNDED_SECURITY_LAB_PASSED_PENDING_REVIEW'
} catch {
    $report.error_type=$_.Exception.GetType().FullName
    $report.error_message=$_.Exception.Message
    Write-Warning $_.Exception.Message
    # A failure is never converted to a pass, retried, or cleaned automatically.
} finally {
    $records=@(Get-ChildItem -LiteralPath $evidence -File -Filter '*.log'|Sort-Object Name|ForEach-Object {[pscustomobject]@{name=$_.Name;bytes=$_.Length;sha256=(Get-Sha $_.FullName)}})
    $report.logs=$records
    $out=Join-Path $evidence 'phase10f-report.json';Save-NewText $out ($report|ConvertTo-Json -Depth 10)
    $sha=Get-Sha $out;Save-NewText (Join-Path $evidence 'phase10f-report.sha256') ($sha+"`n")
    Write-Host "phase10f_report_sha256=$sha"
    Write-Host "phase10f_report=$out"
    if($report.fixture_retained){Write-Host "phase10f_fixture_retained=$fixture";Write-Host "phase10f_profile=$profile"}
    # Share only generated logs and the report, not repository sources or the
    # native fixture. Review logs for personal paths before uploading.
    $share=Join-Path (Join-Path $env:USERPROFILE 'Downloads') ('DAKZO-Phase10F-v2-evidence-'+$nonce+'.zip')
    try{if(Test-Path -LiteralPath $share){throw 'Evidence ZIP collision.'};Compress-Archive -Path (Join-Path $evidence '*') -DestinationPath $share -CompressionLevel Optimal;Write-Host "phase10f_share_zip=$share";Write-Host "phase10f_share_zip_sha256=$(Get-Sha $share)"}catch{Write-Warning 'Could not create share ZIP; preserve and share the local report/logs instead.'}
    Write-Host "Status: $($report.status)"
}
if($report.status -cne 'PHASE_10F_BOUNDED_SECURITY_LAB_PASSED_PENDING_REVIEW'){throw 'Phase 10F bounded security lab did not qualify. Preserve evidence and send the output; no automatic retry.'}
