# Phase 10C owner lab; never run from the primary checkout.
[CmdletBinding(DefaultParameterSetName='Preview')]
param(
    [Parameter(Mandatory=$true,ParameterSetName='Preview')][switch]$DetachedWorktreeConfirmed,
    [Parameter(Mandatory=$true,ParameterSetName='Preview')][switch]$FailingFixtureConfirmed,
    [Parameter(Mandatory=$true,ParameterSetName='Apply')][string]$ApplyRun,
    [Parameter(Mandatory=$true,ParameterSetName='Validate')][string]$ValidateRun,
    [Parameter(Mandatory=$true,ParameterSetName='Rollback')][string]$RollbackRun,
    [Parameter(Mandatory=$true,ParameterSetName='Apply')]
    [Parameter(Mandatory=$true,ParameterSetName='Validate')]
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
if (Get-Process -Name 'dakzo-foundation' -ErrorAction SilentlyContinue) { throw 'Close DAKZO before running this lab.' }
if (Get-ChildItem Env: | Where-Object { $_.Name -match '^(GIT_|DAKZO_(MODEL_|DASHBOARD_|REPO_|REAL_|PATCH_|VALIDATION_|PROPOSAL_|CODE_PROPOSAL_|PLANNER_|MULTI_))' }) { throw 'Inherited lab or Git override detected.' }
$vars = @('DAKZO_MULTI_DEBUG_RUN','DAKZO_MULTI_DEBUG_MODE','DAKZO_MULTI_DEBUG_COMMIT','DAKZO_MULTI_DEBUG_APPROVAL','DAKZO_MULTI_DEBUG_CARGO','GIT_NO_LAZY_FETCH','GIT_TERMINAL_PROMPT')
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
    return ($lines -join "`n")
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
    Write-Host "debug_git_inventory_verified=$($check.Count)/78 (edited target independently verified by Rust)"
}
Push-Location $repo
try {
    $git=(Get-Command git.exe -CommandType Application -ErrorAction Stop|Select-Object -First 1).Source
    $cargo=(Get-Command cargo.exe -CommandType Application -ErrorAction Stop|Select-Object -First 1).Source
    $env:GIT_NO_LAZY_FETCH='1';$env:GIT_TERMINAL_PROMPT='0'
    Assert-PlainFile (Join-Path $repo '.git')
    Assert-PlainDirectory $env:LOCALAPPDATA
    $app=Join-Path $env:LOCALAPPDATA 'com.dakzo.foundationpreview';Assert-PlainDirectory $app
    $base=Join-Path $app 'bounded-debug-lab';Ensure-PlainDirectory $base
    $hooks=Join-Path $base 'empty-hooks';Ensure-PlainDirectory $hooks
    if(@(Get-ChildItem -LiteralPath $hooks -Force).Count){throw 'Expected empty hooks directory.'}
    $head=@(Invoke-Git $repo @('rev-parse','--verify','HEAD'))
    if($head.Count -ne 1 -or $head[0] -cne '47c268bd73407e4dda2b611e1f1892768e45c144'){throw 'Unexpected Phase 10 development base; stop for review.'}
    $commit=$head[0]
    $common=@(Invoke-Git $repo @('rev-parse','--path-format=absolute','--git-common-dir'))
    if($common.Count -ne 1){throw 'Cannot identify primary repository.'}
    $commonDir=(Resolve-Path -LiteralPath $common[0]).Path
    $primary=(Resolve-Path -LiteralPath (Split-Path -Parent $commonDir)).Path
    if($primary -ieq $repo -or (Split-Path -Leaf $commonDir) -ine '.git'){throw 'Expected linked development worktree.'}
    $developmentBefore=Checkout-Snapshot $repo;$primaryBefore=Checkout-Snapshot $primary
    $manifest=Join-Path $repo 'src-tauri\Cargo.toml';$mode=$PSCmdlet.ParameterSetName.ToLowerInvariant()
    # Fail closed before allocating a new fixture if Cargo is using an old test binary.
    $test="repository_lab::real_edit::planner::multi::debugging::owner_workflow::tests::owner_$mode"
    $registered=@(& $cargo test --locked --offline --manifest-path $manifest --bin dakzo-foundation $test -- --ignored --exact --list)
    $registrationExit=$LASTEXITCODE
    $registered | Write-Host
    if($registrationExit -ne 0 -or @($registered | Where-Object { $_ -ceq "${test}: test" }).Count -ne 1){throw 'Expected owner test is not registered exactly once. Stop before any fixture creation or operation.'}
    if($mode -eq 'preview') {
        if(!$DetachedWorktreeConfirmed -or !$FailingFixtureConfirmed){throw 'Explicit approval of a known failing test in a detached fixture is required.'}
        & $cargo test --locked --offline --manifest-path $manifest --bin dakzo-foundation 'repository_lab::real_edit::planner::multi::debugging::' -- --test-threads=1
        if($LASTEXITCODE -ne 0){throw 'Focused 10C regression failed; do not create fixture.'}
        Assert-Checkouts
        $run=[guid]::NewGuid().ToString('N');$dir=Join-Path $base $run
        if(Test-Path -LiteralPath $dir){throw 'Run already exists.'}
        [void](New-Item -ItemType Directory -Path $dir);$worktree=Join-Path $dir 'w'
        Write-Host "debug_run_id=$run"
        [void](Invoke-Git $repo @('worktree','add','--detach',$worktree,$baseCommit))
    } else {
        $run=switch($mode){'apply'{$ApplyRun};'validate'{$ValidateRun};'rollback'{$RollbackRun};'review'{$ReviewRun}}
        if($run -cnotmatch '^[a-f0-9]{32}$'){throw 'Use the original debugging run ID.'}
        $dir=Join-Path $base $run;$worktree=Join-Path $dir 'w'
        if($mode -ne 'review'){
            if($ApprovedPlanSha256 -cnotmatch '^[a-f0-9]{64}$'){throw 'Supply the exact approved repair plan SHA-256.'}
            $env:DAKZO_MULTI_DEBUG_APPROVAL=$ApprovedPlanSha256
        }
    }
    $before=switch($mode){'preview'{'clean'};'review'{'either'};default{'edited'}}
    Assert-Worktree $before
    $env:DAKZO_MULTI_DEBUG_RUN=$run;$env:DAKZO_MULTI_DEBUG_MODE=$mode;$env:DAKZO_MULTI_DEBUG_COMMIT=$commit;$env:DAKZO_MULTI_DEBUG_CARGO=$cargo
    Write-Host "debug_mode=$mode";Write-Host "debug_worktree=$worktree"
    $testOutput=@(& $cargo test --locked --offline --manifest-path $manifest --bin dakzo-foundation $test -- --ignored --exact --nocapture --test-threads=1)
    $testExit=$LASTEXITCODE
    $testOutput | Write-Output
    if($testExit -ne 0){throw 'Debugging action rejected, failed or uncertain. Preserve worktree and evidence. No automatic retry.'}
    if(@($testOutput | Where-Object { $_ -ceq 'running 1 test' }).Count -ne 1 -or
        @($testOutput | Where-Object { $_ -cmatch '^test result: ok\. 1 passed; 0 failed; 0 ignored;' }).Count -ne 1){throw 'Exact owner test did not run and pass once. Preserve worktree and evidence.'}
    $after=switch($mode){'rollback'{'clean'};'review'{'either'};default{'edited'}}
    Assert-Worktree $after;Assert-Checkouts
    Write-Host 'debug_development_and_primary_checkouts_unchanged=1'
    Write-Host "Status: DEBUG_$($mode.ToUpperInvariant())_PASSED_PENDING_REVIEW"
} finally {
    foreach($key in $vars){Remove-Item "Env:$key" -ErrorAction SilentlyContinue}
    Pop-Location
}
