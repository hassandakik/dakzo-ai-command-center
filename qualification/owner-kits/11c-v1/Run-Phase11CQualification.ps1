# Phase 11C: bounded local recovery qualification. Windows PowerShell 5.1.
[CmdletBinding()]
param([Parameter(Mandatory=$true)][switch]$QualifyConfirmed)
Set-StrictMode -Version Latest
$ErrorActionPreference='Stop'
if(!$QualifyConfirmed){throw 'Explicit confirmation of fixed disposable crash tests required.'}
if($env:OS -cne 'Windows_NT'){throw 'Windows qualification required.'}
$identity=[Security.Principal.WindowsIdentity]::GetCurrent()
$principal=New-Object Security.Principal.WindowsPrincipal($identity)
if($principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)){throw 'Use ordinary non-elevated PowerShell.'}
if(Get-Process -Name 'dakzo-foundation','dakzo_foundation*','dakzo_phase10d','broker' -ErrorAction SilentlyContinue){throw 'Close DAKZO and any previous qualification. Do not overlap runs.'}
if(@(Get-ChildItem Env: | Where-Object {$_.Name -match '^(GIT_|DAKZO_|RUSTC$|RUSTC_WRAPPER$|RUSTC_WORKSPACE_WRAPPER$|RUSTFLAGS$|CARGO_ENCODED_RUSTFLAGS$|CARGO_BUILD_RUSTC$|CARGO_TARGET_DIR$)'}).Count){throw 'Inherited execution overrides detected; use fresh ordinary PowerShell.'}
$kit=(Resolve-Path -LiteralPath $PSScriptRoot).Path
$acceptedRun='1264cb6b32c54e919a95c91128be15a9'
$acceptedReport='bf8c1a029c56ee8d2a811263df31a701522b53eb62ca72c84e4a6f637bcaa08a'
$acceptedZipHash='c9878041661ecd9d1e54dc6685c3f26aaffd50bc2f4e891735e7c8fcad701df0'
$cases=@('prepared','sent','uncommitted','recovery-transaction','intent-only','partial-intent','partial-receipt','completed-receipt')

