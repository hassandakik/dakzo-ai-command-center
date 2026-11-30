# Phase 10D v3 -- local mock qualification only. Never use live apply.
[CmdletBinding(DefaultParameterSetName='Preview')]
param(
    [Parameter(Mandatory=$true,ParameterSetName='Preview')][switch]$LocalMockConfirmed,
    [Parameter(Mandatory=$true,ParameterSetName='Apply')][string]$ApplyRun,
    [Parameter(Mandatory=$true,ParameterSetName='Apply')][string]$ApprovedPlanSha256,
    [Parameter(Mandatory=$true,ParameterSetName='Review')][string]$ReviewRun
)
$ErrorActionPreference='Stop'
$repo=(Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..\..')).Path
$expected=(Resolve-Path -LiteralPath (Join-Path $env:USERPROFILE 'Documents\Codex\2026-11-26\task\phase10-worktree')).Path
if($repo -ine $expected){throw 'Use the existing isolated Phase 10 worktree only.'}
$identity=[Security.Principal.WindowsIdentity]::GetCurrent()
$principal=New-Object Security.Principal.WindowsPrincipal($identity)
if($principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)){throw 'Use ordinary non-administrator PowerShell.'}
if(Get-Process -Name 'dakzo-foundation','dakzo_phase10d' -ErrorAction SilentlyContinue){throw 'Close DAKZO and the owner binary first.'}
if(Get-ChildItem Env: | Where-Object {$_.Name -match '^(GIT_|DAKZO_)'}){throw 'Inherited Git or DAKZO override; use a clean ordinary PowerShell.'}
$git=(Get-Command git.exe -CommandType Application -ErrorAction Stop | Select-Object -First 1).Source
$cargo=(Get-Command cargo.exe -CommandType Application -ErrorAction Stop | Select-Object -First 1).Source
$manifest=Join-Path $repo 'src-tauri\Cargo.toml'
$utf8=New-Object System.Text.UTF8Encoding($false)
$sourceHashes = @{
    'src-tauri/src/repository_lab/real_edit/planner/multi/git_integration/live_transport.rs'='167f23743fd17e17412a59c404d9f09dafd2093e8773fd97d57c7e5d39c5afc1'
    'src-tauri/src/bin/dakzo_phase10d.rs'='48abc0278bc34ff1a9185bd5292f4faba0e08109f60ef457e3105a627dc1df3c'
    'src-tauri/src/repository_lab/real_edit/planner/multi/debugging.rs'='c21426caf6508bcdb54cfe58b31e3be025cd96e006ffd0b289288c609d7e991f'
    'src-tauri/src/repository_lab/real_edit/planner/multi/debugging/owner_workflow.rs'='82a0742a81c1d451c4636ad94a96db96514740c92fe0fdcca314a492cb323f99'
}
function Assert-PlainDirectory([string]$Path){
    $i=Get-Item -LiteralPath $Path -Force
    if(!$i.PSIsContainer -or ($i.Attributes -band [IO.FileAttributes]::ReparsePoint)){throw "Expected plain directory: $Path"}
}
function Ensure-PlainDirectory([string]$Path){
    if(!(Test-Path -LiteralPath $Path)){[void](New-Item -ItemType Directory -Path $Path)}
    Assert-PlainDirectory $Path
}
function Assert-PlainFile([string]$Path){
    $i=Get-Item -LiteralPath $Path -Force
    if($i.PSIsContainer -or ($i.Attributes -band [IO.FileAttributes]::ReparsePoint)){throw "Expected plain file: $Path"}
}
function Hash-Bytes([byte[]]$Bytes){
    $sha=[Security.Cryptography.SHA256]::Create()
    try {return ([BitConverter]::ToString($sha.ComputeHash($Bytes))).Replace('-','').ToLowerInvariant()}finally{$sha.Dispose()}
}
function Hash-File([string]$Path){Assert-PlainFile $Path;return (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()}
function Save-NewText([string]$Path,[string]$Text){
    $file=[IO.File]::Open($Path,[IO.FileMode]::CreateNew,[IO.FileAccess]::Write,[IO.FileShare]::None)
    try{$bytes=$utf8.GetBytes($Text);$file.Write($bytes,0,$bytes.Length);$file.Flush($true)}finally{$file.Dispose()}
}
function Invoke-Git([string]$Dir,[string[]]$Arguments){
    $r=@(& $git --no-replace-objects -C $Dir -c core.autocrlf=false -c core.eol=lf -c core.longpaths=true -c core.fsmonitor=false -c commit.gpgsign=false -c "core.hooksPath=$hooks" @Arguments)
    if($LASTEXITCODE -ne 0){throw "Git failed: $($Arguments[0])"};return $r
}
function Git-One([string]$Dir,[string[]]$Arguments){
    $r=@(Invoke-Git $Dir $Arguments)
    if($r.Count -ne 1){throw "Expected one Git result: $($Arguments[0])"};return [string]$r[0]
}
function Checkout-Snapshot([string]$Dir){
    $parts=New-Object 'System.Collections.Generic.List[string]'
    $parts.Add((Git-One $Dir @('rev-parse','--verify','HEAD')))
    # Respect the user's normal working-copy line-ending rules for status.
    $status=@(& $git --no-replace-objects -C $Dir -c core.fsmonitor=false -c "core.hooksPath=$hooks" status --porcelain=v1 --untracked-files=all)
    if($LASTEXITCODE -ne 0){throw 'Checkout status failed.'}
    $parts.Add(($status -join "`n"))
    foreach($p in @(Invoke-Git $Dir @('ls-files','--cached','--others','--exclude-standard')|Sort-Object -Unique)){
        if($p -cnotmatch '^[A-Za-z0-9_./-]+$' -or $p -match '(^|/)(\.|\.\.|\.git)(/|$)'){throw "Unexpected checkout path: $p"}
        $file=Join-Path $Dir $p
        if(Test-Path -LiteralPath $file){$parts.Add("$p $(Hash-File $file)")}else{$parts.Add("$p MISSING")}
    }
    return Hash-Bytes ($utf8.GetBytes(($parts -join "`n")))
}
function Assert-Sources {
    foreach($p in $sourceHashes.Keys){if((Hash-File (Join-Path $repo $p)) -cne $sourceHashes[$p]){throw "Qualified source differs: $p. Preserve the worktree."}}
}
function Assert-Checkouts {
    Assert-Sources
    if((Checkout-Snapshot $repo) -cne $developmentBefore -or (Checkout-Snapshot $primary) -cne $primaryBefore){throw 'Development or primary checkout changed. Preserve all evidence.'}
}
function Invoke-CargoCaptured([string[]]$Arguments,[string]$LogName){
    # Windows PowerShell 5.1 can wrap native stderr as ErrorRecords. Capture
    # it without treating normal compiler progress as a PowerShell error.
    $old=$ErrorActionPreference;$ErrorActionPreference='Continue'
    try {$raw=@(& $cargo @Arguments 2>&1);$code=$LASTEXITCODE}finally{$ErrorActionPreference=$old}
    $lines=@($raw|ForEach-Object {$_.ToString()})
    if($LogName){Save-NewText (Join-Path $dir $LogName) (($lines -join "`n")+"`n")}
    foreach($line in $lines){Write-Host $line}
    return [pscustomobject]@{Code=$code;Lines=$lines}
}
function Require-Line($Result,[string]$Line,[int]$Code){
    if($Result.Code -ne $Code -or $Result.Lines -cnotcontains $Line){throw "Expected exit $Code and exact output '$Line'. Preserve the run."}
}
function Read-Report([string]$Path){
    $hash=Hash-File $Path;$side="$Path.sha256";Assert-PlainFile $side
    if(([IO.File]::ReadAllText($side)).Trim() -cne $hash){throw "Evidence checksum mismatch: $Path"}
    return ([IO.File]::ReadAllText($Path)|ConvertFrom-Json)
}
function Assert-Fixture($Config){
    Assert-PlainDirectory $fixture;Assert-PlainDirectory (Join-Path $fixture '.git')
    if((Git-One $fixture @('rev-parse','--verify','HEAD')) -cne $Config.commit -or (Git-One $fixture @('rev-parse','HEAD^{tree}')) -cne $Config.tree -or (Git-One $fixture @('rev-parse','refs/heads/main')) -cne $Config.main -or (Git-One $fixture @('rev-parse','HEAD^')) -cne $Config.main){throw 'Fixture Git identities changed.'}
    if(@(Invoke-Git $fixture @('remote')).Count -or @(Invoke-Git $fixture @('status','--porcelain=v1','--untracked-files=all')).Count){throw 'Expected clean standalone fixture without remotes.'}
    $changed=@(Invoke-Git $fixture @('diff-tree','--no-commit-id','--name-status','-r','HEAD'))
    if($changed.Count -ne 1 -or $changed[0] -cne "A`tfixture.txt"){throw 'Unexpected fixture commit change.'}
    if((Hash-File (Join-Path $fixture 'fixture.txt')) -cne (Hash-Bytes ($utf8.GetBytes("DAKZO Phase 10D benign fixture`n")))){throw 'Fixture bytes changed.'}
    if((Hash-File $body) -cne $Config.body_sha256 -or (Hash-File $hook) -cne $Config.hook_sha256){throw 'Approved body or hook changed.'}
}
function Owner-Command([string]$Action,[string]$Output,[string]$Approval,[string]$Log){
    $a=@('run','--locked','--offline','--manifest-path',$manifest,'--bin','dakzo_phase10d','--',$Action,$fixture,$Output,$body,$hook,[string]$config.commit,[string]$config.tree)
    if($Action -eq 'qualify-local'){$a+=@($Approval)}
    return Invoke-CargoCaptured $a $Log
}
function Verify-Receipt([string]$Approval){
    Assert-PlainDirectory $evidence
    $plan=Read-Report (Join-Path $evidence 'approved-plan.json')
    $reservation=Read-Report (Join-Path $evidence 'operation-reservation.json')
    $read=Read-Report (Join-Path $evidence 'mock-readback.json')
    $receipt=Read-Report (Join-Path $evidence 'qualification-receipt.json')
    if($plan.scope -cne 'phase10d-local-mock-v3' -or $plan.approval_sha256 -cne $Approval -or $plan.commit -cne $config.commit -or $plan.tree -cne $config.tree -or $plan.body_sha256 -cne $config.body_sha256 -or $plan.hook_sha256 -cne $config.hook_sha256){throw 'Approved plan identity differs.'}
    if($reservation.state -cne 'reserved_no_replay' -or $reservation.operation_key -cne $Approval -or $reservation.external_transmission){throw 'Reservation invalid.'}
    if($receipt.status -cne 'LOCAL_MOCK_VERIFIED' -or $receipt.operation_key -cne $Approval -or $receipt.network_started -or $receipt.external_transmission -or $receipt.reservation_sha256 -cne (Hash-File (Join-Path $evidence 'operation-reservation.json')) -or $receipt.readback_sha256 -cne (Hash-File (Join-Path $evidence 'mock-readback.json'))){throw 'Receipt identity differs.'}
    if($read.repository_id -ne $plan.repository_id -or $read.branch -cne $plan.branch -or $read.commit -cne $plan.commit -or $read.tree -cne $plan.tree -or $read.pr_base -cne 'main' -or $read.pr_head -cne $plan.branch -or !$read.draft -or $read.merged){throw 'Mock readback identity mismatch.'}
    if((Hash-Bytes ($utf8.GetBytes([string]$read.fixture))) -cne $plan.fixture_sha256 -or @($read.changed_files).Count -ne 1 -or $read.changed_files[0].filename -cne 'fixture.txt' -or $read.changed_files[0].status -cne 'added' -or (Hash-Bytes ($utf8.GetBytes([string]$read.changed_files[0].diff))) -cne $plan.diff_sha256 -or $receipt.diff_sha256 -cne $plan.diff_sha256){throw 'Actual returned fixture or diff bytes differ.'}
    foreach($action in @('push_new_branch','create_pull_request')){
        $prepared=Read-Report (Join-Path $evidence "$action-prepared.json")
        $completed=Read-Report (Join-Path $evidence "$action-completed.json")
        if($prepared.state -cne 'prepared' -or $completed.state -cne 'completed' -or $prepared.action -cne $action -or $completed.action -cne $action -or $prepared.approval_sha256 -cne $Approval -or $completed.approval_sha256 -cne $Approval -or $prepared.request_sha256 -cne $completed.request_sha256 -or $completed.response_sha256 -cnotmatch '^[a-f0-9]{64}$'){throw 'Action journal mismatch.'}
    }
    Assert-PlainDirectory $journal
    if((Hash-File (Join-Path $journal "$Approval.consumed.json")) -cne (Hash-File (Join-Path $evidence 'operation-reservation.json')) -or (Hash-File (Join-Path $journal "$Approval.verified.json")) -cne (Hash-File (Join-Path $evidence 'qualification-receipt.json'))){throw 'Controller journal does not match retained evidence.'}
    Write-Host 'phase10d_receipt_and_journal_verified=1'
    Write-Host 'phase10d_raw_diff_verified=1'
    Write-Host "phase10d_receipt_sha256=$(Hash-File (Join-Path $evidence 'qualification-receipt.json'))"
    Write-Host ([IO.File]::ReadAllText((Join-Path $evidence 'qualification-receipt.json')))
}
# OS-known folder, not the LOCALAPPDATA environment variable.
$local=[Environment]::GetFolderPath([Environment+SpecialFolder]::LocalApplicationData)
Assert-PlainDirectory $local
$app=Join-Path $local 'com.dakzo.foundationpreview';Assert-PlainDirectory $app
$base=Join-Path $app 'phase10d-local-mock-lab-v3';Ensure-PlainDirectory $base
$journal=Join-Path $app 'phase10d-mock-operation-journal-v3'
$hooks=Join-Path $base 'empty-hooks';Ensure-PlainDirectory $hooks
if(@(Get-ChildItem -LiteralPath $hooks -Force).Count){throw 'Expected empty hooks directory.'}
Assert-PlainFile (Join-Path $repo '.git');Assert-Sources
if((Git-One $repo @('rev-parse','--verify','HEAD')) -cne '47c268bd73407e4dda2b611e1f1892768e45c144'){throw 'Unexpected development HEAD; do not reset.'}
$common=(Resolve-Path -LiteralPath (Git-One $repo @('rev-parse','--path-format=absolute','--git-common-dir'))).Path
$primary=(Resolve-Path -LiteralPath (Split-Path -Parent $common)).Path
if($primary -ieq $repo -or (Split-Path -Leaf $common) -ine '.git'){throw 'Expected linked isolated development worktree.'}
if((Git-One $primary @('rev-parse','--verify','HEAD')) -cne '1a200c3fad984731aab9ce49c091816af374fd4d'){throw 'Primary HEAD differs from accepted handoff. Stop for review.'}
$developmentBefore=Checkout-Snapshot $repo;$primaryBefore=Checkout-Snapshot $primary
$mode=$PSCmdlet.ParameterSetName.ToLowerInvariant()
if($mode -eq 'preview'){
    if(!$LocalMockConfirmed){throw 'Explicit local mock approval required.'}
    $run=[guid]::NewGuid().ToString('N');$dir=Join-Path $base $run
    [void](New-Item -ItemType Directory -Path $dir)
    Write-Host "phase10d_run_id=$run"
    # Reject stale binaries or zero selected tests before preparing a fixture.
    $testArgs=@('test','--locked','--offline','--manifest-path',$manifest,'--bin','dakzo_phase10d')
    $listed=Invoke-CargoCaptured ($testArgs+@('--','--list')) 'test-registration.log'
    Require-Line $listed '11 tests, 0 benchmarks' 0
    foreach($name in @('stale_or_mutated_inputs_never_reserve_or_send','uncertain_outcomes_and_partial_success_never_replay_to_new_output','wrong_returned_bytes_fail_and_reservation_survives','interrupted_empty_reservation_is_not_rearmed','concurrent_submissions_have_one_reservation_and_one_transport')){
        Require-Line $listed "shared_live::tests::${name}: test" 0
    }
    $tests=Invoke-CargoCaptured ($testArgs+@('--','--test-threads=1')) 'owner-regression.log'
    if($tests.Code -ne 0 -or @($tests.Lines|Where-Object {$_ -cmatch '^test result: ok\. 11 passed; 0 failed; 0 ignored;'}).Count -ne 1){throw 'Expected all 11 owner tests to pass.'}
    Assert-Checkouts
    Write-Host 'phase10d_owner_tests_passed=11/11'
    $fixture=Join-Path $dir 'fixture';[void](New-Item -ItemType Directory -Path $fixture)
    [void](Invoke-Git $fixture @('init','-q','-b','main',"--template=$hooks"))
    [void](Invoke-Git $fixture @('config','--local','user.name','DAKZO fixture'))
    [void](Invoke-Git $fixture @('config','--local','user.email','fixture@invalid.local'))
    Save-NewText (Join-Path $fixture 'README.md') "# Disposable local mock fixture $run`n"
    [void](Invoke-Git $fixture @('add','--','README.md'));[void](Invoke-Git $fixture @('commit','-q','-m',"Baseline $run"))
    $main=Git-One $fixture @('rev-parse','HEAD')
    [void](Invoke-Git $fixture @('checkout','-q','-b','local-qualification'))
    Save-NewText (Join-Path $fixture 'fixture.txt') "DAKZO Phase 10D benign fixture`n"
    [void](Invoke-Git $fixture @('add','--','fixture.txt'));[void](Invoke-Git $fixture @('commit','-q','-m',"Local qualification $run"))
    $body=Join-Path $dir 'pr-body.md';$hook=Join-Path $dir 'mock-hook.txt'
    Save-NewText $body "DAKZO Phase 10D disposable local-only mock qualification. Run $run. No transmission or merge.`n"
    # Inert bound input; never executed as a hook. Actual Git uses empty-hooks.
    Save-NewText $hook "#!/bin/sh`nexit 1`n"
    $evidence=Join-Path $dir 'evidence'
    $config=[pscustomobject]@{schema=3;run_id=$run;main=$main;commit=(Git-One $fixture @('rev-parse','HEAD'));tree=(Git-One $fixture @('rev-parse','HEAD^{tree}'));body_sha256=(Hash-File $body);hook_sha256=(Hash-File $hook);development_snapshot=$developmentBefore;primary_snapshot=$primaryBefore}
    Assert-Fixture $config
    $preview=Owner-Command 'qualify-preview' $evidence '' 'preview.log'
    Require-Line $preview 'phase10d_status=QUALIFY_PREVIEW_READY' 0
    Require-Line $preview 'phase10d_network_started=0' 0
    $digests=@($preview.Lines|Where-Object {$_ -cmatch '^phase10d_approval_sha256=[a-f0-9]{64}$'})
    if($digests.Count -ne 1){throw 'Missing exact preview digest.'}
    $approval=$digests[0].Substring('phase10d_approval_sha256='.Length)
    $config|Add-Member -NotePropertyName approval_sha256 -NotePropertyValue $approval
    Save-NewText (Join-Path $dir 'fixture-config.json') ($config|ConvertTo-Json -Depth 4)
    if(Test-Path -LiteralPath $evidence){throw 'Preview unexpectedly created action evidence.'}
    Assert-Fixture $config;Assert-Checkouts
    Write-Host "phase10d_run_id=$run";Write-Host "phase10d_approval_sha256=$approval";Write-Host "phase10d_fixture=$fixture"
    Write-Host 'Status: PHASE_10D_MOCK_PREVIEW_PASSED_PENDING_APPROVAL'
    return
}
$run=if($mode -eq 'apply'){$ApplyRun}else{$ReviewRun}
if($run -cnotmatch '^[a-f0-9]{32}$'){throw 'Use exact Phase 10D run ID.'}
$dir=Join-Path $base $run;Assert-PlainDirectory $dir
$fixture=Join-Path $dir 'fixture';$body=Join-Path $dir 'pr-body.md';$hook=Join-Path $dir 'mock-hook.txt';$evidence=Join-Path $dir 'evidence'
$cfgPath=Join-Path $dir 'fixture-config.json';Assert-PlainFile $cfgPath
$config=[IO.File]::ReadAllText($cfgPath)|ConvertFrom-Json
if($config.schema -ne 3 -or $config.run_id -cne $run -or $config.development_snapshot -cne $developmentBefore -or $config.primary_snapshot -cne $primaryBefore -or $config.approval_sha256 -cnotmatch '^[a-f0-9]{64}$'){throw 'Preview checkout or run binding changed.'}
Assert-Fixture $config
$approval=[string]$config.approval_sha256
if($mode -eq 'apply'){
    if($ApprovedPlanSha256 -cne $approval){throw 'Use the exact reviewed approval digest.'}
    if((Test-Path -LiteralPath $evidence) -or (Test-Path -LiteralPath (Join-Path $journal "$approval.consumed.json"))){throw 'Operation already started or reserved; preserve evidence. Do not retry.'}
    $staleDir=Join-Path $dir 'stale-evidence'
    $stale=Owner-Command 'qualify-local' $staleDir ('0'*64) 'stale-rejection.log'
    Require-Line $stale 'phase10d_error=approval digest rejected' 2
    if((Test-Path -LiteralPath $staleDir) -or (Test-Path -LiteralPath (Join-Path $journal "$approval.consumed.json"))){throw 'Stale approval produced mutation.'}
    Assert-Fixture $config;Assert-Checkouts
    Write-Host 'phase10d_stale_approval_rejected_without_reservation=1'
    $result=Owner-Command 'qualify-local' $evidence $approval 'approved-execution.log'
    Require-Line $result 'phase10d_status=LOCAL_MOCK_VERIFIED' 0
    Require-Line $result 'phase10d_network_started=0' 0
    Require-Line $result 'phase10d_external_transmission=0' 0
    Verify-Receipt $approval
    $replayDir=Join-Path $dir 'changed-output-evidence'
    $replay=Owner-Command 'qualify-local' $replayDir $approval 'replay-rejection.log'
    Require-Line $replay 'phase10d_error=trusted operation already reserved or journal unavailable' 2
    if(Test-Path -LiteralPath $replayDir){throw 'Replay unexpectedly created evidence.'}
    Write-Host 'phase10d_changed_output_replay_rejected=1'
}
# Reconstruct the plan read-only and verify retained evidence; no transport.
$review=Owner-Command 'qualify-preview' $evidence '' ''
Require-Line $review "phase10d_approval_sha256=$approval" 0
Require-Line $review 'phase10d_network_started=0' 0
Verify-Receipt $approval
Assert-Fixture $config;Assert-Checkouts
Write-Host "phase10d_run_id=$run";Write-Host "phase10d_operation_key=$approval";Write-Host "phase10d_evidence=$evidence"
Write-Host 'phase10d_fixture_and_main_unchanged=1'
Write-Host 'phase10d_development_and_primary_checkouts_unchanged=1'
Write-Host 'phase10d_network_started=0'
Write-Host 'phase10d_external_transmission=0'
Write-Host 'Status: PHASE_10D_LOCAL_MOCK_QUALIFICATION_PASSED_PENDING_REVIEW'
