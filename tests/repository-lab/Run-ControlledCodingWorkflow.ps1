# Phase 10E: actual supervised owner lifecycle, only the fixed test fixture.
[CmdletBinding(DefaultParameterSetName='Preview')]
param(
    [Parameter(Mandatory=$true,ParameterSetName='Preview')][switch]$LocalWorkflowConfirmed,
    [Parameter(Mandatory=$true,ParameterSetName='Preview')][switch]$FailingFixtureConfirmed,
    [Parameter(Mandatory=$true,ParameterSetName='Apply')][string]$ApplyRun,
    [Parameter(Mandatory=$true,ParameterSetName='Validate')][string]$ValidateRun,
    [Parameter(Mandatory=$true,ParameterSetName='Package')][string]$PackageRun,
    [Parameter(Mandatory=$true,ParameterSetName='Rollback')][string]$RollbackRun,
    [Parameter(Mandatory=$true,ParameterSetName='Apply')]
    [Parameter(Mandatory=$true,ParameterSetName='Validate')]
    [Parameter(Mandatory=$true,ParameterSetName='Package')]
    [Parameter(Mandatory=$true,ParameterSetName='Rollback')][string]$ApprovedPlanSha256,
    [Parameter(Mandatory=$true,ParameterSetName='Review')][string]$ReviewRun
)
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..\..')).Path
$expectedRepo = Join-Path $env:USERPROFILE 'Documents\Codex\2026-11-26\task\phase10-worktree'
if ($repo -ine (Resolve-Path -LiteralPath $expectedRepo).Path) { throw 'Use the existing isolated Phase 10 worktree only.' }
$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$principal = New-Object Security.Principal.WindowsPrincipal($identity)
if ($principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) { throw 'Use ordinary PowerShell.' }
if (Get-Process -Name 'dakzo-foundation','dakzo_phase10d' -ErrorAction SilentlyContinue) { throw 'Close DAKZO before running this lab.' }
if (Get-ChildItem Env: | Where-Object { $_.Name -match '^(GIT_|DAKZO_)' }) { throw 'Inherited lab or Git override detected.' }
$vars = @('DAKZO_MULTI_E_RUN','DAKZO_MULTI_E_MODE','DAKZO_MULTI_E_COMMIT','DAKZO_MULTI_E_APPROVAL','DAKZO_MULTI_E_CARGO','GIT_NO_LAZY_FETCH','GIT_TERMINAL_PROMPT')
$baseCommit = 'cbf1b59eda4f5ba768f893c68921ae89c829cbf2'
$baseTree = 'a390c5bba7ab440508afef3fef89e0eebcf59149'
$target = 'src-tauri/src/repository_review.rs'
$inventory = Get-Content -LiteralPath (Join-Path $repo 'src-tauri\src\repository_lab\real_edit_inventory.json') -Raw | ConvertFrom-Json
if ($inventory.schema -ne 1 -or $inventory.commit -cne $baseCommit -or $inventory.tree -cne $baseTree -or $inventory.files.Count -ne 78) { throw 'Unexpected committed inventory.' }
function Assert-PlainDirectory([string]$Path) {
    $item=Get-Item -LiteralPath $Path -Force
    if (!$item.PSIsContainer -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) { throw "Expected plain directory: $Path" }
}
function Ensure-PlainDirectory([string]$Path) {
    if (!(Test-Path -LiteralPath $Path)) { [void](New-Item -ItemType Directory -Path $Path) }
    Assert-PlainDirectory $Path
}
function Assert-PlainFile([string]$Path) {
    $item=Get-Item -LiteralPath $Path -Force
    if ($item.PSIsContainer -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) { throw "Expected plain file: $Path" }
}
function Invoke-Git([string]$Directory,[string[]]$Arguments) {
    $result=@(& $git --no-replace-objects -C $Directory -c core.longpaths=true -c core.autocrlf=false -c core.eol=lf -c core.fsmonitor=false -c "core.hooksPath=$hooks" @Arguments)
    if ($LASTEXITCODE -ne 0) { throw "Git verification failed: $($Arguments[0])" }
    return $result
}
function Checkout-Snapshot([string]$Directory) {
    $lines = New-Object 'System.Collections.Generic.List[string]'
    $head=@(Invoke-Git $Directory @('rev-parse','--verify','HEAD'))
    $lines.Add(($head -join "`n"))
    $status=@(& $git --no-replace-objects -C $Directory -c core.fsmonitor=false -c "core.hooksPath=$hooks" status --porcelain=v1 --untracked-files=all)
    if ($LASTEXITCODE -ne 0) { throw 'Checkout status failed.' }
    $lines.Add(($status -join "`n"))
    # The development worktree is intentionally dirty. Check exact bytes of
    # tracked and non-ignored untracked files instead of requiring it clean.
    $files=@(Invoke-Git $Directory @('ls-files','--cached','--others','--exclude-standard') | Sort-Object -Unique)
    foreach($f in $files) {
        if ($f -cnotmatch '^[A-Za-z0-9_./-]+$' -or $f -match '(^|/)(\.|\.\.|\.git)(/|$)') { throw "Unexpected checkout path: $f" }
        $p=Join-Path $Directory $f
        if (Test-Path -LiteralPath $p) { Assert-PlainFile $p; $lines.Add("$f $((Get-FileHash -LiteralPath $p -Algorithm SHA256).Hash)") }
        else { $lines.Add("$f MISSING") }
    }
    $bytes=[Text.Encoding]::UTF8.GetBytes(($lines -join "`n"))
    $sha=[Security.Cryptography.SHA256]::Create()
    try{return ([BitConverter]::ToString($sha.ComputeHash($bytes))).Replace('-','').ToLowerInvariant()}finally{$sha.Dispose()}
}
function Assert-Checkouts {
    if ((Checkout-Snapshot $repo) -cne $developmentBefore -or (Checkout-Snapshot $primary) -cne $primaryBefore) {
        throw 'Development or primary checkout changed during the lab. Preserve evidence.'
    }
}
function Assert-Worktree([string]$Expected) {
    Assert-PlainDirectory $dir; Assert-PlainDirectory $worktree; Assert-PlainFile (Join-Path $worktree '.git')
    $head=@(Invoke-Git $worktree @('rev-parse','--verify','HEAD'));$tree=@(Invoke-Git $worktree @('rev-parse','HEAD^{tree}'))
    $top=@(Invoke-Git $worktree @('rev-parse','--show-toplevel'))
    if ($head.Count -ne 1 -or $head[0] -cne $baseCommit -or $tree.Count -ne 1 -or $tree[0] -cne $baseTree -or $top.Count -ne 1 -or (Resolve-Path -LiteralPath $top[0]).Path -ine (Resolve-Path -LiteralPath $worktree).Path) { throw 'Wrong detached worktree identity.' }
    $branch=@(& $git --no-replace-objects -C $worktree symbolic-ref -q HEAD)
    if ($LASTEXITCODE -ne 1 -or $branch.Count) { throw 'Worktree is not detached.' }
    $common=@(Invoke-Git $worktree @('rev-parse','--path-format=absolute','--git-common-dir'))
    if ($common.Count -ne 1 -or (Resolve-Path -LiteralPath $common[0]).Path -ine $commonDir) { throw 'Wrong repository common directory.' }
    if (@(Invoke-Git $worktree @('diff','--cached','--name-only','--no-ext-diff')).Count) { throw 'Unexpected staged changes.' }
    $index=@(Invoke-Git $worktree @('ls-files','-v'))
    if ($index.Count -ne 78) { throw 'Tracked inventory count differs.' }
    foreach($entry in $inventory.files) {
        if ($entry.path -cnotmatch '^[A-Za-z0-9_./-]+$' -or $entry.path -match '(^|/)(\.|\.\.|\.git)(/|$)' -or $index -cnotcontains "H $($entry.path)") { throw 'Unexpected index path or flag.' }
        $p=$worktree;$parts=$entry.path.Split('/')
        for($n=0;$n -lt $parts.Length-1;$n++){ $p=Join-Path $p $parts[$n];Assert-PlainDirectory $p }
        $p=Join-Path $p $parts[-1];Assert-PlainFile $p
        if ($entry.path -cne $target -and (Get-Item -LiteralPath $p).Length -ne $entry.bytes){throw 'Unexpected tracked file size.'}
    }
    $status=@(Invoke-Git $worktree @('status','--porcelain=v1','--untracked-files=all'))
    $edited=($status.Count -eq 1 -and $status[0] -ceq " M $target")
    if ($status.Count -and !$edited){throw 'Unexpected tracked/untracked changes.'}
    if (($Expected -eq 'clean' -and $edited) -or ($Expected -eq 'edited' -and !$edited)){throw 'Unexpected fixture state.'}
    $check=@($inventory.files | Where-Object { !$edited -or $_.path -cne $target })
    $argsForHash=@('hash-object','--no-filters','--') + @($check|ForEach-Object {$_.path})
    $oids=@(Invoke-Git $worktree $argsForHash)
    if ($oids.Count -ne $check.Count){throw 'Git inventory count differs.'}
    for($n=0;$n -lt $check.Count;$n++){if($oids[$n] -cne $check[$n].oid){throw "Raw Git blob mismatch: $($check[$n].path)"}}
    Write-Host "phase10e_git_inventory_verified=$($check.Count)/78 (edited target independently verified by Rust)"
}
$sourceHashes=@{
    'src-tauri/src/repository_lab/real_edit/planner/multi/debugging.rs'='c21426caf6508bcdb54cfe58b31e3be025cd96e006ffd0b289288c609d7e991f'
    'src-tauri/src/repository_lab/real_edit/planner/multi/debugging/owner_workflow.rs'='82a0742a81c1d451c4636ad94a96db96514740c92fe0fdcca314a492cb323f99'
    'src-tauri/src/repository_lab/real_edit/planner/multi/git_integration/live_transport.rs'='167f23743fd17e17412a59c404d9f09dafd2093e8773fd97d57c7e5d39c5afc1'
    'src-tauri/src/bin/dakzo_phase10d.rs'='48abc0278bc34ff1a9185bd5292f4faba0e08109f60ef457e3105a627dc1df3c'
    'tests/repository-lab/Run-BoundedDebugging.ps1'='128578bcf4b9f8f70ba6e8a70c1babd94229f420472d6390b69190850308463f'
    'tests/repository-lab/Run-Phase10DQualification.ps1'='ac61e0fe2d7cd58f49a2a211c98d57e9a0cdb58f17641dcaa23b9c14cffc6559'
    'src-tauri/src/repository_lab/real_edit/planner/multi/workflow.rs'='00a6a4b58f9088ad293cedd7af6fe3ad1b08a92b28e5e71c70daff344c0f0f2a'
    'src-tauri/src/repository_lab/real_edit/planner/multi/git_integration.rs'='ed49e5ba287372c6570ba7e80e24fb5e094057bdb04aa0345f1970783003e48c'
}
function Assert-Sources {
    foreach($p in $sourceHashes.Keys){
        $path=Join-Path $repo $p;Assert-PlainFile $path
        if((Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant() -cne $sourceHashes[$p]){throw "Qualified source changed: $p"}
    }
}
function Save-NewText([string]$Path,[string]$Text){
    $file=[IO.File]::Open($Path,[IO.FileMode]::CreateNew,[IO.FileAccess]::Write,[IO.FileShare]::None)
    try{$bytes=[Text.Encoding]::UTF8.GetBytes($Text);$file.Write($bytes,0,$bytes.Length);$file.Flush($true)}finally{$file.Dispose()}
}
function Invoke-CargoCaptured([string[]]$Arguments,[string]$LogName){
    # Native stderr is not a PowerShell termination condition. The exact test
    # count, exit code and owner status below determine acceptance.
    Remove-Item Env:GIT_NO_LAZY_FETCH,Env:GIT_TERMINAL_PROMPT -ErrorAction SilentlyContinue
    $old=$ErrorActionPreference;$ErrorActionPreference='Continue'
    try{$raw=@(& $cargo @Arguments 2>&1);$code=$LASTEXITCODE}finally{$ErrorActionPreference=$old;$env:GIT_NO_LAZY_FETCH='1';$env:GIT_TERMINAL_PROMPT='0'}
    $lines=@($raw|ForEach-Object {$_.ToString()})
    if($LogName){Save-NewText (Join-Path $runDir $LogName) (($lines -join "`n")+"`n")}
    foreach($line in $lines){Write-Host $line}
    return [pscustomobject]@{Code=$code;Lines=$lines}
}
function Require-Line($Result,[string]$Line){
    if($Result.Code -ne 0 -or @($Result.Lines|Where-Object {$_ -ceq $Line}).Count -ne 1){throw "Expected exact success line: $Line. Preserve run and send output."}
}
Push-Location $repo
try {
    $git=(Get-Command git.exe -CommandType Application -ErrorAction Stop|Select-Object -First 1).Source
    $cargo=(Get-Command cargo.exe -CommandType Application -ErrorAction Stop|Select-Object -First 1).Source
    $env:GIT_NO_LAZY_FETCH='1';$env:GIT_TERMINAL_PROMPT='0'
    Assert-Sources;Assert-PlainFile (Join-Path $repo '.git')
    $local=[Environment]::GetFolderPath([Environment+SpecialFolder]::LocalApplicationData)
    if((Resolve-Path -LiteralPath $local).Path -ine (Resolve-Path -LiteralPath $env:LOCALAPPDATA).Path){throw 'Local application data mismatch.'}
    Assert-PlainDirectory $local
    $app=Join-Path $local 'com.dakzo.foundationpreview';Assert-PlainDirectory $app
    $base=Join-Path $app 'bounded-debug-lab';Assert-PlainDirectory $base
    $workflowBase=Join-Path $app 'phase10e-supervised-lab';Ensure-PlainDirectory $workflowBase
    $hooks=Join-Path $workflowBase 'empty-hooks';Ensure-PlainDirectory $hooks
    if(@(Get-ChildItem -LiteralPath $hooks -Force).Count){throw 'Expected empty Git hooks directory.'}
    $head=@(Invoke-Git $repo @('rev-parse','--verify','HEAD'))
    if($head.Count -ne 1 -or $head[0] -cne '47c268bd73407e4dda2b611e1f1892768e45c144'){throw 'Unexpected Phase 10 development base. Do not reset.'}
    $commit=$head[0];$common=@(Invoke-Git $repo @('rev-parse','--path-format=absolute','--git-common-dir'))
    if($common.Count -ne 1){throw 'Cannot identify primary repository.'}
    $commonDir=(Resolve-Path -LiteralPath $common[0]).Path;$primary=(Resolve-Path -LiteralPath (Split-Path -Parent $commonDir)).Path
    if($primary -ieq $repo -or (Split-Path -Leaf $commonDir) -ine '.git'){throw 'Expected isolated linked development worktree.'}
    $primaryHead=@(Invoke-Git $primary @('rev-parse','--verify','HEAD'))
    if($primaryHead.Count -ne 1 -or $primaryHead[0] -cne '1a200c3fad984731aab9ce49c091816af374fd4d'){throw 'Primary checkout HEAD differs from the accepted handoff.'}
    $developmentBefore=Checkout-Snapshot $repo;$primaryBefore=Checkout-Snapshot $primary
    $manifest=Join-Path $repo 'src-tauri\Cargo.toml';$mode=$PSCmdlet.ParameterSetName.ToLowerInvariant()
    $testPrefix='repository_lab::real_edit::planner::multi::workflow::tests::'
    $testArgs=@('test','--locked','--offline','--manifest-path',$manifest,'--bin','dakzo-foundation')
    if($mode -eq 'preview'){
        if(!$LocalWorkflowConfirmed -or !$FailingFixtureConfirmed){throw 'Explicit local-only known failing fixture consent required.'}
        # Registration and focused regression before creating any fixture.
        $listing=Invoke-CargoCaptured ($testArgs+@($testPrefix,'--','--list')) ''
        Require-Line $listing '11 tests, 0 benchmarks'
        foreach($name in @('owner_preview','owner_apply','owner_validate','owner_package','owner_rollback','owner_review','pinned_receipt_rejects_correctly_hashed_status_only_json','stale_approval_is_rejected','exact_named_validation_rejects_zero_tests','local_package_reopens_actual_objects_and_restores_tree','incomplete_intent_blocks_replay')){Require-Line $listing "${testPrefix}${name}: test"}
        $focused=Invoke-CargoCaptured ($testArgs+@($testPrefix,'--','--test-threads=1')) ''
        if($focused.Code -ne 0 -or @($focused.Lines|Where-Object {$_ -cmatch '^test result: ok\. 5 passed; 0 failed; 6 ignored;'}).Count -ne 1){throw 'Expected 5/5 focused tests before fixture creation.'}
        Assert-Checkouts;Assert-Sources
        Write-Host 'phase10e_focused_tests_passed=5/5'
        $run=[guid]::NewGuid().ToString('N');$runDir=Join-Path $workflowBase $run;$dir=Join-Path $base $run
        if((Test-Path -LiteralPath $dir) -or (Test-Path -LiteralPath $runDir)){throw 'Run already exists.'}
        [void](New-Item -ItemType Directory -Path $runDir);[void](New-Item -ItemType Directory -Path $dir)
        Save-NewText (Join-Path $runDir 'focused-regression.log') (($focused.Lines -join "`n")+"`n")
        Save-NewText (Join-Path $runDir 'test-registration.log') (($listing.Lines -join "`n")+"`n")
        $worktree=Join-Path $dir 'w'
        Write-Host "phase10e_run_id=$run"
        [void](Invoke-Git $repo @('worktree','add','--detach',$worktree,$baseCommit))
        $config=[pscustomobject]@{schema=1;run_id=$run;development_snapshot=$developmentBefore;primary_snapshot=$primaryBefore}
        Save-NewText (Join-Path $runDir 'checkout-binding.json') ($config|ConvertTo-Json -Compress)
    }else{
        $run=switch($mode){'apply'{$ApplyRun};'validate'{$ValidateRun};'package'{$PackageRun};'rollback'{$RollbackRun};'review'{$ReviewRun}}
        if($run -cnotmatch '^[a-f0-9]{32}$'){throw 'Use the exact original Phase 10E run ID.'}
        $runDir=Join-Path $workflowBase $run;$dir=Join-Path $base $run;$worktree=Join-Path $dir 'w'
        Assert-PlainDirectory $runDir;Assert-PlainDirectory $dir
        $configPath=Join-Path $runDir 'checkout-binding.json';Assert-PlainFile $configPath
        $config=[IO.File]::ReadAllText($configPath)|ConvertFrom-Json
        if($config.schema -ne 1 -or $config.run_id -cne $run -or $config.development_snapshot -cne $developmentBefore -or $config.primary_snapshot -cne $primaryBefore){throw 'Checkout or run binding changed. Preserve evidence.'}
        if($mode -ne 'review'){
            if($ApprovedPlanSha256 -cnotmatch '^[a-f0-9]{64}$'){throw 'Supply exact owner-approved integrated plan SHA-256.'}
            $env:DAKZO_MULTI_E_APPROVAL=$ApprovedPlanSha256
        }
    }
    $before=switch($mode){'preview'{'clean'};'review'{'clean'};default{'edited'}}
    Assert-Worktree $before
    $env:DAKZO_MULTI_E_RUN=$run;$env:DAKZO_MULTI_E_MODE=$mode;$env:DAKZO_MULTI_E_COMMIT=$commit;$env:DAKZO_MULTI_E_CARGO=$cargo
    $test="${testPrefix}owner_$mode"
    $listing=Invoke-CargoCaptured ($testArgs+@($test,'--','--ignored','--exact','--list')) ''
    Require-Line $listing "${test}: test";Require-Line $listing '1 test, 0 benchmarks'
    Write-Host "phase10e_mode=$mode";Write-Host "phase10e_worktree=$worktree"
    $log=if($mode -eq 'review'){''}else{"owner-$mode.log"}
    $result=Invoke-CargoCaptured ($testArgs+@($test,'--','--ignored','--exact','--nocapture','--test-threads=1')) $log
    if($result.Code -ne 0 -or @($result.Lines|Where-Object {$_ -cmatch '^test result: ok\. 1 passed; 0 failed; 0 ignored;'}).Count -ne 1){throw 'Exact owner test failed/rejected or did not execute. Preserve run; no automatic retry.'}
    $expected=switch($mode){'preview'{'SUPERVISED_PREVIEW_VERIFIED'};'apply'{'APPLIED_VERIFIED'};'validate'{'VALIDATION_VERIFIED'};'package'{'LOCAL_GIT_PACKAGE_VERIFIED'};default{'PHASE_10E_SUPERVISED_VERIFIED'}}
    Require-Line $result "phase10e_status=$expected"
    if($mode -eq 'apply'){Require-Line $result 'phase10e_stale_approval_rejected_without_mutation=1'}
    if($mode -eq 'review'){Require-Line $result 'phase10e_review_only=1';Require-Line $result 'phase10e_original_inventory_restored=1'}
    $after=switch($mode){'rollback'{'clean'};'review'{'clean'};default{'edited'}}
    Assert-Worktree $after;Assert-Checkouts;Assert-Sources
    Write-Host 'phase10e_development_and_primary_checkouts_unchanged=1'
    Write-Host "phase10e_evidence=$runDir"
    Write-Host "Status: PHASE_10E_$($mode.ToUpperInvariant())_PASSED_PENDING_REVIEW"
}finally{foreach($key in $vars){Remove-Item "Env:$key" -ErrorAction SilentlyContinue};Pop-Location}