$pins=[ordered]@{
    'accepted-10f-evidence.json'='91b13176e399864ee9425ab26348a1ee1b48e7dd9eb1c6123c235283f02b3783'
    'accepted-11a-parent.json'='855b6e8c67defc0f5a520e2033698a8ee7a362c1986da0299315acb8347fda31'
    'accepted-11b-evidence.json'='7ad93a15c4a243394e172ba71d7aee851f8941a76ff72f9f9b3ff01d9230dcdc'
    'accepted-11b-review.json'='54cc0f95bb0a9e25ecc6b90d9838c9268564cd6ebab88f83de5aeeef636983da'
    'accepted-11b-source.json'='80a914230b1f752016ab16c49efd415d6e2a1e54a76512a020f5a406820789e0'
    'accepted-source-manifest.json'='ff26bccb6e35900dbaa3e16de62d9f0691b3bf99e224e72f746384e24a855eeb'
    'candidate-manifest.json'='18959c7b7005c0128e60059d0afcf23500c40254e0255a285dfb302b3f1aaca5'
    'expected-tests.json'='6f20846ff553cc80e87a83972467d005c28fe14dd156ddd193bc2602ed5cbe1a'
    'overlay/src-tauri/src/supervisor.rs'='027a07d93e4d13c93a0e24598dc7ee3abaae6f60e0b5717a388470a3c47fab4c'
    'previous-failed-run.json'='6d8617a56832328c242710f5e95c1b81f0cf322593f11648a7af06755f042326'
    'previous-v2-failed-run.json'='1fc25b85d7887c12996d22b852210e8e3a6da08cb9a98751e1ae7d61e1aa9e43'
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
    Write-Host "phase11c_checkpoint=$Name,$h"
}
function Quote([string]$s){if($s -match '["\r\n]' -or $s.EndsWith('\')){throw 'Unsupported trusted path.'};return ('"'+$s+'"')}
function Invoke-Process([string]$Exe,[string]$Arguments,[string]$Directory,[string]$Name,[int]$Seconds){
    Assert-Plain $Exe $false;Assert-Plain $Directory $true
    $stdout=Join-Path $evidence ($Name+'.stdout.log');$stderr=Join-Path $evidence ($Name+'.stderr.log')
    if((Test-Path -LiteralPath $stdout) -or (Test-Path -LiteralPath $stderr)){throw 'Log collision.'}
    Write-Host "phase11c_start=$Name"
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
    Write-Host "phase11c_exit=$Name,$code"
    Checkpoint ($Name+'-exit') ([ordered]@{code=$code;stdout_sha256=(Get-Sha $stdout);stderr_sha256=(Get-Sha $stderr)})
    return [pscustomobject]@{Code=$code;Lines=$out;Errors=$err}
}
function Require-Line($Result,[string]$Line){if($Result.Code -ne 0 -or @($Result.Lines|Where-Object {$_ -ceq $Line}).Count -ne 1){throw "Expected exact success marker: $Line"}}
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

Assert-Kit
$local=[Environment]::GetFolderPath([Environment+SpecialFolder]::LocalApplicationData)
if((Resolve-Path -LiteralPath $local).Path -ine (Resolve-Path -LiteralPath $env:LOCALAPPDATA).Path){throw 'LocalAppData mismatch.'}
$app=Join-Path $local 'com.dakzo.foundationpreview';Assert-Plain $app $true
$temp=(Resolve-Path -LiteralPath $env:TEMP).Path;Assert-Plain $temp $true
$downloads=Join-Path $env:USERPROFILE 'Downloads';Assert-Plain $downloads $true
$oldStage=Join-Path $temp ('D11B-'+$acceptedRun);Assert-Plain $oldStage $true
$oldCandidate=Join-Path $oldStage 'candidate';Assert-Plain $oldCandidate $true
$oldEvidence=Join-Path $app ('phase11b-containment-lab\'+$acceptedRun);Assert-Plain $oldEvidence $true
$oldZip=Join-Path $downloads ('DAKZO-Phase11B-evidence-'+$acceptedRun+'.zip');Assert-Plain $oldZip $false
$oldSource=[IO.File]::ReadAllText((Plain-Relative $kit 'accepted-11b-source.json'))|ConvertFrom-Json
$oldInventory=[IO.File]::ReadAllText((Plain-Relative $kit 'accepted-11b-evidence.json'))|ConvertFrom-Json
$review=[IO.File]::ReadAllText((Plain-Relative $kit 'accepted-11b-review.json'))|ConvertFrom-Json
$newSource=[IO.File]::ReadAllText((Plain-Relative $kit 'candidate-manifest.json'))|ConvertFrom-Json
$tests=[IO.File]::ReadAllText((Plain-Relative $kit 'expected-tests.json'))|ConvertFrom-Json
$parent=[IO.File]::ReadAllText((Plain-Relative $kit 'accepted-11a-parent.json'))|ConvertFrom-Json
$source=[IO.File]::ReadAllText((Plain-Relative $kit 'accepted-source-manifest.json'))|ConvertFrom-Json
$tenf=[IO.File]::ReadAllText((Plain-Relative $kit 'accepted-10f-evidence.json'))|ConvertFrom-Json
$repo=(Resolve-Path -LiteralPath (Join-Path $env:USERPROFILE 'Documents\Codex\2026-11-26\task\phase10-worktree')).Path
$old11aCandidate=Join-Path $temp ('D11A-'+$parent.original_run+'\src')
$old11aOriginal=Join-Path $app ('phase11a-security-lab\'+$parent.original_run)
$old11aRecovery=Join-Path $app ('phase11a-recovery-lab\'+$parent.recovery_run)
$tenfDir=Join-Path $app ('phase10f-security-lab\'+$tenf.run_id)
if($review.run_id -cne $acceptedRun -or $review.qualification_report_sha256 -cne $acceptedReport -or $review.evidence_zip_sha256 -cne $acceptedZipHash -or $review.status -cne 'PHASE_11B_BOUNDED_CONTAINED_WORKFLOW_ACCEPTED_OFFLINE_REVIEW' -or @($oldSource.files).Count -ne 106 -or @($oldInventory.files).Count -ne 86 -or @($newSource.files).Count -ne 106 -or @($tests.tests).Count -ne 312 -or @($newSource.overlay).Count -ne 1){throw 'Pinned parent or candidate schema differs.'}
function Verify-Parent {
    if((Get-Sha $oldZip) -cne $acceptedZipHash){throw 'Accepted Phase 11B ZIP differs.'}
    Assert-RecordEquality $oldSource.files @(Candidate-Records $oldCandidate) 'Accepted 11B candidate'
    Assert-RecordEquality $oldInventory.files @(Candidate-Records $oldEvidence) 'Accepted 11B evidence'
    if((Get-Sha (Plain-Relative $oldEvidence 'execution/phase11b-report.json')) -cne $acceptedReport){throw 'Accepted Phase 11B report differs.'}
    Assert-RecordEquality $parent.candidate_files @(Candidate-Records $old11aCandidate) 'Accepted 11A candidate'
    Assert-RecordEquality $parent.recovery_evidence @(Candidate-Records $old11aRecovery) 'Accepted 11A recovery evidence'
    Assert-RecordEquality $parent.original_evidence @(Candidate-Records $old11aOriginal) 'Accepted 11A original evidence'
    foreach($r in $source.source_files){$p=Plain-Relative $repo $r.path;if((Get-Item -LiteralPath $p).Length -ne $r.bytes -or (Get-Sha $p) -cne $r.sha256){throw "Accepted 10E source differs: $($r.path)"}}
    foreach($r in $tenf.log_inventory){$p=Plain-Relative $tenfDir $r.name;if((Get-Item -LiteralPath $p).Length -ne $r.bytes -or (Get-Sha $p) -cne $r.sha256){throw "Accepted 10F log differs: $($r.name)"}}
    foreach($name in @('previous-failed-run.json','previous-v2-failed-run.json')){
        $prior=[IO.File]::ReadAllText((Plain-Relative $kit $name))|ConvertFrom-Json
        $priorDir=Join-Path $app ('phase11b-containment-lab\'+$prior.run_id)
        Assert-RecordEquality $prior.evidence_files @(Candidate-Records $priorDir) 'Preserved failed 11B run'
        if((Get-Sha (Plain-Relative $priorDir 'execution/phase11b-report.json')) -cne $prior.failed_report_sha256){throw 'Previous failed report differs.'}
    }
    $tenEReport=Plain-Relative $app 'phase10e-supervised-lab/a8e9ccaba0424cdd8535cb86f43f39f4/workflow-final.json'
    if((Get-Sha $tenEReport) -cne 'd938196108e6428ebf5d563eed6a7b3583e8e9b1abd7399acc424a7ad5453152'){throw 'Accepted 10E report differs.'}
    Write-Host 'phase11c_previous_failed_evidence_verified=157/157'
    Write-Host 'phase11c_parent_11b_candidate_verified=106/106'
    Write-Host 'phase11c_parent_11b_evidence_verified=86/86'
    Write-Host 'phase11c_earlier_parent_inventories_verified=1'
}
function Verify-Candidate {Assert-RecordEquality $newSource.files @(Candidate-Records $candidate) 'Phase 11C candidate';Write-Host 'phase11c_candidate_verified=106/106'}
function Verify-Cases {
    $lab=Join-Path $stage 'lab';Assert-Plain $lab $true
    $actual=@(Get-ChildItem -LiteralPath $lab -Force|Select-Object -ExpandProperty Name|Sort-Object)
    if(($actual -join ',') -cne (($cases|Sort-Object) -join ',')){throw 'Recovery scenario inventory differs.'}
    foreach($case in $cases){
        $root=Plain-Relative $lab ($case+'/result.json');$result=[IO.File]::ReadAllText($root)|ConvertFrom-Json
        if($result.schema -ne 1 -or $result.run_id -cne $nonce -or $result.case -cne $case -or $result.child_pid -le 0 -or $null -eq $result.child_exit_code -or $result.child_exit_code -eq 0 -or !$result.child_terminated -or !$result.lock_excluded_while_alive -or !$result.lock_reacquired_after_exit -or !$result.second_recovery_generation_unchanged -or !$result.stop_latched -or $result.dispatch_allowed -or !$result.duplicate_submission_same_id -or $result.db_integrity -cne 'ok' -or !$result.workspace_quarantined -or $result.production_effects){throw "Recovery receipt differs: $case"}
        $expectedBefore=switch($case){'prepared'{'PREPARED'} 'sent'{'SENT'} 'recovery-transaction'{'SENT'} default{$null}}
        if($null -eq $expectedBefore){if($null -ne $result.operation_before -or $null -ne $result.operation_after -or $result.startup_events -ne 0){throw "Unexpected recovered operation: $case"}}
        elseif($result.operation_before -cne $expectedBefore -or $result.operation_after -cne 'UNKNOWN' -or $result.startup_events -ne 1){throw "Incorrect recovered state: $case"}
        $journalState=if($case -ceq 'completed-receipt'){'complete-pair-replay-denied'}elseif($case -cin @('intent-only','partial-intent','partial-receipt')){'incomplete-fail-closed'}else{'not-applicable'}
        if($result.journal_state -cne $journalState -or $result.replay_denied -ne ($journalState -cne 'not-applicable')){throw "Journal recovery result differs: $case"}
        $caseDir=Join-Path $lab $case;Assert-Plain $caseDir $true
        if(Test-Path -LiteralPath (Join-Path $caseDir 'workspace')){throw "Workspace still active: $case"}
        if([IO.File]::ReadAllText((Plain-Relative $caseDir 'quarantined-workspace/owner.marker')) -cne $case -or [IO.File]::ReadAllText((Plain-Relative $caseDir 'quarantined-workspace/partial.tmp')) -cne "incomplete synthetic output`n"){throw "Quarantined workspace differs: $case"}
        if([IO.File]::ReadAllText((Plain-Relative $caseDir 'ready')) -cne [string]$result.child_pid){throw "Child synchronization record differs: $case"}
        foreach($n in @('fixture.sqlite','controller-lock.sqlite','blocked-id.txt','child.stdout.log','child.stderr.log')){$null=Plain-Relative $caseDir $n}
        $db=Plain-Relative $caseDir 'fixture.sqlite';if((Get-Item -LiteralPath $db).Length -lt 512){throw "Missing database bytes: $case"}

        if($journalState -cne 'not-applicable'){
            $audit=Join-Path $caseDir 'audit';Assert-Plain $audit $true;$journal=Join-Path $audit 'security-11a-audit-v1';Assert-Plain $journal $true
            $id='33333333444445558888999999999999-patch-apply';$intent=Plain-Relative $journal ($id+'.intent.json')
            $count=@(Get-ChildItem -LiteralPath $journal -Force).Count
            if($case -ceq 'partial-intent'){
                if($count -ne 1 -or [IO.File]::ReadAllText($intent) -cne '{"body":'){throw 'Partial intent bytes changed.'}
            }else{
                $i=Read-AuditEnvelope $intent
                if($i.body.schema -ne 1 -or $i.body.call.run_id -cne '33333333444445558888999999999999' -or $i.body.call.action -cne 'patch_apply' -or $i.body.call.generation -ne 0 -or $i.body.stop_generation -ne 0 -or $i.body.call.approval -cne ('a'*64)){throw 'Intent scope differs.'}
                if($case -ceq 'intent-only'){if($count -ne 1){throw 'Unexpected receipt for interrupted intent.'}}
                else{
                    $receipt=Plain-Relative $journal ($id+'.receipt.json');if($count -ne 2){throw 'Unexpected journal inventory.'}
                    if($case -ceq 'partial-receipt'){if([IO.File]::ReadAllText($receipt) -cne '{"body":'){throw 'Partial receipt bytes changed.'}}
                    else{$r=Read-AuditEnvelope $receipt;if($r.body.schema -ne 1 -or $r.body.intent_sha256 -cne $i.sha256 -or $r.body.outcome -cne 'dispatch_returned'){throw 'Completed receipt link differs.'}}
                }
            }
        }elseif(Test-Path -LiteralPath (Join-Path $caseDir 'audit')){throw 'Unexpected journal in database-only fixture.'}

    }
    Write-Host 'phase11c_crash_receipts_verified=8/8'
}
function Copy-Lab {
    $lab=Join-Path $stage 'lab';if(!(Test-Path -LiteralPath $lab)){return}
    $dest=Join-Path $evidence 'recovery-fixtures';New-PlainDirectory $dest
    $records=@(Candidate-Records $lab);if($records.Count -gt 200 -or ($records|Measure-Object bytes -Sum).Sum -gt 64MB){throw 'Recovery evidence exceeds bounded share.'}
    foreach($r in $records){Copy-Pinned (Plain-Relative $lab $r.path) (New-RelativeFilePath $dest $r.path)}
    Assert-RecordEquality $records @(Candidate-Records $dest) 'Recovery evidence copy'
    Checkpoint 'fixture-inventory' ([ordered]@{schema=1;run_id=$nonce;files=$records})
}
$nonce=[Guid]::NewGuid().ToString('N')
$base=Join-Path $app 'phase11c-recovery-lab';if(!(Test-Path -LiteralPath $base)){New-PlainDirectory $base};Assert-Plain $base $true
$stage=Join-Path $temp ('D11C-'+$nonce);$evidence=Join-Path $base $nonce
New-PlainDirectory $stage;New-PlainDirectory $evidence
$candidate=Join-Path $stage 'candidate';$target=Join-Path $stage 'target';New-PlainDirectory $candidate;New-PlainDirectory $target
$report=[ordered]@{schema=1;candidate='phase11c-bounded-crash-recovery-v1';run_id=$nonce;status='PHASE_11C_FAILED_OR_INCONCLUSIVE';accepted_11b_report_sha256=$acceptedReport;accepted_11b_review_sha256=(Get-Sha (Plain-Relative $kit 'accepted-11b-review.json'));accepted_11b_evidence_zip_sha256=$acceptedZipHash;runner_sha256=(Get-Sha $PSCommandPath);parents_before=$false;parents_after=$false;candidate_verified=$false;registered=0;ordinary_passed=0;ignored=0;owner_test_passed=$false;crash_cases_verified=0;test_executable_sha256=$null;plan_sha256=$null;production_effects_authorized=$false;arbitrary_workspace_cleanup_qualified=$false;orphan_descendant_termination_qualified=$false;power_loss_qualified=$false;error=$null}
Write-Host "phase11c_run_id=$nonce";Write-Host "phase11c_stage=$stage";Write-Host "phase11c_evidence=$evidence"
Checkpoint 'initial' $report
try {
    Verify-Parent;$report.parents_before=$true
    foreach($r in $oldSource.files){
        $dest=New-RelativeFilePath $candidate $r.path
        if($r.path -ceq 'src-tauri/src/supervisor.rs'){
            if($r.sha256 -cne $newSource.overlay[0].expected_base_sha256){throw 'Supervisor preimage differs.'}
            Copy-Pinned (Plain-Relative $kit ('overlay/'+$r.path)) $dest
        }else{Copy-Pinned (Plain-Relative $oldCandidate $r.path) $dest}
    }
    Verify-Candidate
    foreach($n in @('candidate-manifest.json','expected-tests.json','accepted-11b-review.json')){Copy-Pinned (Plain-Relative $kit $n) (Join-Path $evidence $n)}
    $cargo=(Get-Command cargo.exe -CommandType Application -ErrorAction Stop|Select-Object -First 1).Source
    # Trust the installed development tools only for compiling pinned source.
    # Check for unexpected ancestor config to avoid hidden build overrides.
    $a=Get-Item -LiteralPath $candidate;while($null -ne $a){foreach($n in @('config','config.toml')){if(Test-Path -LiteralPath (Join-Path $a.FullName ('.cargo\'+$n))){throw 'Unexpected ancestor Cargo config. Preserve evidence.'}};$a=$a.Parent}
    $argsBase='test --locked --offline --manifest-path '+(Quote (Join-Path $candidate 'src-tauri\Cargo.toml'))+' --target-dir '+(Quote $target)+' --bin dakzo-foundation'
    $listing=Invoke-Process $cargo ($argsBase+' -- --list') $candidate 'candidate-registration' 3600;Require-Line $listing '312 tests, 0 benchmarks'
    $binary=Get-TestBinary $listing;$binaryHash=Get-Sha $binary;$report.test_executable_sha256=$binaryHash
    $reg=Invoke-Process $cargo ($argsBase+' -- --test-threads=1') $candidate 'candidate-regression' 3600
    if($reg.Code -ne 0 -or (Get-Sha (Get-TestBinary $reg)) -cne $binaryHash -or (Get-Sha $binary) -cne $binaryHash){throw 'Candidate regression failed or binary changed.'}
    Verify-NamedTests (Plain-Relative $evidence 'candidate-registration.stdout.log') (Plain-Relative $evidence 'candidate-regression.stdout.log');$report.registered=312;$report.ordinary_passed=245;$report.ignored=67
    Checkpoint 'regression-verified' ([ordered]@{registered=312;ordinary_passed=245;ignored=67;test_executable_sha256=$binaryHash;all_named_outcomes_verified=$true})
    Verify-Candidate;Verify-Parent
    $plan=[ordered]@{schema=1;run_id=$nonce;scope='fixed-disposable-recovery-tests-only';parent_report_sha256=$acceptedReport;cases=$cases;test_executable_sha256=$binaryHash;owner_confirmed=$true}
    $planFile=Join-Path $stage 'owner-plan.json';Save-NewText $planFile (ConvertTo-Json -InputObject $plan -Depth 5);$planHash=Get-Sha $planFile;$report.plan_sha256=$planHash
    Copy-Pinned $planFile (Join-Path $evidence 'owner-plan.json')
    Checkpoint 'execution-intent' ([ordered]@{run_id=$nonce;plan_sha256=$planHash;test_executable_sha256=$binaryHash;no_general_dispatch=$true})
    $env:DAKZO_11C_RUN=$nonce;$env:DAKZO_11C_PLAN_SHA256=$planHash
    try{$owner=Invoke-Process $binary 'supervisor::tests::recovery11c_owner_crash_matrix --ignored --exact --nocapture --test-threads=1' (Join-Path $candidate 'src-tauri') 'owner-crash-matrix' 660}
    finally{Remove-Item Env:DAKZO_11C_RUN,Env:DAKZO_11C_PLAN_SHA256 -ErrorAction SilentlyContinue}
    if($owner.Code -ne 0 -or @($owner.Lines|Where-Object {$_ -cmatch '^test result: ok\. 1 passed; 0 failed; 0 ignored; 0 measured; 311 filtered out;'}).Count -ne 1){throw 'Owner crash matrix failed or inconclusive.'}
    foreach($case in $cases){$marker="phase11c_case=$case,pass=1";if(@($owner.Lines|Where-Object {$_ -ceq $marker -or $_ -ceq ('test supervisor::tests::recovery11c_owner_crash_matrix ... '+$marker)}).Count -ne 1){throw "Missing exact recovery marker: $case"}}
    Require-Line $owner 'phase11c_owner_crash_matrix_verified=1';Verify-Cases;$report.owner_test_passed=$true;$report.crash_cases_verified=8
    if((Get-Sha $binary) -cne $binaryHash -or (Get-Sha $planFile) -cne $planHash){throw 'Test executable or plan changed.'}
    Verify-Candidate;Verify-Parent;$report.parents_after=$true;$report.candidate_verified=$true
    $report.status='PHASE_11C_BOUNDED_RECOVERY_PASSED_PENDING_REVIEW'
}catch{$report.error=$_.Exception.Message;Write-Warning ("Phase 11C stopped: "+$report.error);Write-Warning $_.InvocationInfo.PositionMessage}
try{Copy-Lab}catch{$report.status='PHASE_11C_FAILED_OR_INCONCLUSIVE';$report.error='Evidence copy failed: '+$_.Exception.Message;Write-Warning $report.error}
Checkpoint 'phase11c-report' $report
$share=Join-Path $downloads ('DAKZO-Phase11C-evidence-'+$nonce+'.zip')
try{if(Test-Path -LiteralPath $share){throw 'ZIP collision.'};Add-Type -AssemblyName System.IO.Compression.FileSystem;[IO.Compression.ZipFile]::CreateFromDirectory($evidence,$share,[IO.Compression.CompressionLevel]::Optimal,$false);Write-Host "phase11c_share_zip=$share";Write-Host "phase11c_share_zip_sha256=$(Get-Sha $share)"}catch{Write-Warning ('Evidence ZIP creation failed; preserve evidence directory: '+$_.Exception.Message);throw}
Write-Host "Status: $($report.status)"
if($report.status -ceq 'PHASE_11C_FAILED_OR_INCONCLUSIVE'){throw 'Phase 11C stopped. Preserve run and evidence. Do not rerun automatically.'}
