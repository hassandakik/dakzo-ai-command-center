# Phase 10B revised: separate single-line assertion qualification.
[CmdletBinding(DefaultParameterSetName='Preview')]
param(
    [Parameter(Mandatory=$true,ParameterSetName='Preview')][switch]$DetachedWorktreeConfirmed,
    [Parameter(Mandatory=$true,ParameterSetName='Preview')][switch]$LocalOnlyConfirmed,
    [Parameter(Mandatory=$true,ParameterSetName='Apply')][string]$ApplyRun,
    [Parameter(Mandatory=$true,ParameterSetName='Validate')][string]$ValidateRun,
    [Parameter(Mandatory=$true,ParameterSetName='Rollback')][string]$RollbackRun,
    [Parameter(Mandatory=$true,ParameterSetName='Apply')]
    [Parameter(Mandatory=$true,ParameterSetName='Validate')]
    [Parameter(Mandatory=$true,ParameterSetName='Rollback')][string]$ApprovedPlanSha256,
    [Parameter(Mandatory=$true,ParameterSetName='Review')][string]$ReviewRun
)
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$principal = New-Object Security.Principal.WindowsPrincipal($identity)
if ($principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) { throw 'Use ordinary non-administrator PowerShell.' }
if (Get-Process -Name 'dakzo-foundation' -ErrorAction SilentlyContinue) { throw 'Close DAKZO and its development server.' }
if (Get-ChildItem Env: | Where-Object { $_.Name -match '^(GIT_|DAKZO_(MODEL_|DASHBOARD_|REPO_|REAL_|PATCH_|VALIDATION_|PROPOSAL_|CODE_PROPOSAL_|PLANNER_|MULTI_))' }) { throw 'Inherited lab or Git override detected.' }
$vars = @('DAKZO_MULTI_V2_RUN','DAKZO_MULTI_V2_MODE','DAKZO_MULTI_V2_COMMIT','DAKZO_MULTI_V2_APPROVAL','DAKZO_MULTI_V2_CARGO','GIT_NO_LAZY_FETCH','GIT_TERMINAL_PROMPT')
$baseCommit = 'cbf1b59eda4f5ba768f893c68921ae89c829cbf2'
$baseTree = 'a390c5bba7ab440508afef3fef89e0eebcf59149'
$targets = @('src-tauri/src/model_http.rs','src-tauri/src/repository_review.rs')
$inventory = Get-Content -LiteralPath (Join-Path $repo 'src-tauri\src\repository_lab\real_edit_inventory.json') -Raw | ConvertFrom-Json
if ($inventory.schema -ne 1 -or $inventory.commit -cne $baseCommit -or $inventory.tree -cne $baseTree -or $inventory.files.Count -ne 78) { throw 'Unexpected committed inventory.' }
function Assert-PlainDirectory([string]$Path) {
    $item = Get-Item -LiteralPath $Path -Force
    if (!$item.PSIsContainer -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) { throw "Expected plain directory: $Path" }
}
function Ensure-PlainDirectory([string]$Path) {
    if (!(Test-Path -LiteralPath $Path)) { [void](New-Item -ItemType Directory -Path $Path) }
    Assert-PlainDirectory $Path
}
function Assert-PlainFile([string]$Path) {
    $item = Get-Item -LiteralPath $Path -Force
    if ($item.PSIsContainer -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) { throw "Expected plain file: $Path" }
}
function Invoke-Git([string]$Directory,[string[]]$Arguments) {
    $result = @(& $git --no-replace-objects -C $Directory -c core.longpaths=true -c core.autocrlf=false -c core.eol=lf -c core.fsmonitor=false -c "core.hooksPath=$hooks" @Arguments)
    if ($LASTEXITCODE -ne 0) { throw "Git verification failed: $($Arguments[0])" }
    return $result
}
function Assert-Primary {
    $head = @(Invoke-Git $repo @('rev-parse','--verify','HEAD'))
    # Respect the primary checkout's existing line-ending configuration.
    $dirty = @(& $git --no-replace-objects -C $repo -c core.fsmonitor=false -c "core.hooksPath=$hooks" status --porcelain=v1 --untracked-files=no)
    if ($LASTEXITCODE -ne 0) { throw 'Primary checkout status failed.' }
    if ($head.Count -ne 1 -or $head[0] -cne $commit -or $dirty.Count) { throw 'Primary tracked checkout changed or is dirty.' }
}
function Assert-Worktree([string]$Expected) {
    Assert-PlainDirectory $dir
    Assert-PlainDirectory $worktree
    Assert-PlainFile (Join-Path $worktree '.git')
    $head = @(Invoke-Git $worktree @('rev-parse','--verify','HEAD'))
    $tree = @(Invoke-Git $worktree @('rev-parse','HEAD^{tree}'))
    $top = @(Invoke-Git $worktree @('rev-parse','--show-toplevel'))
    if ($head.Count -ne 1 -or $head[0] -cne $baseCommit -or $tree.Count -ne 1 -or $tree[0] -cne $baseTree -or
        $top.Count -ne 1 -or (Resolve-Path -LiteralPath $top[0]).Path -ine (Resolve-Path -LiteralPath $worktree).Path) { throw 'Wrong detached worktree identity.' }
    $branch = @(& $git --no-replace-objects -C $worktree symbolic-ref -q HEAD)
    if ($LASTEXITCODE -ne 1 -or $branch.Count) { throw 'Worktree is not detached.' }
    $common = @(Invoke-Git $worktree @('rev-parse','--path-format=absolute','--git-common-dir'))
    $primaryCommon = @(Invoke-Git $repo @('rev-parse','--path-format=absolute','--git-common-dir'))
    if ($common.Count -ne 1 -or $primaryCommon.Count -ne 1 -or (Resolve-Path -LiteralPath $common[0]).Path -ine (Resolve-Path -LiteralPath $primaryCommon[0]).Path) {
        throw 'Worktree is not linked to this repository.'
    }
    $staged = @(Invoke-Git $worktree @('diff','--cached','--name-only','--no-ext-diff'))
    if ($staged.Count) { throw 'Staged modifications are not permitted.' }
    $index = @(Invoke-Git $worktree @('ls-files','-v'))
    if ($index.Count -ne $inventory.files.Count) { throw 'Tracked index count differs.' }
    foreach ($entry in $inventory.files) {
        if ($entry.path -cnotmatch '^[a-zA-Z0-9_./-]+$' -or $entry.path -match '(^|/)(\.|\.\.|\.git)(/|$)' -or
            $index -cnotcontains "H $($entry.path)") { throw 'Unexpected tracked path or index flag.' }
        $p = $worktree
        $parts = $entry.path.Split('/')
        for ($n=0; $n -lt $parts.Length-1; $n++) { $p = Join-Path $p $parts[$n]; Assert-PlainDirectory $p }
        $p = Join-Path $p $parts[$parts.Length-1]; Assert-PlainFile $p
        if ($targets -cnotcontains $entry.path -and (Get-Item -LiteralPath $p).Length -ne $entry.bytes) { throw 'Tracked file size changed.' }
    }
    $status = @(Invoke-Git $worktree @('status','--porcelain=v1','--untracked-files=all'))
    $edited = ($status.Count -eq 2 -and $status -ccontains " M $($targets[0])" -and $status -ccontains " M $($targets[1])")
    if ($status.Count -and !$edited) { throw 'Unexpected tracked/untracked worktree change.' }
    if (($Expected -eq 'clean' -and $edited) -or ($Expected -eq 'edited' -and !$edited)) { throw 'Unexpected worktree state.' }
    $check = @($inventory.files | Where-Object { !$edited -or $targets -cnotcontains $_.path })
    $hashArguments = @('hash-object','--no-filters','--') + @($check | ForEach-Object { $_.path })
    $oids = @(Invoke-Git $worktree $hashArguments)
    if ($oids.Count -ne $check.Count) { throw 'Git raw blob inventory count differs.' }
    for ($n=0; $n -lt $check.Count; $n++) {
        if ($oids[$n] -cne $check[$n].oid) { throw "Committed raw blob mismatch: $($check[$n].path)" }
    }
    Write-Host "multi_git_inventory_verified=$($check.Count)/78 (both edited targets independently checked by Rust)"
}
Push-Location $repo
try {
    $git = (Get-Command git.exe -CommandType Application -ErrorAction Stop | Select-Object -First 1).Source
    $cargo = (Get-Command cargo.exe -CommandType Application -ErrorAction Stop | Select-Object -First 1).Source
    $env:GIT_NO_LAZY_FETCH = '1'
    $env:GIT_TERMINAL_PROMPT = '0'
    Assert-PlainDirectory $env:LOCALAPPDATA
    $app = Join-Path $env:LOCALAPPDATA 'com.dakzo.foundationpreview'
    Assert-PlainDirectory $app
    $base = Join-Path $app 'multi-edit-v2-lab'
    Ensure-PlainDirectory $base
    # Dedicated empty hook directory; no permanent Git configuration changes.
    $hooks = Join-Path $base 'empty-hooks'
    Ensure-PlainDirectory $hooks
    if (@(Get-ChildItem -LiteralPath $hooks -Force).Count) { throw 'Expected empty hook directory.' }
    $head = @(Invoke-Git $repo @('rev-parse','--verify','HEAD'))
    if ($head.Count -ne 1 -or $head[0] -cnotmatch '^[a-f0-9]{40}$') { throw 'Cannot identify implementation commit.' }
    $commit = $head[0]
    Assert-Primary
    $manifest = Join-Path $repo 'src-tauri\Cargo.toml'
    $mode = $PSCmdlet.ParameterSetName.ToLowerInvariant()
    if ($mode -eq 'preview') {
        if (!$DetachedWorktreeConfirmed -or !$LocalOnlyConfirmed) { throw 'Explicit detached-worktree and local-model consent required.' }
        $listeners = @(Get-NetTCPConnection -State Listen -LocalPort 11434 -ErrorAction Stop)
        if (!$listeners -or @($listeners | Where-Object { $_.LocalAddress -notin @('127.0.0.1','::1') }).Count -or
            !(@($listeners | Where-Object { $_.LocalAddress -eq '127.0.0.1' }).Count)) { throw 'Ollama must listen only on loopback with IPv4 available.' }
        foreach ($listener in $listeners) {
            if ((Get-Process -Id $listener.OwningProcess -ErrorAction Stop).ProcessName -ine 'ollama') { throw 'Unexpected model endpoint owner.' }
        }
        & $cargo test --locked --manifest-path $manifest
        if ($LASTEXITCODE -ne 0) { throw 'Regression tests failed.' }
        Assert-Primary
        $run = [guid]::NewGuid().ToString('N')
        $dir = Join-Path $base $run
        if (Test-Path -LiteralPath $dir) { throw 'Run already exists.' }
        [void](New-Item -ItemType Directory -Path $dir)
        $worktree = Join-Path $dir 'w'
        Write-Host "multi_run_id=$run"
        & $git --no-replace-objects -C $repo -c core.longpaths=true -c core.autocrlf=false -c core.eol=lf -c core.fsmonitor=false -c "core.hooksPath=$hooks" worktree add --detach $worktree $baseCommit
        if ($LASTEXITCODE -ne 0) { throw 'Detached worktree creation failed; preserve it.' }
    } else {
        $run = switch ($mode) { 'apply' { $ApplyRun } 'validate' { $ValidateRun } 'rollback' { $RollbackRun } 'review' { $ReviewRun } }
        if ($run -cnotmatch '^[a-f0-9]{32}$') { throw 'Use the exact original run ID.' }
        $dir = Join-Path $base $run
        $worktree = Join-Path $dir 'w'
        if ($mode -ne 'review') {
            if ($ApprovedPlanSha256 -cnotmatch '^[a-f0-9]{64}$') { throw 'Supply the exact approved plan digest.' }
            $env:DAKZO_MULTI_V2_APPROVAL = $ApprovedPlanSha256
        }
    }
    $before = switch ($mode) { 'preview' { 'clean' } 'apply' { 'clean' } 'validate' { 'edited' } 'rollback' { 'edited' } 'review' { 'either' } }
    Assert-Worktree $before
    $env:DAKZO_MULTI_V2_RUN = $run
    $env:DAKZO_MULTI_V2_MODE = $mode
    $env:DAKZO_MULTI_V2_COMMIT = $commit
    $env:DAKZO_MULTI_V2_CARGO = $cargo
    Write-Host "multi_mode=$mode"
    Write-Host "multi_worktree=$worktree"
    $test = "repository_lab::real_edit::planner::multi::revised::tests::owner_$mode"
    & $cargo test --locked --manifest-path $manifest $test -- --ignored --exact --nocapture --test-threads=1
    if ($LASTEXITCODE -ne 0) { throw 'Multi-file action rejected, failed or uncertain; preserve the worktree and evidence. No automatic retry.' }
    $after = switch ($mode) { 'preview' { 'clean' } 'apply' { 'edited' } 'validate' { 'edited' } 'rollback' { 'clean' } 'review' { 'either' } }
    Assert-Worktree $after
    Assert-Primary
    Write-Host 'multi_primary_tracked_checkout_unchanged=1'
    Write-Host "Status: MULTI_$($mode.ToUpperInvariant())_PASSED_PENDING_REVIEW"
} finally {
    foreach ($key in $vars) { Remove-Item "Env:$key" -ErrorAction SilentlyContinue }
    Pop-Location
}
