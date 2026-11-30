# Phase 11B: Cargo JSON artifact verification v3, two-step fresh owner-approved run.
# Prior evidence remains pinned; new Rust candidate and native broker rebuilt.
# Windows PowerShell 5.1. Do not install over or execute from accepted worktree.
[CmdletBinding(DefaultParameterSetName='Prepare')]
param(
 [Parameter(Mandatory=$true,ParameterSetName='Prepare')][switch]$PrepareConfirmed,
 [Parameter(Mandatory=$true,ParameterSetName='Execute')][string]$ExecuteRun,
 [Parameter(Mandatory=$true,ParameterSetName='Execute')][string]$ApprovedPlanSha256
)
Set-StrictMode -Version Latest
$ErrorActionPreference='Stop'
if($PSCmdlet.ParameterSetName -eq 'Prepare' -and !$PrepareConfirmed){throw 'Explicit preparation confirmation required.'}
if($env:OS -cne 'Windows_NT'){throw 'Windows qualification required.'}
$identity=[Security.Principal.WindowsIdentity]::GetCurrent()
$principal=New-Object Security.Principal.WindowsPrincipal($identity)
if($principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)){throw 'Use ordinary non-elevated PowerShell.'}
if(Get-Process -Name 'dakzo-foundation','dakzo_phase10d','broker' -ErrorAction SilentlyContinue){throw 'Close DAKZO and any previous broker; do not overlap runs.'}
if(@(Get-ChildItem Env: | Where-Object {$_.Name -match '^(GIT_|DAKZO_|RUSTC$|RUSTC_WRAPPER$|RUSTC_WORKSPACE_WRAPPER$|RUSTFLAGS$|CARGO_ENCODED_RUSTFLAGS$|CARGO_BUILD_RUSTC$|CARGO_TARGET_DIR$)'}).Count){throw 'Inherited execution overrides detected; use fresh ordinary PowerShell.'}
$kit=(Resolve-Path -LiteralPath $PSScriptRoot).Path
$repo=(Resolve-Path -LiteralPath (Join-Path $env:USERPROFILE 'Documents\Codex\2026-11-26\task\phase10-worktree')).Path
if($kit -ieq $repo -or $kit.StartsWith($repo+'\',[StringComparison]::OrdinalIgnoreCase)){throw 'Extract kit outside the accepted repository.'}
$acceptedRun='a8e9ccaba0424cdd8535cb86f43f39f4'
$acceptedReport='d938196108e6428ebf5d563eed6a7b3583e8e9b1abd7399acc424a7ad5453152'
$accepted11AReport='c946c1f49e5caa8865348bc725ae90ed25a39f542f5f2c84fadd45b5b6885c1b'
$accepted11ARun='1a6d20067440490898ee4f825f74b094'
$acceptedRecovery='0c78c5820d8b49f8831ba89d31f491e0'
$operations=@('guard','timeout','cargo-check','path-probe','fs-rename','git-init','git-add','git-commit','git-head','git-tree','git-commit-read','git-tree-id','git-source-read','git-manifest-read','git-lock-read','git-status','git-remote')
$pins=[ordered]@{
    'accepted-10f-evidence.json'='91b13176e399864ee9425ab26348a1ee1b48e7dd9eb1c6123c235283f02b3783'
    'accepted-11a-parent.json'='855b6e8c67defc0f5a520e2033698a8ee7a362c1986da0299315acb8347fda31'
    'accepted-source-manifest.json'='ff26bccb6e35900dbaa3e16de62d9f0691b3bf99e224e72f746384e24a855eeb'
    'candidate-manifest.json'='5e6d579f3bc1c978bc20037cefb4edbf42881750d013f68a832993e44a9849cc'
    'contained-broker.cpp'='bf835479cb508dd53edbdbf8f45c4f69409d1fe85c0562163610c063805183db'
    'previous-failed-run.json'='6d8617a56832328c242710f5e95c1b81f0cf322593f11648a7af06755f042326'
    'previous-v2-failed-run.json'='1fc25b85d7887c12996d22b852210e8e3a6da08cb9a98751e1ae7d61e1aa9e43'
    'retained-candidate-manifest.json'='4b84caa8098745de058861b73867d4780c0f64e2886bbf618c0105112ae6674f'
    'retained-expected-tests.json'='4bca6357f16fc9e9ccbcc4ff898878d3153ca4cbee98a2093db6201fa06edf5e'
    'expected-tests.json'='83eb5e8af048a25ecfafd735be7be8cb72aa42a34bfb77663c1bb04d93107aad'
    'fixture/Cargo.lock'='7d14b0c2add7d59b410819aed94af16007015a95d7d3538d61fc9e68df0b392b'
    'fixture/Cargo.toml'='3b66ecd183b6767eff6b7288f62846fb74bc3b8791e56dc4c9598c00cb67b261'
    'fixture/canary.txt'='2f0d0364ff695ce937855e0f5e4c05e346ea30e762bbc12827b88219fc6ef644'
    'fixture/src/lib.rs'='db4a28ee2daf5fda5a697ff584e4e956eb713d07fc2e76a3513f8dc4de7f8328'
    'legacy-worker-probe.cpp'='1b1d754c3809a9ac6b3df428f6cd23f57f8a1e7a6c90185fac3877a6118270e9'
    'overlay/src-tauri/src/controller.rs'='5bfe1594e06cdf9509e207cb0cc61562445d91b67fbe42ef8d33e8ac83d2029c'
    'overlay/src-tauri/src/main.rs'='d284612cb4af5dcaf581e55f2aee3c933e1e186d2307f61b064bb0ca1f4dcfeb'
    'overlay/src-tauri/src/security11a.rs'='14cc60f5f98acbc388cc3e452e288866aa68289076b81f587e3b9514a3e05c12'
    'overlay/src-tauri/src/security11b.rs'='420aa14fd83a9d5c551a3d2354182d6d545cd050afb2ba27306acbb3e8e64518'
}
function Get-Sha([string]$Path){(Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()}
function Assert-Plain([string]$Path,[bool]$Directory){
    $item=Get-Item -LiteralPath $Path -Force
    if($item.PSIsContainer -ne $Directory -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)){throw "Unexpected path type: $Path"}
}
# Source/overlay manifests retain their narrow ASCII grammar. A Git archive
# can contain ordinary Windows filenames with spaces or punctuation. Treat
# that separate, pinned inventory as data, never as commands or authority.
function Assert-RelativePath([string]$Relative,[bool]$ArchivePath=$false){
    $display=ConvertTo-Json -InputObject $Relative -Compress
    if([string]::IsNullOrEmpty($Relative) -or $Relative.Length -gt 1024 -or $Relative.StartsWith('/') -or $Relative.Contains('\')){throw "Invalid relative path: $display"}
    if(!$ArchivePath -and $Relative -cnotmatch '^[A-Za-z0-9_+./-]+$'){throw "Invalid source manifest path: $display"}
    foreach($part in $Relative.Split('/')){
        if([string]::IsNullOrEmpty($part) -or $part.Length -gt 255 -or $part -cnotmatch '^[ -~]+$' -or $part -match '[<>:"|?*~]' -or $part.StartsWith(' ') -or $part.EndsWith(' ') -or $part.EndsWith('.') -or $part -in @('.','..','.git')){throw "Unsafe path component: $display"}
        $stem=($part.Split('.')[0]).TrimEnd(' ')
        if($stem -match '^(CON|PRN|AUX|NUL|COM[0-9]|LPT[0-9]|CONIN\$|CONOUT\$)$'){throw "Reserved device path: $display"}
    }
}
function Plain-Relative([string]$Base,[string]$Relative,[bool]$ArchivePath=$false){
    Assert-RelativePath $Relative $ArchivePath
    Assert-Plain $Base $true;$parts=$Relative.Split('/');$p=$Base
    for($i=0;$i -lt $parts.Length;$i++){$p=Join-Path $p $parts[$i];Assert-Plain $p ($i -lt $parts.Length-1)}
    return $p
}
function New-RelativeFilePath([string]$Base,[string]$Relative){
    Assert-RelativePath $Relative $false
    Assert-Plain $Base $true;$parts=$Relative.Split('/');$p=$Base
    for($i=0;$i -lt $parts.Length-1;$i++){
        $p=Join-Path $p $parts[$i]
        if(!(Test-Path -LiteralPath $p)){[void](New-Item -ItemType Directory -Path $p)}
        Assert-Plain $p $true
    }
    $p=Join-Path $p $parts[-1]
    if(Test-Path -LiteralPath $p){Assert-Plain $p $false}
    return $p
}
function Save-NewText([string]$Path,[string]$Text){
    $bytes=[Text.Encoding]::UTF8.GetBytes($Text)
    $f=[IO.File]::Open($Path,[IO.FileMode]::CreateNew,[IO.FileAccess]::Write,[IO.FileShare]::None)
    try{$f.Write($bytes,0,$bytes.Length);$f.Flush($true)}finally{$f.Dispose()}
    if((Get-Item -LiteralPath $Path).Length -ne $bytes.Length -or [IO.File]::ReadAllText($Path) -cne $Text){throw 'Evidence readback mismatch.'}
}
function Assert-Kit {foreach($name in $pins.Keys){if((Get-Sha (Plain-Relative $kit $name)) -cne $pins[$name]){throw "Kit checksum mismatch: $name"}}}
Assert-Kit
function Candidate-Records([string]$Directory){
    Assert-Plain $Directory $true
    $pending=New-Object 'System.Collections.Generic.Stack[object]'
    $pending.Push([pscustomobject]@{absolute=$Directory;relative=''})
    $seen=@{};$n=0;$dirs=0
    while($pending.Count -gt 0){
        $d=$pending.Pop();$dirs++;if($dirs -gt 2000){throw 'Candidate directory inventory exceeds bound.'}
        Assert-Plain $d.absolute $true
        foreach($item in @(Get-ChildItem -LiteralPath $d.absolute -Force|Sort-Object Name)){
            $relative=if($d.relative -eq ''){$item.Name}else{$d.relative+'/'+$item.Name}
            Assert-RelativePath $relative $true
            if($seen.ContainsKey($relative)){throw "Candidate path alias or duplicate: $relative"};$seen[$relative]=$true
            if($item.Attributes -band [IO.FileAttributes]::ReparsePoint){throw "Unexpected candidate reparse point: $relative"}
            if($item.PSIsContainer){$pending.Push([pscustomobject]@{absolute=$item.FullName;relative=$relative})}else{
                $n++;if($n -gt 2000 -or $item.Length -gt 1GB){throw "Candidate archive exceeds bounded inventory: $relative"}
                $path=Plain-Relative $Directory $relative $true
                [pscustomobject]@{path=$relative;bytes=$item.Length;sha256=(Get-Sha $path)}
            }
        }
    }
}
function Assert-RecordEquality($Expected,$Actual,[string]$Context){
    $e=@($Expected|Sort-Object path);$a=@($Actual|Sort-Object path)
    if($e.Count -ne $a.Count){throw "$Context inventory count differs: expected $($e.Count), actual $($a.Count)"}
    for($i=0;$i -lt $e.Count;$i++){
        if($e[$i].path -cne $a[$i].path -or $e[$i].bytes -ne $a[$i].bytes -or $e[$i].sha256 -cne $a[$i].sha256){throw "$Context inventory differs: expected $($e[$i].path), actual $($a[$i].path)"}
    }
}
function Get-TestBinary($Result){
    $m=@($Result.Errors|Where-Object {$_ -match '^\s*Running unittests src[\\/]main\.rs \((.+\.exe)\)\s*$'})
    if($m.Count -ne 1){throw 'Cannot identify exact candidate test executable from Cargo output.'}
    $s=[regex]::Match($m[0],'^\s*Running unittests src[\\/]main\.rs \((.+\.exe)\)\s*$').Groups[1].Value
    if(![IO.Path]::IsPathRooted($s)){$s=Join-Path $candidate $s}
    $p=(Resolve-Path -LiteralPath $s).Path
    $t=(Resolve-Path -LiteralPath $target).Path
    if(!$p.StartsWith($t+'\',[StringComparison]::OrdinalIgnoreCase)){throw 'Test executable outside isolated target.'};Assert-Plain $p $false
    return $p
}
function Get-BodyHash([string]$s){$h=[Security.Cryptography.SHA256]::Create();try{return ([BitConverter]::ToString($h.ComputeHash([Text.Encoding]::UTF8.GetBytes($s)))).Replace('-','').ToLowerInvariant()}finally{$h.Dispose()}}
function Read-AuditEnvelope([string]$Path){
    Assert-Plain $Path $false;if((Get-Item -LiteralPath $Path).Length -gt 8192){throw 'Oversized audit record.'}
    $raw=[IO.File]::ReadAllText($Path);$m=[regex]::Match($raw,'^\{"body":(\{.*\}),"sha256":"([0-9a-f]{64})"\}$')
    if(!$m.Success -or (Get-BodyHash $m.Groups[1].Value) -cne $m.Groups[2].Value){throw 'Audit envelope hash mismatch.'}
    return ($raw|ConvertFrom-Json)
}
function Checkpoint([string]$Name,$Value){
    $p=Join-Path $evidence ($Name+'.json');Save-NewText $p (ConvertTo-Json -InputObject $Value -Depth 20)
    $h=Get-Sha $p;Save-NewText (Join-Path $evidence ($Name+'.sha256')) ($h+"`n")
    Write-Host "phase11b_checkpoint=$Name,$h"
}
function Quote([string]$s){if($s -match '["\r\n]' -or $s.EndsWith('\')){throw 'Unsupported trusted path.'};return ('"'+$s+'"')}
function Invoke-Process([string]$Exe,[string]$Arguments,[string]$Directory,[string]$Name,[int]$Seconds){
    Assert-Plain $Exe $false;Assert-Plain $Directory $true
    $stdout=Join-Path $evidence ($Name+'.stdout.log');$stderr=Join-Path $evidence ($Name+'.stderr.log')
    if((Test-Path -LiteralPath $stdout) -or (Test-Path -LiteralPath $stderr)){throw 'Log collision.'}
    Write-Host "phase11b_start=$Name"
    $proc=Start-Process -FilePath $Exe -ArgumentList $Arguments -WorkingDirectory $Directory -NoNewWindow -PassThru -RedirectStandardOutput $stdout -RedirectStandardError $stderr
    try{
        $null=$proc.Handle
        if(!$proc.WaitForExit($Seconds*1000)){
            try{$proc.Kill();[void]$proc.WaitForExit(5000)}catch{}
            throw "Trusted outer process timed out: $Name. This is not a process-tree termination guarantee. Preserve evidence."
        }
        $proc.Refresh();$code=$proc.ExitCode
    }finally{$proc.Dispose()}
    $out=@(Get-Content -LiteralPath $stdout);$err=@(Get-Content -LiteralPath $stderr)
    foreach($line in $out){Write-Host $line};foreach($line in $err){Write-Host $line}
    Write-Host "phase11b_exit=$Name,$code"
    Checkpoint ($Name+'-exit') ([ordered]@{code=$code;stdout_sha256=(Get-Sha $stdout);stderr_sha256=(Get-Sha $stderr)})
    return [pscustomobject]@{Code=$code;Lines=$out;Errors=$err}
}
function Require-Line($Result,[string]$Line){if($Result.Code -ne 0 -or @($Result.Lines|Where-Object {$_ -ceq $Line}).Count -ne 1){throw "Expected exact success marker: $Line"}}
function Review-10E([string]$Name){
    $runner=Plain-Relative $repo 'tests/repository-lab/Run-ControlledCodingWorkflow.ps1'
    $ps=Join-Path $env:SystemRoot 'System32\WindowsPowerShell\v1.0\powershell.exe';Assert-Plain $ps $false
    $oldModulePath=$env:PSModulePath
    try{$env:PSModulePath=Join-Path $env:SystemRoot 'System32\WindowsPowerShell\v1.0\Modules';$r=Invoke-Process $ps ('-NoProfile -NonInteractive -File '+(Quote $runner)+' -ReviewRun '+$acceptedRun) $repo $Name 1800}
    finally{$env:PSModulePath=$oldModulePath}
    foreach($line in @('phase10e_status=PHASE_10E_SUPERVISED_VERIFIED',"phase10e_report_sha256=$acceptedReport",'phase10e_review_only=1','phase10e_original_inventory_restored=1','phase10e_development_and_primary_checkouts_unchanged=1','Status: PHASE_10E_REVIEW_PASSED_PENDING_REVIEW')){Require-Line $r $line}
}

Assert-Kit
$parent=[IO.File]::ReadAllText((Plain-Relative $kit 'accepted-11a-parent.json'))|ConvertFrom-Json
$source=[IO.File]::ReadAllText((Plain-Relative $kit 'accepted-source-manifest.json'))|ConvertFrom-Json
$tenf=[IO.File]::ReadAllText((Plain-Relative $kit 'accepted-10f-evidence.json'))|ConvertFrom-Json
$overlay=[IO.File]::ReadAllText((Plain-Relative $kit 'candidate-manifest.json'))|ConvertFrom-Json
$tests=[IO.File]::ReadAllText((Plain-Relative $kit 'expected-tests.json'))|ConvertFrom-Json
if($parent.schema -ne 1 -or $parent.original_run -cne $accepted11ARun -or $parent.recovery_run -cne $acceptedRecovery -or $parent.recovery_report_sha256 -cne $accepted11AReport -or @($parent.candidate_files).Count -ne 105 -or @($parent.recovery_evidence).Count -ne 61 -or @($parent.original_evidence).Count -ne 45 -or @($source.source_files).Count -ne 76 -or @($tenf.log_inventory).Count -ne 12 -or @($overlay.overlay).Count -ne 4 -or @($tests.tests).Count -ne 305){throw 'Pinned manifest schema differs.'}
$local=[Environment]::GetFolderPath([Environment+SpecialFolder]::LocalApplicationData)
if((Resolve-Path -LiteralPath $local).Path -ine (Resolve-Path -LiteralPath $env:LOCALAPPDATA).Path){throw 'LocalAppData mismatch.'}
$app=Join-Path $local 'com.dakzo.foundationpreview';Assert-Plain $app $true
$temp=(Resolve-Path -LiteralPath $env:TEMP).Path;Assert-Plain $temp $true
$oldCandidate=Join-Path $temp ('D11A-'+$accepted11ARun+'\src')
$oldOriginal=Join-Path $app ('phase11a-security-lab\'+$accepted11ARun)
$oldRecovery=Join-Path $app ('phase11a-recovery-lab\'+$acceptedRecovery)
$tenfDir=Join-Path $app ('phase10f-security-lab\'+$tenf.run_id)
function Verify-Parents {
    Assert-RecordEquality $parent.candidate_files @(Candidate-Records $oldCandidate) 'Accepted 11A candidate'
    Assert-RecordEquality $parent.recovery_evidence @(Candidate-Records $oldRecovery) 'Accepted 11A recovery evidence'
    Assert-RecordEquality $parent.original_evidence @(Candidate-Records $oldOriginal) 'Accepted 11A original evidence'
    foreach($r in $source.source_files){$p=Plain-Relative $repo $r.path;if((Get-Item -LiteralPath $p).Length -ne $r.bytes -or (Get-Sha $p) -cne $r.sha256){throw "Accepted 10E source differs: $($r.path)"}}
    foreach($r in $tenf.log_inventory){$p=Plain-Relative $tenfDir $r.name;if((Get-Item -LiteralPath $p).Length -ne $r.bytes -or (Get-Sha $p) -cne $r.sha256){throw "Accepted 10F log differs: $($r.name)"}}
    $p=Plain-Relative $app ('phase10e-supervised-lab/'+$acceptedRun+'/workflow-final.json')
    if((Get-Sha $p) -cne $acceptedReport){throw 'Accepted 10E report differs.'}
    if((Get-Sha (Plain-Relative $oldRecovery 'phase11a-recovery-report.json')) -cne $accepted11AReport){throw 'Accepted 11A report differs.'}
    Write-Host 'phase11b_accepted_11a_candidate_verified=105/105'
    Write-Host 'phase11b_accepted_11a_recovery_verified=61/61'
    Write-Host 'phase11b_accepted_11a_original_verified=45/45'
    Write-Host 'phase11b_accepted_10e_sources_verified=76/76'
    Write-Host 'phase11b_accepted_10f_logs_verified=12/12'
}
function New-PlainDirectory([string]$p){if(Test-Path -LiteralPath $p){throw "Existing directory collision: $p"};[void](New-Item -ItemType Directory -Path $p);Assert-Plain $p $true}
function Copy-Pinned([string]$from,[string]$to){
    Assert-Plain $from $false
    if(Test-Path -LiteralPath $to){throw "Copy collision: $to"}
    $n=(Get-Item -LiteralPath $from).Length;if($n -gt 1GB){throw 'Tool file exceeds bound.'}
    $h=Get-Sha $from;[IO.File]::Copy($from,$to,$false)
    Assert-Plain $to $false;if((Get-Item -LiteralPath $to).Length -ne $n -or (Get-Sha $to) -cne $h -or (Get-Sha $from) -cne $h){throw 'Staged file copy differs.'}
}
function Read-Checkpoint([string]$dir,[string]$name){$p=Plain-Relative $dir ($name+'.json');$s=Plain-Relative $dir ($name+'.sha256');if((Get-Sha $p) -cne [IO.File]::ReadAllText($s).Trim()){throw "Checkpoint digest differs: $name"};return ([IO.File]::ReadAllText($p)|ConvertFrom-Json)}
function Get-SingleLine($r,[string]$label){if($r.Code -ne 0 -or @($r.Lines).Count -ne 1 -or [string]::IsNullOrWhiteSpace($r.Lines[0])){throw "Unexpected trusted discovery output: $label"};return $r.Lines[0].Trim()}
function Verify-NamedTests([string]$listing,[string]$regression,$TestManifest=$tests){
    $registered=@($TestManifest.tests).Count;$passed=@($TestManifest.tests|Where-Object {$_.outcome -ceq 'ok'}).Count;$ignored=@($TestManifest.tests|Where-Object {$_.outcome -ceq 'ignored'}).Count
    if($registered -ne ($passed+$ignored)){throw 'Unexpected test outcome in manifest.'}
    $expected=@{};foreach($t in $TestManifest.tests){if($expected.ContainsKey($t.name)){throw 'Duplicate test name'};$expected[$t.name]=$t.outcome}
    $l=@(Get-Content -LiteralPath $listing);$names=@($l|Where-Object {$_ -cmatch '^\S+: test$'}|ForEach-Object {$_.Substring(0,$_.Length-6)})
    if(@($l|Where-Object {$_ -ceq "$registered tests, 0 benchmarks"}).Count -ne 1 -or $names.Count -ne $registered -or @($names|Sort-Object -Unique).Count -ne $registered){throw 'Registered test inventory differs.'}
    foreach($n in $names){if(!$expected.ContainsKey($n)){throw "Unexpected registered test: $n"}}
    $r=@(Get-Content -LiteralPath $regression);$observed=@{}
    if(@($r|Where-Object {$_ -cmatch "^test result: ok\. $passed passed; 0 failed; $ignored ignored; 0 measured; 0 filtered out;"}).Count -ne 1){throw 'Ordinary regression summary differs.'}
    foreach($line in $r){$m=[regex]::Match($line,'^test (\S+) \.\.\. (ok|ignored)(?:,.*)?$');if($m.Success){$n=$m.Groups[1].Value;if($observed.ContainsKey($n)){throw 'Duplicate observed test.'};$observed[$n]=$m.Groups[2].Value}}
    if($observed.Count -ne $registered){throw 'Observed test inventory differs.'}
    foreach($n in $expected.Keys){if(!$observed.ContainsKey($n) -or $observed[$n] -cne $expected[$n]){throw "Test outcome differs: $n"}}
}
function Verify-Candidate {
    $map=@{};foreach($r in $parent.candidate_files){$map[$r.path]=$r};foreach($r in $overlay.overlay){$map[$r.path]=$r}
    $expected=@($map.Values|ForEach-Object {[pscustomobject]@{path=$_.path;bytes=$_.bytes;sha256=$_.sha256}})
    Assert-RecordEquality $expected @(Candidate-Records $candidate) 'Phase 11B candidate including generated schemas'
    if($expected.Count -ne 106){throw 'Candidate count differs.'}
    Write-Host 'phase11b_candidate_inventory_verified=106/106'
}
function Verify-PlanFiles($plan,[bool]$Before){
    if($plan.schema -ne 1 -or $plan.run_id -cne $nonce -or $plan.accepted_11a_sha256 -cne $accepted11AReport -or ($plan.operations -join ',') -cne ($operations -join ',')){throw 'Fixed operation plan differs.'}
    $map=@{};$sum=[long]0
    foreach($r in $plan.files){if($map.ContainsKey($r.path)){throw 'Duplicate plan file.'};$map[$r.path]=$r;$p=Plain-Relative $fixture $r.path;if((Get-Item -LiteralPath $p).Length -ne $r.bytes -or (Get-Sha $p) -cne $r.sha256){throw "Immutable plan file differs: $($r.path)"};$sum+=$r.bytes}
    if($map.Count -gt 2000 -or $sum -gt 4GB){throw 'Tool staging exceeds plan bound.'}
    $toolFiles=@(Candidate-Records (Join-Path $fixture 'tools')|ForEach-Object {[pscustomobject]@{path=('tools/'+$_.path);bytes=$_.bytes;sha256=$_.sha256}})
    Assert-RecordEquality @($plan.files|Where-Object {$_.path.StartsWith('tools/')}) $toolFiles 'Staged tool inventory'
    $fixed=@('workspace/Cargo.toml','workspace/Cargo.lock','workspace/src/lib.rs','protected/canary.txt','broker.exe')
    foreach($n in $fixed){if(!$map.ContainsKey($n)){throw "Missing fixed plan file: $n"}}
    if($map.Count -ne $toolFiles.Count+$fixed.Count){throw 'Unexpected plan file count.'}
    foreach($d in @('workspace','protected','scratch','audit')){Assert-Plain (Join-Path $fixture $d) $true}
    $protected=@(Candidate-Records (Join-Path $fixture 'protected'));if($protected.Count -ne 1 -or $protected[0].path -cne 'canary.txt'){throw 'Protected fixture inventory differs.'}
    if($Before){
        $a=Get-Item -LiteralPath $fixture;while($null -ne $a){foreach($n in @('config','config.toml')){if(Test-Path -LiteralPath (Join-Path $a.FullName ('.cargo\'+$n))){throw 'Unexpected ancestor Cargo config. Preserve evidence.'}};$a=$a.Parent}
        $workspace=@(Candidate-Records (Join-Path $fixture 'workspace')|ForEach-Object {[pscustomobject]@{path=('workspace/'+$_.path);bytes=$_.bytes;sha256=$_.sha256}})
        Assert-RecordEquality @($plan.files|Where-Object {$_.path.StartsWith('workspace/')}) $workspace 'Original fixture inventory'
        if(@(Get-ChildItem -LiteralPath (Join-Path $fixture 'audit') -Force).Count){throw 'Existing authorization or execution evidence; never replay.'}
        $scratch=@(Candidate-Records (Join-Path $fixture 'scratch'));if($scratch.Count -ne 1 -or $scratch[0].path -cne 'empty.gitconfig' -or $scratch[0].bytes -ne 0){throw 'Unexpected scratch input.'}
        $dirs=@(Get-ChildItem -LiteralPath (Join-Path $fixture 'scratch') -Directory -Force|Select-Object -ExpandProperty Name|Sort-Object)
        if(($dirs -join ',') -cne 'cargo,home,hooks,target,tmp'){throw 'Unexpected scratch directories.'}
    }
    Write-Host "phase11b_immutable_files_verified=$($map.Count)/$($map.Count)"
}
function Stage-Tools {
    $rustup=(Get-Command rustup.exe -CommandType Application -ErrorAction Stop|Select-Object -First 1).Source
    $gitShim=(Get-Command git.exe -CommandType Application -ErrorAction Stop|Select-Object -First 1).Source
    $c=Get-SingleLine (Invoke-Process $rustup 'which cargo' $candidate 'rustup-cargo' 30) 'cargo'
    $r=Get-SingleLine (Invoke-Process $rustup 'which rustc' $candidate 'rustup-rustc' 30) 'rustc'
    Assert-Plain $c $false;Assert-Plain $r $false
    $sysroot=Get-SingleLine (Invoke-Process $r '--print sysroot' $candidate 'rust-sysroot' 30) 'sysroot'
    Assert-Plain $sysroot $true;$bin=Join-Path $sysroot 'bin';Assert-Plain $bin $true
    if((Resolve-Path -LiteralPath $r).Path -ine (Resolve-Path -LiteralPath (Join-Path $bin 'rustc.exe')).Path -or (Resolve-Path -LiteralPath $c).Path -ine (Resolve-Path -LiteralPath (Join-Path $bin 'cargo.exe')).Path){throw 'Rustup toolchain binary identity differs.'}
    $v=Invoke-Process $r '-vV' $candidate 'rust-version' 30;Require-Line $v 'host: x86_64-pc-windows-msvc'
    $exec=Get-SingleLine (Invoke-Process $gitShim '--exec-path' $candidate 'git-exec-path' 30) 'Git exec path'
    $exec=(Resolve-Path -LiteralPath $exec).Path;Assert-Plain $exec $true
    $gitRuntime=Split-Path (Split-Path $exec -Parent) -Parent
    $gitRuntimeName=Split-Path $gitRuntime -Leaf
    if($gitRuntimeName -inotmatch '^(mingw64|ucrt64)$'){throw 'Expected installed x64 Git for Windows mingw64 or ucrt64 layout.'}
    $gitbin=Join-Path $gitRuntime 'bin';Assert-Plain $gitbin $true
    $tools=Join-Path $fixture 'tools';$rb=Join-Path $tools 'rust\bin';$gb=Join-Path $tools 'git\bin';$rl=Join-Path $tools 'rust\lib\rustlib\x86_64-pc-windows-msvc\lib'
    foreach($p in @($rb,$gb,$rl)){[void](New-Item -ItemType Directory -Path $p -Force);Assert-Plain $p $true}
    Copy-Pinned $c (Join-Path $rb 'cargo.exe');Copy-Pinned $r (Join-Path $rb 'rustc.exe')
    Copy-Pinned (Join-Path $gitbin 'git.exe') (Join-Path $gb 'git.exe')
    foreach($item in @(Get-ChildItem -LiteralPath $bin -File -Filter '*.dll'|Sort-Object Name)){Assert-RelativePath $item.Name;Copy-Pinned $item.FullName (Join-Path $rb $item.Name)}
    foreach($item in @(Get-ChildItem -LiteralPath $gitbin -File -Filter '*.dll'|Sort-Object Name)){Assert-RelativePath $item.Name;Copy-Pinned $item.FullName (Join-Path $gb $item.Name)}
    $lib=Join-Path $sysroot 'lib\rustlib\x86_64-pc-windows-msvc\lib';Assert-Plain $lib $true
    $libs=@(Get-ChildItem -LiteralPath $lib -File|Where-Object {$_.Extension -cin @('.rlib','.rmeta','.dll','.lib','.o')}|Sort-Object Name)
    if(@($libs|Where-Object {$_.Name -cmatch '^libstd-.*\.rlib$'}).Count -lt 1){throw 'Installed standard-library files missing.'}
    foreach($item in $libs){Assert-RelativePath $item.Name;Copy-Pinned $item.FullName (Join-Path $rl $item.Name)}
    $rec=@(Candidate-Records $tools);if($rec.Count -gt 1995 -or (($rec|Measure-Object -Property bytes -Sum).Sum -gt 4GB)){throw 'Tool inventory exceeds bound.'}
    Checkpoint 'tool-discovery' ([ordered]@{rustup=$rustup;cargo=$c;rustc=$r;git=(Join-Path $gitbin 'git.exe');rust_sysroot=$sysroot;file_count=$rec.Count;tool_bytes=($rec|Measure-Object -Property bytes -Sum).Sum;no_installed_tool_acls_modified=$true})
}
function Build-Broker {
    $vswhere=Join-Path ([Environment]::GetEnvironmentVariable('ProgramFiles(x86)')) 'Microsoft Visual Studio\Installer\vswhere.exe';Assert-Plain $vswhere $false
    $vs=Get-SingleLine (Invoke-Process $vswhere '-latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath' $stage 'vs-discovery' 30) 'Visual Studio'
    $vc=Join-Path $vs 'VC\Auxiliary\Build\vcvars64.bat';Assert-Plain $vc $false
    $build=Join-Path $stage 'native-build';New-PlainDirectory $build
    foreach($n in @('contained-broker.cpp','legacy-worker-probe.cpp')){Copy-Pinned (Plain-Relative $kit $n) (Join-Path $build $n)}
    $cmdText="@echo off`r`ncall "+(Quote $vc)+"`r`nif errorlevel 1 exit /b 1`r`ncl.exe /nologo /std:c++17 /O2 /MT /EHsc contained-broker.cpp Ole32.lib /Fe:broker.exe`r`nexit /b %errorlevel%`r`n"
    if($cmdText -match '[^\x00-\x7f]'){throw 'Non-ASCII trusted build path not supported by this bounded runner.'}
    Save-NewText (Join-Path $build 'build.cmd') $cmdText
    $cmd=Join-Path $env:SystemRoot 'System32\cmd.exe'
    $r=Invoke-Process $cmd '/d /c build.cmd' $build 'broker-build' 300
    if($r.Code -ne 0){throw 'Native broker compilation failed.'}
    Copy-Pinned (Join-Path $build 'broker.exe') (Join-Path $fixture 'broker.exe')
    $neg=Invoke-Process (Join-Path $fixture 'broker.exe') '--not-authorized' $stage 'broker-negative' 10
    if($neg.Code -ne 2){throw 'Broker accepted unsupported command.'}
}
function Copy-Audit {
    $from=Join-Path $fixture 'audit';if(!(Test-Path -LiteralPath $from)){return}
    $to=Join-Path $evidence 'broker-evidence';if(Test-Path -LiteralPath $to){throw 'Audit copy collision.'};New-PlainDirectory $to
    $records=@(Candidate-Records $from)
    if($records.Count -gt 40){throw 'Unexpected broker evidence inventory.'}
    foreach($r in $records){if($r.path -cnotmatch '^(?:[a-z0-9-]+(?:\.stdout|\.stderr)?\.log|cargo-artifact\.(?:json|rmeta)|security-11a-audit-v1/[0-9a-f]{32}-containment-workflow\.(intent|receipt)\.json)$' -or $r.bytes -gt 256KB){throw "Unexpected broker evidence: $($r.path)"};Copy-Pinned (Plain-Relative $from $r.path) (New-RelativeFilePath $to $r.path)}
    Assert-RecordEquality $records @(Candidate-Records $to) 'Copied broker evidence'
    Checkpoint 'broker-evidence-inventory' ([ordered]@{files=$records})
}
function Verify-CargoArtifact($OwnerResult) {
    $audit=Join-Path $fixture 'audit'
    $record=([IO.File]::ReadAllText((Plain-Relative $audit 'cargo-artifact.json'))|ConvertFrom-Json)
    if($record.schema -ne 1 -or $record.fresh -ne $false -or $record.bytes -le 0 -or $record.bytes -gt 256KB -or $record.sha256 -cnotmatch '^[0-9a-f]{64}$' -or $record.cargo_log_sha256 -cnotmatch '^[0-9a-f]{64}$' -or $record.target_relative_path -cnotmatch '^x86_64-pc-windows-msvc/debug/(?:[A-Za-z0-9_.+-]+/)*libphase11b_fixture(?:-[0-9a-f]{16})?\.rmeta$'){throw 'Compiler artifact record differs.'}
    $metadata=Plain-Relative $audit 'cargo-artifact.rmeta'
    $original=Plain-Relative (Join-Path $fixture 'scratch\target') $record.target_relative_path
    $log=Plain-Relative $audit 'cargo-check.log'
    if((Get-Item -LiteralPath $metadata).Length -ne $record.bytes -or (Get-Item -LiteralPath $original).Length -ne $record.bytes -or (Get-Sha $metadata) -cne $record.sha256 -or (Get-Sha $original) -cne $record.sha256 -or (Get-Sha $log) -cne $record.cargo_log_sha256){throw 'Compiler metadata/log hash mismatch.'}
    $messages=@(Get-Content -LiteralPath $log -Encoding UTF8|Where-Object {$_.TrimStart().StartsWith('{')}|ForEach-Object {$_|ConvertFrom-Json})
    $artifacts=@($messages|Where-Object {$_.reason -ceq 'compiler-artifact'});$finished=@($messages|Where-Object {$_.reason -ceq 'build-finished'})
    if($messages.Count -ne 2 -or $artifacts.Count -ne 1 -or $finished.Count -ne 1 -or $artifacts[0].fresh -ne $false -or $finished[0].success -ne $true -or @($artifacts[0].filenames).Count -ne 1){throw 'Cargo JSON readback differs.'}
    $reported=[string]$artifacts[0].filenames[0]
    if(![IO.Path]::IsPathRooted($reported) -or !($reported.Replace('\','/').EndsWith('/'+$record.target_relative_path,[StringComparison]::Ordinal))){throw 'Cargo reported artifact path differs.'}
    if(@($OwnerResult.Lines|Where-Object {$_ -ceq ('phase11b_cargo_artifact_sha256='+$record.sha256)}).Count -ne 1){throw 'Owner artifact digest differs.'}
    Checkpoint 'cargo-artifact-verified'  ([ordered]@{schema=1;target_relative_path=$record.target_relative_path;bytes=$record.bytes;sha256=$record.sha256;cargo_log_sha256=$record.cargo_log_sha256;fresh=$false;original_and_retained_verified=$true})
    Write-Host 'phase11b_cargo_artifact_independently_verified=1'
}
function Verify-Journal([string]$approval){
    $dir=Join-Path $fixture 'audit\security-11a-audit-v1';Assert-Plain $dir $true
    $i=Read-AuditEnvelope (Plain-Relative $dir ($nonce+'-containment-workflow.intent.json'))
    $r=Read-AuditEnvelope (Plain-Relative $dir ($nonce+'-containment-workflow.receipt.json'))
    if(@(Get-ChildItem -LiteralPath $dir -Force).Count -ne 2 -or $i.body.schema -ne 1 -or $i.body.call.action -cne 'containment_workflow' -or $i.body.call.run_id -cne $nonce -or $i.body.call.approval -cne $approval -or $i.body.call.generation -ne 0 -or $i.body.stop_generation -ne 0 -or $i.body.elapsed_ms -lt 0 -or $i.body.elapsed_ms -ge 900000 -or $r.body.schema -ne 1 -or $r.body.intent_sha256 -cne $i.sha256 -or $r.body.outcome -cne 'dispatch_returned'){throw '11A journal link differs.'}
    Checkpoint 'journal-verified' ([ordered]@{intent_sha256=$i.sha256;receipt_sha256=$r.sha256;approval=$approval;reopened=$true;replay_denied=$true})
}
# Verify both prior failed runs. Never reuse their authorization or claim a pass.
$retainedOverlay=([IO.File]::ReadAllText((Plain-Relative $kit 'retained-candidate-manifest.json'))|ConvertFrom-Json)
$retainedTests=([IO.File]::ReadAllText((Plain-Relative $kit 'retained-expected-tests.json'))|ConvertFrom-Json)
$previous2=([IO.File]::ReadAllText((Plain-Relative $kit 'previous-v2-failed-run.json'))|ConvertFrom-Json)
if($previous2.schema -ne 1 -or $previous2.run_id -cne 'e2b8a2b9046e4b688daae9b80dcf7089' -or @($previous2.evidence_files).Count -ne 80 -or @($retainedOverlay.overlay).Count -ne 4 -or @($retainedTests.tests).Count -ne 301){throw 'Unexpected v2 evidence manifest.'}
$previous=([IO.File]::ReadAllText((Plain-Relative $kit 'previous-failed-run.json'))|ConvertFrom-Json)
if($previous.schema -ne 1 -or $previous.run_id -cne '8a9d74f4287a4ccbb069f16f87e5ec2c' -or @($previous.evidence_files).Count -ne 77){throw 'Unexpected retained run manifest.'}
$previousDir=Join-Path $app ('phase11b-containment-lab\'+$previous.run_id)
$previousStage=Join-Path $temp ('D11B-'+$previous.run_id)
$previousCandidate=Join-Path $previousStage 'candidate'
$previousFixture=Join-Path $previousStage 'fixture'
function Verify-PreviousRun {
    Assert-RecordEquality $previous.evidence_files @(Candidate-Records $previousDir) 'Retained failed Phase 11B evidence'
    $failed=Read-Checkpoint (Join-Path $previousDir 'execution') 'phase11b-report'
    $prior=Read-Checkpoint $previousDir 'prepared'
    if($failed.status -cne 'PHASE_11B_FAILED_OR_INCONCLUSIVE' -or $failed.run_id -cne $previous.run_id -or $failed.plan_sha256 -cne $previous.plan_sha256 -or (Get-Sha (Plain-Relative $previousDir 'execution/phase11b-report.json')) -cne $previous.failed_report_sha256 -or (Get-Sha (Plain-Relative $previousDir 'prepared.json')) -cne $previous.prepared_sha256 -or $prior.runner_sha256 -cne $previous.runner_sha256 -or $prior.binary_sha256 -cne $previous.binary_sha256 -or $prior.registered -ne 301 -or $prior.ordinary_passed -ne 236 -or $prior.ignored -ne 65){throw 'Retained qualification identity differs.'}
    $map=@{};foreach($r in $parent.candidate_files){$map[$r.path]=$r};foreach($r in $retainedOverlay.overlay){$map[$r.path]=$r}
    $expected=@($map.Values|ForEach-Object {[pscustomobject]@{path=$_.path;bytes=$_.bytes;sha256=$_.sha256}})
    Assert-RecordEquality $expected @(Candidate-Records $previousCandidate) 'Retained 106-file candidate'
    $binary=Plain-Relative $previousStage $previous.binary_relative
    if((Get-Sha $binary) -cne $previous.binary_sha256){throw 'Retained test binary changed.'}
    $l=Plain-Relative $previousDir 'candidate-registration.stdout.log';$r=Plain-Relative $previousDir 'candidate-regression.stdout.log'
    if((Get-Sha $l) -cne $prior.registration_stdout_sha256 -or (Get-Sha $r) -cne $prior.regression_stdout_sha256){throw 'Retained named test logs changed.'}
    Verify-NamedTests $l $r $retainedTests
    $p=Plain-Relative $previousDir 'approved-plan-preview.json';if((Get-Sha $p) -cne $previous.plan_sha256){throw 'Retained plan changed.'}
    $plan=[IO.File]::ReadAllText($p)|ConvertFrom-Json
    if($plan.run_id -cne $previous.run_id -or ($plan.operations -join ',') -cne ($operations -join ',')){throw 'Retained plan scope differs.'}
    $toolRecords=@($plan.files|Where-Object {$_.path.StartsWith('tools/')})
    $actual=@(Candidate-Records (Join-Path $previousFixture 'tools')|ForEach-Object {[pscustomobject]@{path=('tools/'+$_.path);bytes=$_.bytes;sha256=$_.sha256}})
    Assert-RecordEquality $toolRecords $actual 'Retained immutable tool bytes'
    Write-Host 'phase11b_previous_failed_evidence_verified=77/77'
    Write-Host 'phase11b_retained_rust_candidate_verified=106/106'
    Write-Host 'phase11b_retained_regression_verified=236/236'
    $v2dir=Join-Path $app ('phase11b-containment-lab\'+$previous2.run_id)
    $v2stage=Join-Path $temp ('D11B-'+$previous2.run_id)
    Assert-RecordEquality $previous2.evidence_files @(Candidate-Records $v2dir) 'Retained failed v2 evidence'
    Assert-RecordEquality $expected @(Candidate-Records (Join-Path $v2stage 'candidate')) 'Retained v2 candidate'
    $v2failed=Read-Checkpoint (Join-Path $v2dir 'execution') 'phase11b-report'
    $v2prepared=Read-Checkpoint $v2dir 'prepared'
    if($v2failed.status -cne 'PHASE_11B_FAILED_OR_INCONCLUSIVE' -or $v2failed.run_id -cne $previous2.run_id -or $v2failed.plan_sha256 -cne $previous2.plan_sha256 -or $v2prepared.plan_sha256 -cne $previous2.plan_sha256 -or $v2prepared.binary_sha256 -cne $previous2.binary_sha256 -or $v2prepared.runner_sha256 -cne $previous2.runner_sha256 -or (Get-Sha (Plain-Relative $v2dir 'execution/phase11b-report.json')) -cne $previous2.failed_report_sha256 -or (Get-Sha (Plain-Relative $v2dir 'prepared.json')) -cne $previous2.prepared_sha256 -or (Get-Sha (Plain-Relative $v2stage $previous2.binary_relative)) -cne $previous2.binary_sha256){throw 'Retained v2 qualification identity differs.'}
    Write-Host 'phase11b_previous_v2_failed_evidence_verified=80/80'
}
function Stage-RetainedTools {
    $plan=([IO.File]::ReadAllText((Plain-Relative $previousDir 'approved-plan-preview.json'))|ConvertFrom-Json)
    foreach($r in @($plan.files|Where-Object {$_.path.StartsWith('tools/')})){
        $from=Plain-Relative $previousFixture $r.path
        if((Get-Sha $from) -cne $r.sha256 -or (Get-Item -LiteralPath $from).Length -ne $r.bytes){throw "Retained tool differs: $($r.path)"}
        Copy-Pinned $from (New-RelativeFilePath $fixture $r.path)
    }
    $records=@(Candidate-Records (Join-Path $fixture 'tools')|ForEach-Object {[pscustomobject]@{path=('tools/'+$_.path);bytes=$_.bytes;sha256=$_.sha256}})
    Assert-RecordEquality @($plan.files|Where-Object {$_.path.StartsWith('tools/')}) $records 'Fresh staged tool inventory'
    Checkpoint 'tool-discovery' ([ordered]@{source='pinned retained Phase 11B plan';previous_run=$previous.run_id;previous_plan_sha256=$previous.plan_sha256;file_count=$records.Count;tool_bytes=($records|Measure-Object -Property bytes -Sum).Sum;no_installed_tool_acls_modified=$true})
    # Read-only host capability checks, NOT contained Git qualification.
    $git=Plain-Relative $fixture 'tools/git/bin/git.exe'
    $version=Invoke-Process $git '--version' $candidate 'git-version' 30
    if($version.Code -ne 0 -or @($version.Lines|Where-Object {$_ -cmatch '^git version [0-9]'}).Count -ne 1){throw 'Cannot identify staged Git version.'}
    $help=Invoke-Process $git 'init -h' $candidate 'git-init-help' 30
    if($help.Code -notin @(0,129) -or ((@($help.Lines)+@($help.Errors)) -join "`n") -notmatch '--ref-(?:storage-)?format'){throw 'Staged Git does not advertise reference-format selection. No fallback.'}
}
$base=Join-Path $app 'phase11b-containment-lab';if(!(Test-Path -LiteralPath $base)){[void](New-Item -ItemType Directory -Path $base)};Assert-Plain $base $true
if($PSCmdlet.ParameterSetName -eq 'Prepare'){$nonce=[Guid]::NewGuid().ToString('N')}else{$nonce=$ExecuteRun;if($nonce -cnotmatch '^[0-9a-f]{32}$' -or ([Guid]::ParseExact($nonce,'N').ToString('N') -cne $nonce) -or $ApprovedPlanSha256 -cnotmatch '^[0-9a-f]{64}$'){throw 'Invalid run/approval.'}}
$stage=Join-Path $temp ('D11B-'+$nonce);$candidate=Join-Path $stage 'candidate';$target=Join-Path $stage 'target';$fixture=Join-Path $stage 'fixture';$runEvidence=Join-Path $base $nonce
if($PSCmdlet.ParameterSetName -eq 'Prepare'){
    if(Test-Path -LiteralPath $stage){throw 'Stage collision.'};New-PlainDirectory $runEvidence;$evidence=$runEvidence
}else{
    Assert-Plain $runEvidence $true;Assert-Plain $stage $true
    $evidence=Join-Path $runEvidence 'execution';New-PlainDirectory $evidence
}
Write-Host "phase11b_run_id=$nonce";Write-Host "phase11b_evidence=$evidence";Write-Host "phase11b_stage=$stage"
$report=[ordered]@{schema=1;candidate='phase11b-contained-owner-workflow-cargo-json-v3';previous_run=$previous.run_id;previous_failed_report_sha256=$previous.failed_report_sha256;previous_v2_run=$previous2.run_id;previous_v2_failed_report_sha256=$previous2.failed_report_sha256;retained_regression=$false;git_reference_format='reftable';run_id=$nonce;mode=$PSCmdlet.ParameterSetName;status='PHASE_11B_FAILED_OR_INCONCLUSIVE';accepted_11a_report_sha256=$accepted11AReport;runner_sha256=(Get-Sha $PSCommandPath);parents_before=$false;parents_after=$false;candidate_verified=$false;registered=0;ordinary_passed=0;ignored=0;plan_sha256=$null;test_executable_sha256=$null;broker_verified=$false;real_cargo_check_verified=$false;local_git_commit_verified=$false;bounded_loopback_verified=$false;production_execution_authorized=$false;cargo_test_execution_verified=$false;full_external_network_isolation_verified=$false;live_application_effects_exercised=$false;general_repository_execution_authorized=$false;error=$null}
try{
    Checkpoint 'initial' $report;Verify-Parents;Verify-PreviousRun;$report.parents_before=$true
    if($PSCmdlet.ParameterSetName -eq 'Prepare'){
        Review-10E '10e-before'
        New-PlainDirectory $stage;New-PlainDirectory $candidate;New-PlainDirectory $fixture
        foreach($r in $parent.candidate_files){Copy-Pinned (Plain-Relative $oldCandidate $r.path $true) (New-RelativeFilePath $candidate $r.path)}
        foreach($r in $overlay.overlay){$p=New-RelativeFilePath $candidate $r.path;if($null -eq $r.expected_base_sha256){if(Test-Path -LiteralPath $p){throw 'New overlay collision.'}}else{if((Get-Sha $p) -cne $r.expected_base_sha256){throw 'Overlay preimage mismatch.'};Remove-Item -LiteralPath $p};Copy-Pinned (Plain-Relative $kit ('overlay/'+$r.path)) $p}
        Verify-Candidate;$report.candidate_verified=$true
        foreach($d in @('workspace','workspace\src','protected','scratch','scratch\cargo','scratch\home','scratch\hooks','scratch\target','scratch\tmp','audit')){New-PlainDirectory (Join-Path $fixture $d)}
        foreach($p in @('Cargo.toml','Cargo.lock','src/lib.rs')){Copy-Pinned (Plain-Relative $kit ('fixture/'+$p)) (New-RelativeFilePath (Join-Path $fixture 'workspace') $p)}
        Copy-Pinned (Plain-Relative $kit 'fixture/canary.txt') (Join-Path $fixture 'protected\canary.txt');Save-NewText (Join-Path $fixture 'scratch\empty.gitconfig') ''
        # Build and run the trusted application regression candidate outside the sandbox.
        $cargo=(Get-Command cargo.exe -CommandType Application -ErrorAction Stop|Select-Object -First 1).Source
        $cargoArgs='test --locked --offline --manifest-path '+(Quote (Join-Path $candidate 'src-tauri\Cargo.toml'))+' --target-dir '+(Quote $target)+' --bin dakzo-foundation'
        $listing=Invoke-Process $cargo ($cargoArgs+' -- --list') $candidate 'candidate-registration' 3600;Require-Line $listing '305 tests, 0 benchmarks'
        $binary=Get-TestBinary $listing;$binaryHash=Get-Sha $binary;$report.test_executable_sha256=$binaryHash
        $reg=Invoke-Process $cargo ($cargoArgs+' -- --test-threads=1') $candidate 'candidate-regression' 3600
        if($reg.Code -ne 0 -or (Get-Sha (Get-TestBinary $reg)) -cne $binaryHash -or (Get-Sha $binary) -cne $binaryHash){throw 'Candidate regression failed or binary changed.'}
        Verify-NamedTests (Plain-Relative $evidence 'candidate-registration.stdout.log') (Plain-Relative $evidence 'candidate-regression.stdout.log');$report.registered=305;$report.ordinary_passed=240;$report.ignored=65
        Checkpoint 'regression-verified' ([ordered]@{registered=305;ordinary_passed=240;ignored=65;test_binary=$binary;test_binary_sha256=$binaryHash;all_named_outcomes_verified=$true})
        Verify-Candidate
        Stage-RetainedTools;Build-Broker
        $records=@(Candidate-Records (Join-Path $fixture 'tools')|ForEach-Object {[pscustomobject]@{path=('tools/'+$_.path);bytes=$_.bytes;sha256=$_.sha256}})
        foreach($rel in @('workspace/Cargo.toml','workspace/Cargo.lock','workspace/src/lib.rs','protected/canary.txt','broker.exe')){$p=Plain-Relative $fixture $rel;$records+=@([pscustomobject]@{path=$rel;bytes=(Get-Item -LiteralPath $p).Length;sha256=(Get-Sha $p)})}
        $plan=[ordered]@{schema=1;run_id=$nonce;accepted_11a_sha256=$accepted11AReport;operations=$operations;files=@($records|Sort-Object path)}
        $planFile=Join-Path $fixture 'plan.json';Save-NewText $planFile (ConvertTo-Json -InputObject $plan -Depth 10);$approval=Get-Sha $planFile
        Copy-Pinned $planFile (Join-Path $evidence 'approved-plan-preview.json')
        Verify-PlanFiles $plan $true;Verify-Candidate;Verify-Parents;Verify-PreviousRun;$report.parents_after=$true
        $report.plan_sha256=$approval
        Checkpoint 'prepared' ([ordered]@{schema=1;run_id=$nonce;plan_sha256=$approval;binary=$binary;binary_sha256=$binaryHash;candidate_files=106;registered=305;ordinary_passed=240;ignored=65;registration_stdout_sha256=(Get-Sha (Plain-Relative $evidence 'candidate-registration.stdout.log'));regression_stdout_sha256=(Get-Sha (Plain-Relative $evidence 'candidate-regression.stdout.log'));runner_sha256=(Get-Sha $PSCommandPath)})
        $report.status='PHASE_11B_PREPARED_PENDING_APPROVAL'
        Write-Host "phase11b_approval_sha256=$approval";Write-Host 'phase11b_git_reference_format=reftable';Write-Host 'phase11b_exact_operations:';foreach($op in $operations){Write-Host "  $op"}
    }else{
        $prepared=Read-Checkpoint $runEvidence 'prepared';$prior=Read-Checkpoint $runEvidence 'prepare-report'
        if($prior.status -cne 'PHASE_11B_PREPARED_PENDING_APPROVAL' -or $prior.previous_run -cne $previous.run_id -or $prior.git_reference_format -cne 'reftable' -or $prior.retained_regression -ne $false -or $prior.previous_v2_run -cne $previous2.run_id -or $prepared.run_id -cne $nonce -or $prepared.plan_sha256 -cne $ApprovedPlanSha256 -or $prior.plan_sha256 -cne $ApprovedPlanSha256 -or $prepared.runner_sha256 -cne (Get-Sha $PSCommandPath) -or $prepared.registered -ne 305 -or $prepared.ordinary_passed -ne 240 -or $prepared.ignored -ne 65){throw 'Prepared run or exact approval differs.'}
        $planFile=Plain-Relative $fixture 'plan.json';if((Get-Sha $planFile) -cne $ApprovedPlanSha256 -or (Get-Sha (Plain-Relative $runEvidence 'approved-plan-preview.json')) -cne $ApprovedPlanSha256){throw 'Plan digest differs.'}
        $plan=[IO.File]::ReadAllText($planFile)|ConvertFrom-Json
        Verify-PlanFiles $plan $true;Verify-Candidate;$report.candidate_verified=$true
        $binary=$prepared.binary;Assert-Plain $binary $false;$binaryHash=Get-Sha $binary
        if(!$binary.StartsWith((Resolve-Path -LiteralPath $target).Path+'\',[StringComparison]::OrdinalIgnoreCase) -or $binaryHash -cne $prepared.binary_sha256 -or $binaryHash -cne $prior.test_executable_sha256){throw 'Prepared test executable differs.'}
        $listPath=Plain-Relative $runEvidence 'candidate-registration.stdout.log';$regPath=Plain-Relative $runEvidence 'candidate-regression.stdout.log'
        if((Get-Sha $listPath) -cne $prepared.registration_stdout_sha256 -or (Get-Sha $regPath) -cne $prepared.regression_stdout_sha256){throw 'Retained test logs differ.'}
        Verify-NamedTests $listPath $regPath;$report.registered=305;$report.ordinary_passed=240;$report.ignored=65;$report.test_executable_sha256=$binaryHash;$report.plan_sha256=$ApprovedPlanSha256
        Checkpoint 'execution-intent' ([ordered]@{run_id=$nonce;approved_plan_sha256=$ApprovedPlanSha256;test_binary_sha256=$binaryHash;no_general_dispatch=$true})
        $env:DAKZO_11B_RUN=$nonce;$env:DAKZO_11B_PLAN_SHA256=$ApprovedPlanSha256
        try{$owner=Invoke-Process $binary 'security11b::tests::owner_contained_coding_workflow --ignored --exact --nocapture --test-threads=1' (Join-Path $candidate 'src-tauri') 'owner-workflow' 660}finally{Remove-Item Env:DAKZO_11B_RUN,Env:DAKZO_11B_PLAN_SHA256 -ErrorAction SilentlyContinue}
        if($owner.Code -ne 0 -or @($owner.Lines|Where-Object {$_ -cmatch '^test result: ok\. 1 passed; 0 failed; 0 ignored; 0 measured; 304 filtered out;'}).Count -ne 1){throw 'Contained owner workflow failed or inconclusive.'}
        foreach($m in @('phase11b_11a_intent_reserved=1','phase11b_11a_restart_replay_denied=1','phase11b_immutable_plan_files_verified=1','phase11b_real_cargo_and_git_readback_verified=1','phase11b_owner_workflow_verified=1','phase11b_git_ref_format_verified=1','phase11b_native_pass=1','phase11b_cargo_artifact_verified=1')){if(@($owner.Lines|Where-Object {$_ -ceq $m -or $_ -ceq ('test security11b::tests::owner_contained_coding_workflow ... '+$m)}).Count -ne 1){throw "Missing exact owner marker: $m"}}
        Verify-CargoArtifact $owner;Verify-Journal $ApprovedPlanSha256;$report.broker_verified=$true;$report.real_cargo_check_verified=$true;$report.local_git_commit_verified=$true;$report.bounded_loopback_verified=$true
        Verify-PlanFiles $plan $false;Verify-Candidate;if((Get-Sha $binary) -cne $binaryHash){throw 'Test executable changed.'}
        Review-10E '10e-after';Verify-Parents;Verify-PreviousRun;Verify-PlanFiles $plan $false;Verify-Candidate;$report.parents_after=$true
        $report.status='PHASE_11B_BOUNDED_CONTAINED_WORKFLOW_PASSED_PENDING_REVIEW'
    }
}catch{$report.error=$_.Exception.Message;Write-Warning ("Phase 11B stopped: "+$report.error);Write-Warning $_.InvocationInfo.PositionMessage}
if($PSCmdlet.ParameterSetName -eq 'Execute'){
    try{Copy-Audit}catch{$report.status='PHASE_11B_FAILED_OR_INCONCLUSIVE';$report.error='Evidence copy failed: '+$_.Exception.Message;Write-Warning $report.error}
    Checkpoint 'phase11b-report' $report
    $share=Join-Path (Join-Path $env:USERPROFILE 'Downloads') ('DAKZO-Phase11B-evidence-'+$nonce+'.zip')
}else{
    Checkpoint 'prepare-report' $report
    $share=Join-Path (Join-Path $env:USERPROFILE 'Downloads') ('DAKZO-Phase11B-preparation-evidence-'+$nonce+'.zip')
}
try{if(Test-Path -LiteralPath $share){throw 'ZIP collision.'};Add-Type -AssemblyName System.IO.Compression.FileSystem;[IO.Compression.ZipFile]::CreateFromDirectory($runEvidence,$share,[IO.Compression.CompressionLevel]::Optimal,$false);Write-Host "phase11b_share_zip=$share";Write-Host "phase11b_share_zip_sha256=$(Get-Sha $share)"}catch{Write-Warning ('Evidence ZIP creation failed; preserve evidence directory: '+$_.Exception.Message)}
Write-Host "Status: $($report.status)"
if($report.status -ceq 'PHASE_11B_FAILED_OR_INCONCLUSIVE'){throw 'Phase 11B stopped. Preserve run and evidence; do not rerun automatically.'}
