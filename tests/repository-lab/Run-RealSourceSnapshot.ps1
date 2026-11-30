# Phase 8E1: explicitly approve three committed DAKZO Rust blobs.
# Git reads are owner-side preparation, never a model/controller action.
[CmdletBinding(DefaultParameterSetName='Capture')]
param(
    [Parameter(Mandatory=$true,ParameterSetName='Capture')][switch]$DakzoSourcesConfirmed,
    [Parameter(Mandatory=$true,ParameterSetName='Review')][string]$ReviewRun
)
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$principal = New-Object Security.Principal.WindowsPrincipal($identity)
if ($principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) { throw 'Use ordinary non-administrator PowerShell.' }
if (Get-Process -Name 'dakzo-foundation' -ErrorAction SilentlyContinue) { throw 'Close DAKZO and its dev server.' }
if (Get-ChildItem Env: | Where-Object { $_.Name -match '^DAKZO_(MODEL_|DASHBOARD_|REPO_LAB_|REPO_LIVE_|REAL_SOURCE_)' }) { throw 'Inherited lab activation detected.' }
$vars = @('DAKZO_REAL_SOURCE_RUN','DAKZO_REAL_SOURCE_MODE')
$gitEnvironmentSet = $false
$selection = @(
    @{Path='src-tauri/src/model_http.rs';Name='model_http.rs'},
    @{Path='src-tauri/src/repository_review.rs';Name='repository_review.rs'},
    @{Path='src-tauri/src/repository_live.rs';Name='repository_live.rs'}
)
function Assert-PlainDirectory([string]$Path) {
    $item = Get-Item -LiteralPath $Path -Force
    if (!$item.PSIsContainer -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) { throw 'Expected a plain staging directory.' }
}
function Ensure-PlainDirectory([string]$Path) {
    if (!(Test-Path -LiteralPath $Path)) { [void](New-Item -ItemType Directory -Path $Path) }
    Assert-PlainDirectory $Path
}
function Export-Blob([string]$Git,[string]$Oid,[string]$Destination,[int]$ExpectedSize) {
    if ($Oid -cnotmatch '^[a-f0-9]{40}$' -or $ExpectedSize -lt 1 -or $ExpectedSize -gt 32768) { throw 'Invalid blob budget.' }
    # Raw stdout bytes: no PowerShell text redirection, checkout filters or source execution.
    $info = New-Object Diagnostics.ProcessStartInfo
    $info.FileName = $Git
    $info.Arguments = "--no-replace-objects cat-file blob $Oid"
    $info.WorkingDirectory = $repo
    $info.UseShellExecute = $false
    $info.RedirectStandardOutput = $true
    $info.RedirectStandardError = $true
    $info.CreateNoWindow = $true
    $info.EnvironmentVariables['GIT_NO_LAZY_FETCH'] = '1'
    $info.EnvironmentVariables['GIT_TERMINAL_PROMPT'] = '0'
    $p = New-Object Diagnostics.Process
    $p.StartInfo = $info
    $started = $false
    try {
        $started = $p.Start()
        if (!$started) { throw 'Git blob export failed to start.' }
        $stderr = $p.StandardError.ReadToEndAsync()
        $out = [IO.File]::Open($Destination,[IO.FileMode]::CreateNew,[IO.FileAccess]::Write,[IO.FileShare]::None)
        try {
            $buffer = New-Object byte[] 4096
            $total = 0
            while (($n = $p.StandardOutput.BaseStream.Read($buffer,0,$buffer.Length)) -gt 0) {
                $total += $n
                if ($total -gt $ExpectedSize -or $total -gt 32768) { throw 'Blob output exceeded approved size.' }
                $out.Write($buffer,0,$n)
            }
            $out.Flush()
        } finally { $out.Dispose() }
        if (!$p.WaitForExit(5000)) { throw 'Git did not finish after output closed.' }
        if ($p.ExitCode -ne 0 -or $total -ne $ExpectedSize) { throw 'Git blob export failed or length differed.' }
        [void]$stderr.GetAwaiter().GetResult()
    } finally {
        if ($started -and !$p.HasExited) { $p.Kill(); $p.WaitForExit() }
        $p.Dispose()
    }
}
Push-Location $repo
try {
    $manifest = Join-Path $repo 'src-tauri\Cargo.toml'
    if ($PSCmdlet.ParameterSetName -eq 'Review') {
        if ($ReviewRun -cnotmatch '^[a-f0-9]{32}$') { throw 'Use the original real-source run ID.' }
        $env:DAKZO_REAL_SOURCE_RUN = $ReviewRun
        $env:DAKZO_REAL_SOURCE_MODE = 'review'
        & cargo test --locked --manifest-path $manifest repository_lab::real_snapshot::tests::owner_review -- --ignored --exact --nocapture --test-threads=1
        if ($LASTEXITCODE -ne 0) { throw 'Retained snapshot review failed.' }
        Write-Host 'Status: REAL_SOURCE_REVIEW_PASSED_PENDING_REVIEW'
    } else {
        if (!$DakzoSourcesConfirmed) { throw 'Explicitly confirm the three named committed DAKZO source files.' }
        if (Get-ChildItem Env: | Where-Object { $_.Name -match '^GIT_' }) { throw 'Use a clean PowerShell without inherited Git overrides.' }
        $git = (Get-Command git.exe -CommandType Application -ErrorAction Stop | Select-Object -First 1).Source
        $env:GIT_NO_LAZY_FETCH = '1'
        $env:GIT_TERMINAL_PROMPT = '0'
        $gitEnvironmentSet = $true
        $dirty = & $git --no-replace-objects status --porcelain --untracked-files=no
        if ($LASTEXITCODE -ne 0 -or $dirty) { throw 'A clean tracked checkout is required.' }
        $commit = (& $git --no-replace-objects rev-parse --verify HEAD).Trim()
        if ($LASTEXITCODE -ne 0 -or $commit -cnotmatch '^[a-f0-9]{40}$') { throw 'Cannot identify the exact source commit.' }
        & cargo test --locked --manifest-path $manifest
        if ($LASTEXITCODE -ne 0) { throw 'Regression tests failed.' }
        $current = (& $git --no-replace-objects rev-parse --verify HEAD).Trim()
        $dirty = & $git --no-replace-objects status --porcelain --untracked-files=no
        if ($LASTEXITCODE -ne 0 -or $dirty -or $current -cne $commit) { throw 'Checkout changed during preparation.' }
        Assert-PlainDirectory $env:LOCALAPPDATA
        $app = Join-Path $env:LOCALAPPDATA 'com.dakzo.foundationpreview'
        Ensure-PlainDirectory $app
        $base = Join-Path $app 'real-source-lab'
        Ensure-PlainDirectory $base
        $run = [guid]::NewGuid().ToString('N')
        $dir = Join-Path $base $run
        if (Test-Path -LiteralPath $dir) { throw 'Run directory already exists.' }
        [void](New-Item -ItemType Directory -Path $dir)
        Assert-PlainDirectory $dir
        $stage = Join-Path $dir 'source'
        [void](New-Item -ItemType Directory -Path $stage)
        Assert-PlainDirectory $stage
        Write-Host "real_source_run_id=$run"
        Write-Host "real_source_directory=$dir"
        $files = @()
        $total = 0
        foreach ($item in $selection) {
            $entry = @(& $git --no-replace-objects ls-tree $commit -- $item.Path)
            if ($LASTEXITCODE -ne 0 -or $entry.Count -ne 1 -or $entry[0] -cnotmatch '^100(644|755) blob ([a-f0-9]{40})\t(.+)$') { throw 'Expected one committed regular file.' }
            $oid = $Matches[2]
            if ($Matches[3] -cne $item.Path) { throw 'Unexpected committed source path.' }
            $length = (& $git --no-replace-objects cat-file -s $oid).Trim()
            if ($LASTEXITCODE -ne 0 -or $length -notmatch '^[0-9]{1,5}$') { throw 'Invalid blob size.' }
            $size = [int]$length
            $total += $size
            if ($size -lt 1 -or $size -gt 32768 -or $total -gt 65536) { throw 'Approved source exceeds size budget.' }
            $dest = Join-Path $stage $item.Name
            Export-Blob $git $oid $dest $size
            $actualOid = (& $git --no-replace-objects hash-object --no-filters -- $dest).Trim()
            if ($LASTEXITCODE -ne 0 -or $actualOid -cne $oid) { throw 'Exported blob identity mismatch.' }
            $digest = (Get-FileHash -LiteralPath $dest -Algorithm SHA256).Hash.ToLowerInvariant()
            $files += [ordered]@{source_path=$item.Path;git_blob_oid=$oid;bytes=$size;sha256=$digest}
        }
        $config = [ordered]@{schema=1;run_id=$run;commit=$commit;files=$files}
        $configPath = Join-Path $dir 'selection.json'
        $encoding = New-Object Text.UTF8Encoding($false)
        $bytes = $encoding.GetBytes(($config | ConvertTo-Json -Depth 6))
        $out = [IO.File]::Open($configPath,[IO.FileMode]::CreateNew,[IO.FileAccess]::Write,[IO.FileShare]::None)
        try { $out.Write($bytes,0,$bytes.Length); $out.Flush() } finally { $out.Dispose() }
        $current = (& $git --no-replace-objects rev-parse --verify HEAD).Trim()
        $dirty = & $git --no-replace-objects status --porcelain --untracked-files=no
        if ($LASTEXITCODE -ne 0 -or $dirty -or $current -cne $commit) { throw 'Checkout changed during export; preserve incomplete staging.' }
        $env:DAKZO_REAL_SOURCE_RUN = $run
        $env:DAKZO_REAL_SOURCE_MODE = 'capture'
        & cargo test --locked --manifest-path $manifest repository_lab::real_snapshot::tests::owner_capture -- --ignored --exact --nocapture --test-threads=1
        if ($LASTEXITCODE -ne 0) { throw 'Real-source snapshot not accepted; preserve original staging.' }
        Write-Host 'Status: REAL_SOURCE_SNAPSHOT_PASSED_PENDING_REVIEW'
    }
} finally {
    foreach ($key in $vars) { Remove-Item "Env:$key" -ErrorAction SilentlyContinue }
    if ($gitEnvironmentSet) { Remove-Item Env:GIT_NO_LAZY_FETCH,Env:GIT_TERMINAL_PROMPT -ErrorAction SilentlyContinue }
    Pop-Location
}
