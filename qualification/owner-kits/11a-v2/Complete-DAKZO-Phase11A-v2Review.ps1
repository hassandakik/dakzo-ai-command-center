# Phase 11A v2 recovery: separate record, no candidate build or test replay.
[CmdletBinding()]
param([Parameter(Mandatory=$true)][switch]$RecoveryConfirmed)
Set-StrictMode -Version Latest
$ErrorActionPreference='Stop'
if(!$RecoveryConfirmed){throw 'Explicit owner confirmation required.'}
if($env:OS -cne 'Windows_NT'){throw 'Windows qualification required.'}
$identity=[Security.Principal.WindowsIdentity]::GetCurrent()
$principal=New-Object Security.Principal.WindowsPrincipal($identity)
if($principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)){throw 'Use ordinary, non-elevated PowerShell.'}
if(Get-Process -Name 'dakzo-foundation','dakzo_phase10d' -ErrorAction SilentlyContinue){throw 'Close DAKZO and its development session.'}
if(@(Get-ChildItem Env: | Where-Object {$_.Name -match '^(GIT_|DAKZO_|RUSTC$|RUSTC_WRAPPER$|RUSTC_WORKSPACE_WRAPPER$|RUSTFLAGS$|CARGO_ENCODED_RUSTFLAGS$|CARGO_BUILD_RUSTC$)'}).Count){throw 'Inherited execution overrides detected; use a fresh ordinary PowerShell.'}
$kit=(Resolve-Path -LiteralPath (Join-Path $env:USERPROFILE 'Downloads\DAKZO-Phase11A-Owner-v2')).Path
$repo=(Resolve-Path -LiteralPath (Join-Path $env:USERPROFILE 'Documents\Codex\2026-11-26\task\phase10-worktree')).Path
if($kit -ieq $repo -or $kit.StartsWith($repo+'\',[StringComparison]::OrdinalIgnoreCase)){throw 'Extract kit outside the accepted repository.'}
$acceptedCommit='47c268bd73407e4dda2b611e1f1892768e45c144'
$acceptedRun='a8e9ccaba0424cdd8535cb86f43f39f4'
$acceptedReport='d938196108e6428ebf5d563eed6a7b3583e8e9b1abd7399acc424a7ad5453152'
$accepted10F='49fce117cb894a47996597d8e8151b37'
$previous10F='5b0803e5b8d446c5af2be74f9e2545eb'
$failed11ARun='48b9c7e61a834c0387e6d576c4c15c7c'
$failed11AHash='3dadfa99980396eb989c490b1ded577b25e0d4069e57d06bc51d9cb33b97b882'
$pins=[ordered]@{
    'accepted-source-manifest.json'='ff26bccb6e35900dbaa3e16de62d9f0691b3bf99e224e72f746384e24a855eeb'
    'accepted-10f-evidence.json'='91b13176e399864ee9425ab26348a1ee1b48e7dd9eb1c6123c235283f02b3783'
    'accepted-regression-tests.json'='1b784674d1e9f418453ee383721a9f5927d391ba071e6dc4b18aeee448e3984c'
    'candidate-manifest.json'='46c07d1bbe1d65ec72c41a22e70914fa15ac340cb03ebaf8ababf521ce4a8efd'
    'overlay/src-tauri/src/controller.rs'='82f8463d04fd1a5510ec2ca9b4cead4260953ab0e730e1bceed47a34eb312115'
    'overlay/src-tauri/src/main.rs'='1e765fe484200c356d8c26030fd121112b6624bb3be9cfe78899336264dc4c21'
    'overlay/src-tauri/src/security11a.rs'='551730bed429c514d43aa6d12ac4581eafe131f76e65f866b6c7502a65f485b8'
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
    if(!$ArchivePath -and $Relative -cnotmatch '^[A-Za-z0-9_./-]+$'){throw "Invalid source manifest path: $display"}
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
# Exercise both grammars on the actual Windows PowerShell runtime before staging.
function Test-PathPolicy {
    $cases=@(
        @{path='src-tauri/src/controller.rs';archive=$false;allow=$true},
        @{path='.gitignore';archive=$true;allow=$true},
        @{path='docs/Owner Review (v1).md';archive=$true;allow=$true},
        @{path='docs/Owner Review (v1).md';archive=$false;allow=$false},
        @{path='docs/../outside';archive=$true;allow=$false},
        @{path='docs/.git/config';archive=$true;allow=$false},
        @{path='docs/.GIT/config';archive=$true;allow=$false},
        @{path='/absolute';archive=$true;allow=$false},
        @{path='C:/absolute';archive=$true;allow=$false},
        @{path='docs/file.txt:stream';archive=$true;allow=$false},
        @{path='docs//file';archive=$true;allow=$false},
        @{path='docs/NUL.txt';archive=$true;allow=$false},
        @{path='docs/name.';archive=$true;allow=$false},
        @{path='docs/name ';archive=$true;allow=$false},
        @{path='docs/FILE~1.TXT';archive=$true;allow=$false},
        @{path='docs\outside';archive=$true;allow=$false}
    )
    foreach($case in $cases){
        $ok=$true;try{Assert-RelativePath $case.path $case.archive}catch{$ok=$false}
        if($ok -ne $case.allow){throw "Path policy self-test failed: $($case.path)"}
    }
    Write-Host "phase11a_path_policy_tests=$($cases.Count)/$($cases.Count)"
    return [pscustomobject]@{passed=$cases.Count;total=$cases.Count;source_grammar_separate=$true}
}
function Save-NewText([string]$Path,[string]$Text){
    $bytes=[Text.Encoding]::UTF8.GetBytes($Text)
    $f=[IO.File]::Open($Path,[IO.FileMode]::CreateNew,[IO.FileAccess]::Write,[IO.FileShare]::None)
    try{$f.Write($bytes,0,$bytes.Length);$f.Flush($true)}finally{$f.Dispose()}
    if((Get-Item -LiteralPath $Path).Length -ne $bytes.Length -or [IO.File]::ReadAllText($Path) -cne $Text){throw 'Evidence readback mismatch.'}
}
function Assert-Kit {foreach($name in $pins.Keys){if((Get-Sha (Plain-Relative $kit $name)) -cne $pins[$name]){throw "Kit checksum mismatch: $name"}}}
Assert-Kit
$manifest=[IO.File]::ReadAllText((Join-Path $kit 'accepted-source-manifest.json'))|ConvertFrom-Json
$changes=[IO.File]::ReadAllText((Join-Path $kit 'candidate-manifest.json'))|ConvertFrom-Json
$parents=[IO.File]::ReadAllText((Join-Path $kit 'accepted-10f-evidence.json'))|ConvertFrom-Json
$baselineTests=[IO.File]::ReadAllText((Join-Path $kit 'accepted-regression-tests.json'))|ConvertFrom-Json
if($manifest.schema -ne 1 -or $manifest.implementation_commit -cne $acceptedCommit -or $manifest.accepted_10e_run -cne $acceptedRun -or $manifest.accepted_10e_report_sha256_from_review_log -cne $acceptedReport -or @($manifest.source_files).Count -ne 76){throw 'Unexpected baseline manifest.'}
if($changes.schema -ne 1 -or $changes.baseline_commit -cne $acceptedCommit -or @($changes.overlay).Count -ne 3 -or @($changes.new_tests).Count -ne 18){throw 'Unexpected candidate manifest.'}
if($parents.run_id -cne $accepted10F -or $parents.previous_attempt_run -cne $previous10F -or $parents.original_report_finalized -ne $false -or @($parents.log_inventory).Count -ne 12){throw 'Unexpected 10F manual acceptance record.'}
if($baselineTests.schema -ne 1 -or @($baselineTests.tests).Count -ne 272){throw 'Unexpected baseline test inventory.'}
$local=[Environment]::GetFolderPath([Environment+SpecialFolder]::LocalApplicationData)
if((Resolve-Path -LiteralPath $local).Path -ine (Resolve-Path -LiteralPath $env:LOCALAPPDATA).Path){throw 'Local application data mismatch.'}
Assert-Plain $local $true
$app=Join-Path $local 'com.dakzo.foundationpreview';Assert-Plain $app $true
$report10E=Plain-Relative $app ('phase10e-supervised-lab/'+$acceptedRun+'/workflow-final.json')
$run10F=Join-Path $app ('phase10f-security-lab\'+$accepted10F);Assert-Plain $run10F $true
$failed10F=Join-Path $app ('phase10f-security-lab\'+$previous10F);Assert-Plain $failed10F $true
$failed11A=Join-Path $app ('phase11a-security-lab\'+$failed11ARun);Assert-Plain $failed11A $true
$failed11AReport=Plain-Relative $failed11A 'phase11a-report.json'
if((Get-Sha $failed11AReport) -cne $failed11AHash){throw 'Original failed Phase 11A report differs.'}
function Assert-SourceRecords([string]$Base,$Records){
    $seen=@{}
    foreach($entry in $Records){
        if($seen.ContainsKey($entry.path)){throw 'Duplicate source path.'};$seen[$entry.path]=$true
        $p=Plain-Relative $Base $entry.path
        if((Get-Item -LiteralPath $p).Length -ne $entry.bytes -or (Get-Sha $p) -cne $entry.sha256){throw "Source integrity mismatch: $($entry.path)"}
    }
}
function Flat-Records([string]$Directory){
    Assert-Plain $Directory $true;$items=@(Get-ChildItem -LiteralPath $Directory -Force|Sort-Object Name)
    if($items.Count -lt 1 -or $items.Count -gt 128){throw 'Unexpected retained evidence inventory.'}
    foreach($item in $items){
        if($item.Name -cnotmatch '^[A-Za-z0-9_.-]+$'){throw 'Unexpected evidence filename.'}
        Assert-Plain $item.FullName $false
        [pscustomobject]@{name=$item.Name;bytes=$item.Length;sha256=(Get-Sha $item.FullName)}
    }
}
function Parent-Snapshot {
    Assert-SourceRecords $repo $manifest.source_files
    if((Get-Sha $report10E) -cne $acceptedReport){throw 'Accepted 10E final report bytes differ.'}
    $records=@(Flat-Records $run10F)
    foreach($entry in $parents.log_inventory){
        $m=@($records|Where-Object {$_.name -ceq $entry.name})
        if($m.Count -ne 1 -or $m[0].bytes -ne $entry.bytes -or $m[0].sha256 -cne $entry.sha256){throw "Accepted 10F raw log differs: $($entry.name)"}
    }
    $old=@(Flat-Records $failed10F)
    $old11A=@(Flat-Records $failed11A)
    if((Get-Sha $failed11AReport) -cne $failed11AHash){throw 'Original failed Phase 11A report differs.'}
    Write-Host "phase11a_previous_attempt_preserved=$failed11ARun"
    Write-Host 'phase11a_accepted_sources_verified=76/76'
    Write-Host 'phase11a_accepted_10f_logs_verified=12/12'
    return [pscustomobject]@{accepted_sources=76;accepted_10e_report_sha256=$acceptedReport;accepted_10f_raw_logs=$records;failed_10f_inventory=$old;failed_11a_run=$failed11ARun;failed_11a_report_sha256=$failed11AHash;failed_11a_inventory=$old11A;original_10f_report_finalized=$false}
}
function Checkpoint([string]$Name,$Value){
    $p=Join-Path $evidence ($Name+'.json');Save-NewText $p (ConvertTo-Json -InputObject $Value -Depth 20)
    $h=Get-Sha $p;Save-NewText (Join-Path $evidence ($Name+'.sha256')) ($h+"`n")
    Write-Host "phase11a_checkpoint=$Name,$h"
}
function Quote([string]$s){if($s -match '["\r\n]' -or $s.EndsWith('\')){throw 'Unsupported trusted path.'};return ('"'+$s+'"')}
function Invoke-Process([string]$Exe,[string]$Arguments,[string]$Directory,[string]$Name,[int]$Seconds){
    Assert-Plain $Exe $false;Assert-Plain $Directory $true
    $stdout=Join-Path $evidence ($Name+'.stdout.log');$stderr=Join-Path $evidence ($Name+'.stderr.log')
    if((Test-Path -LiteralPath $stdout) -or (Test-Path -LiteralPath $stderr)){throw 'Log collision.'}
    Write-Host "phase11a_start=$Name"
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
    Write-Host "phase11a_exit=$Name,$code"
    Checkpoint ($Name+'-exit') ([ordered]@{code=$code;stdout_sha256=(Get-Sha $stdout);stderr_sha256=(Get-Sha $stderr)})
    return [pscustomobject]@{Code=$code;Lines=$out;Errors=$err}
}
function Require-Line($Result,[string]$Line){if($Result.Code -ne 0 -or @($Result.Lines|Where-Object {$_ -ceq $Line}).Count -ne 1){throw "Expected exact success marker: $Line"}}
function Review-10E([string]$Name){
    $runner=Plain-Relative $repo 'tests/repository-lab/Run-ControlledCodingWorkflow.ps1'
    $ps=Join-Path $PSHOME 'powershell.exe'
    $r=Invoke-Process $ps ('-NoProfile -NonInteractive -File '+(Quote $runner)+' -ReviewRun '+$acceptedRun) $repo $Name 1800
    foreach($line in @('phase10e_status=PHASE_10E_SUPERVISED_VERIFIED',"phase10e_report_sha256=$acceptedReport",'phase10e_review_only=1','phase10e_original_inventory_restored=1','phase10e_development_and_primary_checkouts_unchanged=1','Status: PHASE_10E_REVIEW_PASSED_PENDING_REVIEW')){Require-Line $r $line}
}
# Enumerate relative names from each directory entry, not by slicing the
# absolute FullName: Windows can expand an 8.3 path alias during enumeration.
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
                $n++;if($n -gt 2000 -or $item.Length -gt 100MB){throw "Candidate archive exceeds bounded inventory: $relative"}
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
function Verify-SyntheticJournal {
    $completed=Join-Path $evidence 'audit-completed\security-11a-audit-v1'
    $interrupted=Join-Path $evidence 'audit-interrupted\security-11a-audit-v1'
    Assert-Plain $completed $true;Assert-Plain $interrupted $true
    $a=@(Get-ChildItem -LiteralPath $completed -Force);$b=@(Get-ChildItem -LiteralPath $interrupted -Force)
    if($a.Count -ne 2 -or $b.Count -ne 1){throw 'Unexpected retained synthetic journal inventory.'}
    $intents=@($a|Where-Object {$_.Name -cmatch '^[0-9a-f]{32}-patch-apply\.intent\.json$'})
    $receipts=@($a|Where-Object {$_.Name -cmatch '^[0-9a-f]{32}-patch-apply\.receipt\.json$'})
    if($intents.Count -ne 1 -or $receipts.Count -ne 1 -or $b[0].Name -cnotmatch '^[0-9a-f]{32}-patch-apply\.intent\.json$'){throw 'Unexpected audit record name.'}
    $i=Read-AuditEnvelope $intents[0].FullName;$r=Read-AuditEnvelope $receipts[0].FullName;$j=Read-AuditEnvelope $b[0].FullName
    foreach($item in @($i,$j)){
        if($item.body.schema -ne 1 -or $item.body.call.action -cne 'patch_apply' -or $item.body.call.run_id -cnotmatch '^[a-f0-9]{32}$' -or $item.body.call.approval -cne ('a'*64) -or $item.body.call.generation -ne 7 -or $item.body.stop_generation -ne 7 -or $item.body.elapsed_ms -ne 0){throw 'Synthetic intent content differs.'}
    }
    if($r.body.schema -ne 1 -or $r.body.intent_sha256 -cne $i.sha256 -or $r.body.outcome -cne 'dispatch_returned' -or $i.body.call.run_id -ceq $j.body.call.run_id -or $intents[0].Name -cne ($i.body.call.run_id+'-patch-apply.intent.json') -or $receipts[0].Name -cne ($i.body.call.run_id+'-patch-apply.receipt.json') -or $b[0].Name -cne ($j.body.call.run_id+'-patch-apply.intent.json')){throw 'Synthetic receipt link differs.'}
    return [pscustomobject]@{completed_intent_sha256=$i.sha256;completed_receipt_sha256=$r.sha256;interrupted_intent_sha256=$j.sha256;completed_files=@(Flat-Records $completed);interrupted_files=@(Flat-Records $interrupted);synthetic_only=$true}
}

$originalRun='1a6d20067440490898ee4f825f74b094'
$originalEvidence=Join-Path $app ('phase11a-security-lab\'+$originalRun)
$stage=Join-Path (Resolve-Path -LiteralPath $env:TEMP).Path ('D11A-'+$originalRun)
$candidate=Join-Path $stage 'src';$target=Join-Path $stage 'target'
foreach($d in @((Join-Path $app 'phase11a-security-lab'),$originalEvidence,$stage,$candidate,$target)){Assert-Plain $d $true}
$runnerPin='3f02ca81c02507ff431585f52a99eb1ed379581a77fea8af61476b620fa07abc'
if((Get-Sha (Plain-Relative $kit 'Run-Phase11AQualification.ps1')) -cne $runnerPin){throw 'Original v2 runner differs.'}
$checkpointPins=[ordered]@{
    'initial'='13550660babba8f886c137da063b4745115018990c4c3f2ae0e9953b03101097'
    'path-policy'='823922b80283163b853d99c59c33bf4ed0511abfffa806f3deffc95989491a50'
    'parent-before'='4762d5f19bfc8004f374fd8971a9d30179115245919bb03ca410f5d148e812d7'
    '10e-before-exit'='a645e01f40d9b04ddd8fba4a04df4426d23d4c3753540805c2b985775aeb5e42'
    'git-head-exit'='e362ebd207996a703c13424c46f27fd16aaf2ee16b1de706fdcc40ea75b4eb83'
    'git-archive-exit'='04783b6f425dc178d5570b5ab52b1db7353445e9de296921dcaa4f2353f382fe'
    'archive-inventory'='c70da65a7bdbdb473afcdc289a429618e6f0112709a407bcb79e4dc8af365e2a'
    'archive-extracted'='d31d2f08cbe256c111a9679f1c773e429bbbbb865e975e94e5bd6817ba14f41f'
    'candidate-before'='ba14e520bdeecb6a32f28cead98a0e649243966ba24555828dbc8af1152e0b13'
    'candidate-registration-exit'='9e92f8d5b31abc18ef176384ae3984796d582698c9f8b633a7b39906b5e9a2ee'
    'registered-tests'='2f2466fba584e7a52b39a25e15a5e23ca93327f8c65749aa7eb6281cf94a4bd2'
    'candidate-regression-exit'='275d2d6e50ed2134938610acbdcac334d5183e9d4ecfaa91189a912d72028d79'
    'regression-verified'='8a0bf423994bdea7f17fed94122386cd3a7759a30cb1f4d81a19ce9bd2730af2'
    'owner-journal-exit'='26ef8edf2eaffcb8edaf0dd21d29ecd91860de1ff3b5887501a2ac3d56c53aab'
    'journal-verified'='4ecb9fffeb980b2e72a97d16baa4645027d80338150d967b33856dd362b11bf3'
}
$generated=[ordered]@{
    'src-tauri/gen/schemas/acl-manifests.json'='bdc3ced2ae416f11b23bc9c9b62341a3a59aa7bb5322f04f197bb08cb610409f'
    'src-tauri/gen/schemas/capabilities.json'='ff2c0066ac56f49241b07a7ec2573527ef9b76417d10dd57f095b5c434121b95'
    'src-tauri/gen/schemas/desktop-schema.json'='4a946fe48fbb0c7c535ea53e6070bd8276f3f3d74f96efbaa6d85bd7b53b0f05'
    'src-tauri/gen/schemas/windows-schema.json'='4a946fe48fbb0c7c535ea53e6070bd8276f3f3d74f96efbaa6d85bd7b53b0f05'
}
function Read-PinnedCheckpoint([string]$Name){
    if(!$checkpointPins.Contains($Name)){throw "Unpinned checkpoint: $Name"}
    $p=Plain-Relative $originalEvidence ($Name+'.json');$s=Plain-Relative $originalEvidence ($Name+'.sha256')
    if((Get-Sha $p) -cne $checkpointPins[$Name] -or [IO.File]::ReadAllText($s).Trim() -cne $checkpointPins[$Name]){throw "Checkpoint changed: $Name"}
    return ([IO.File]::ReadAllText($p)|ConvertFrom-Json)
}
function Read-RetainedProcess([string]$Name){
    $r=Read-PinnedCheckpoint ($Name+'-exit')
    $out=Plain-Relative $originalEvidence ($Name+'.stdout.log');$err=Plain-Relative $originalEvidence ($Name+'.stderr.log')
    if($r.code -ne 0 -or (Get-Sha $out) -cne $r.stdout_sha256 -or (Get-Sha $err) -cne $r.stderr_sha256){throw "Retained exit or log integrity mismatch: $Name"}
    return [pscustomobject]@{Code=$r.code;Lines=@(Get-Content -LiteralPath $out);Errors=@(Get-Content -LiteralPath $err)}
}
function Assert-JsonEqual($A,$B,[string]$Context){
    if((ConvertTo-Json -InputObject $A -Depth 20 -Compress) -cne (ConvertTo-Json -InputObject $B -Depth 20 -Compress)){throw "$Context differs."}
}
function Reopen-OriginalJournal {
    # Verify-SyntheticJournal uses the evidence variable in the calling scope.
    $evidence=$originalEvidence
    return (Verify-SyntheticJournal)
}
function Verify-Candidate {
    $saved=Read-PinnedCheckpoint 'candidate-before';$old=@($saved.staged_files|Sort-Object path)
    if($old.Count -ne 101){throw 'Unexpected original candidate count.'}
    Assert-JsonEqual $saved.overlay $changes.overlay 'Staged overlay binding'
    $archive=Read-PinnedCheckpoint 'archive-inventory'
    if(@($archive.files).Count -ne 89 -or $saved.baseline_archive_sha256 -cne $archive.archive_sha256){throw 'Archive binding differs.'}
    $map=@{}
    foreach($entry in $archive.files){if($map.ContainsKey($entry.path)){throw 'Archive duplicate.'};$map[$entry.path]=$entry}
    foreach($entry in $manifest.source_files){$map[$entry.path]=$entry}
    foreach($entry in $changes.overlay){$map[$entry.path]=$entry}
    Assert-RecordEquality @($map.Values) $old 'Reconstructed staged candidate'
    $current=@(Candidate-Records $candidate|Sort-Object path)
    $lookup=@{};foreach($entry in $current){$lookup[$entry.path]=$entry}
    $allExpected=@($old)
    $generatedRecords=@(foreach($name in $generated.Keys){
        if($map.ContainsKey($name) -or !$lookup.ContainsKey($name) -or $lookup[$name].path -cne $name -or $lookup[$name].sha256 -cne $generated[$name]){throw "Unexpected generated artifact: $name"}
        $lookup[$name]
    })
    $allExpected+=@($generatedRecords)
    Assert-RecordEquality $allExpected $current 'Final candidate, including exact generated files'
    if($current.Count -ne 105){throw 'Unexpected final candidate inventory count.'}
    Assert-SourceRecords $candidate $changes.overlay
    Write-Host 'phase11a_recovery_original_files_verified=101/101'
    Write-Host 'phase11a_recovery_generated_schema_files_verified=4/4'
    return [pscustomobject]@{original_count=101;final_count=105;changed_originals=0;missing_originals=0;generated_files=$generatedRecords;all_files=$current}
}
function Verify-RetainedTests {
    $expected=@{};foreach($test in @($baselineTests.tests)+@($changes.new_tests)){if($expected.ContainsKey($test.name)){throw 'Duplicate expected test.'};$expected[$test.name]=$test.outcome}
    if($expected.Count -ne 290){throw 'Expected test inventory differs.'}
    $listing=Read-RetainedProcess 'candidate-registration';Require-Line $listing '290 tests, 0 benchmarks'
    $names=@($listing.Lines|Where-Object {$_ -cmatch '^\S+: test$'}|ForEach-Object {$_.Substring(0,$_.Length-6)})
    if($names.Count -ne 290 -or @($names|Sort-Object -Unique).Count -ne 290){throw 'Retained registration count differs.'}
    foreach($name in $names){if(!$expected.ContainsKey($name)){throw "Unrecognized registered test: $name"}}
    $registered=Read-PinnedCheckpoint 'registered-tests';$regCheckpoint=Read-PinnedCheckpoint 'regression-verified'
    if($registered.count -ne 290 -or $regCheckpoint.passed -ne 226 -or $regCheckpoint.ignored -ne 64 -or $regCheckpoint.failed -ne 0 -or $regCheckpoint.new_ordinary_tests_passed -ne 17 -or !$regCheckpoint.all_named_outcomes_verified){throw 'Retained regression checkpoint differs.'}
    Assert-JsonEqual @($registered.names) $names 'Registered test names'
    $binary=Get-TestBinary $listing;$binaryHash=Get-Sha $binary
    if($binaryHash -cne $registered.test_executable_sha256 -or $binaryHash -cne $regCheckpoint.test_executable_sha256){throw 'Retained binary differs from test checkpoints.'}
    $reg=Read-RetainedProcess 'candidate-regression'
    if((Get-Sha (Get-TestBinary $reg)) -cne $binaryHash -or @($reg.Lines|Where-Object {$_ -cmatch '^test result: ok\. 226 passed; 0 failed; 64 ignored; 0 measured; 0 filtered out;'}).Count -ne 1){throw 'Retained regression summary or binary differs.'}
    $observed=@{};foreach($line in $reg.Lines){$m=[regex]::Match($line,'^test (\S+) \.\.\. (ok|ignored)(?:,.*)?$');if($m.Success){$n=$m.Groups[1].Value;if($observed.ContainsKey($n)){throw 'Duplicate retained test result.'};$observed[$n]=$m.Groups[2].Value}}
    if($observed.Count -ne 290){throw 'Retained result count differs.'};foreach($n in $expected.Keys){if(!$observed.ContainsKey($n) -or $observed[$n] -cne $expected[$n]){throw "Retained outcome differs: $n"}}
    $ownerTest='security11a::tests::owner_qualification_retains_synthetic_journal'
    $r=Read-RetainedProcess 'owner-journal'
    if((Get-Sha (Get-TestBinary $r)) -cne $binaryHash -or @($r.Lines|Where-Object {$_ -cmatch '^test result: ok\. 1 passed; 0 failed; 0 ignored; 0 measured; 289 filtered out;'}).Count -ne 1){throw 'Retained owner test differs.'}
    foreach($marker in @('phase11a_intent_persisted_before_synthetic_dispatch=1','phase11a_reopened_journal_pair_verified=1','phase11a_restart_replay_denied=1','phase11a_interrupted_intent_blocks_restart=1','phase11a_synthetic_journal_fixture_verified=1')){if(@($r.Lines|Where-Object {$_ -ceq $marker -or $_ -ceq ('test '+$ownerTest+' ... '+$marker)}).Count -ne 1){throw "Retained marker missing: $marker"}}
    $journal=Reopen-OriginalJournal;Assert-JsonEqual (Read-PinnedCheckpoint 'journal-verified') $journal 'Retained synthetic journal'
    Write-Host 'phase11a_recovery_retained_tests_verified=226/226'
    Write-Host 'phase11a_recovery_retained_journal_verified=1'
    return [pscustomobject]@{registered=290;ordinary_passed=226;failed=0;ignored=64;new_ordinary_passed=17;owner_test_passed=1;binary_sha256=$binaryHash;journal=$journal}
}
# Recovery writes only to a separate new evidence directory and Downloads ZIP.
$nonce=[Guid]::NewGuid().ToString('N')
$base=Join-Path $app 'phase11a-recovery-lab'
if(!(Test-Path -LiteralPath $base)){[void](New-Item -ItemType Directory -Path $base)};Assert-Plain $base $true
$evidence=Join-Path $base $nonce
if(Test-Path -LiteralPath $evidence){throw 'Recovery directory collision.'}
[void](New-Item -ItemType Directory -Path $evidence)
Write-Host "phase11a_recovery_run_id=$nonce"
Write-Host "phase11a_recovery_evidence=$evidence"
$report=[ordered]@{schema=1;kind='separate_recovery_review';run_id=$nonce;original_run_id=$originalRun;original_runner_sha256=$runnerPin;status='PHASE_11A_RECOVERY_FAILED_OR_INCONCLUSIVE';candidate='phase11a-controller-policy-v1';original_failure='Final candidate inventory count differs: expected 101, actual 105';original_report=$null;original_checkpoints=$checkpointPins;candidate_inventory=$null;retained_tests=$null;parent_before_sha256=$checkpointPins['parent-before'];parent_after_unchanged=$false;final_10e_review=$false;original_evidence_unchanged=$false;candidate_rebuilt=$false;candidate_tests_reexecuted=$false;production_execution_authorized=$false;strong_owner_identity_verified=$false;production_filesystem_isolation_verified=$false;production_network_isolation_verified=$false;production_process_tree_containment_verified=$false;live_application_effects_exercised=$false;error=$null}
try {
    Checkpoint 'initial' $report
    $originalBefore=@(Candidate-Records $originalEvidence|Sort-Object path)
    foreach($name in $checkpointPins.Keys){[void](Read-PinnedCheckpoint $name)}
    foreach($name in @('git-head','git-archive')){[void](Read-RetainedProcess $name)}
    $head=Read-RetainedProcess 'git-head';Require-Line $head $acceptedCommit
    $priorReview=Read-RetainedProcess '10e-before'
    foreach($line in @('phase10e_status=PHASE_10E_SUPERVISED_VERIFIED',"phase10e_report_sha256=$acceptedReport",'phase10e_review_only=1','phase10e_original_inventory_restored=1','phase10e_development_and_primary_checkouts_unchanged=1','Status: PHASE_10E_REVIEW_PASSED_PENDING_REVIEW')){Require-Line $priorReview $line}
    $oldReport=Join-Path $originalEvidence 'phase11a-report.json';$oldSide=Join-Path $originalEvidence 'phase11a-report.sha256'
    $hasReport=Test-Path -LiteralPath $oldReport;$hasSide=Test-Path -LiteralPath $oldSide
    if($hasReport -ne $hasSide){throw 'Partial original report finalization; preserve and investigate.'}
    if($hasReport){
        Assert-Plain $oldReport $false;Assert-Plain $oldSide $false;$hash=Get-Sha $oldReport
        if([IO.File]::ReadAllText($oldSide).Trim() -cne $hash){throw 'Original failure report sidecar mismatch.'}
        $old=[IO.File]::ReadAllText($oldReport)|ConvertFrom-Json
        if($old.run_id -cne $originalRun -or $old.status -cne 'PHASE_11A_FAILED_OR_INCONCLUSIVE' -or $old.error -cne $report.original_failure -or !$old.regression_verified -or !$old.owner_journal_fixture_verified){throw 'Original failure report differs from observed result.'}
        $report.original_report=[ordered]@{present=$true;sha256=$hash;status=$old.status}
    }else{$report.original_report=[ordered]@{present=$false;note='Original report not available; pinned raw checkpoints retained.'}}
    $report.candidate_inventory=Verify-Candidate;Checkpoint 'candidate-recovered' $report.candidate_inventory
    $report.retained_tests=Verify-RetainedTests;Checkpoint 'tests-recovered' $report.retained_tests
    $parentBefore=Read-PinnedCheckpoint 'parent-before';$currentParent=Parent-Snapshot;Assert-JsonEqual $parentBefore $currentParent 'Parent snapshot before recovery review'
    Assert-Kit;Review-10E '10e-after';$report.final_10e_review=$true
    $parentAfter=Parent-Snapshot;Assert-JsonEqual $parentBefore $parentAfter 'Parent snapshot after recovery review';Checkpoint 'parent-after' $parentAfter;$report.parent_after_unchanged=$true
    Assert-JsonEqual $report.candidate_inventory (Verify-Candidate) 'Candidate changed during recovery'
    Assert-JsonEqual $report.retained_tests (Verify-RetainedTests) 'Test evidence changed during recovery'
    Assert-RecordEquality $originalBefore @(Candidate-Records $originalEvidence) 'Original evidence during recovery'
    # Copy only original evidence files (logs, JSON and digests) into a separate review bundle.
    $copyRoot=Join-Path $evidence 'retained-original';[void](New-Item -ItemType Directory -Path $copyRoot)
    foreach($entry in $originalBefore){
        if($entry.path -cnotmatch '\.(json|sha256|log)$'){throw "Unexpected evidence file type: $($entry.path)"}
        $from=Plain-Relative $originalEvidence $entry.path $true;$to=New-RelativeFilePath $copyRoot $entry.path
        if(Test-Path -LiteralPath $to){throw 'Unexpected copy collision.'};Copy-Item -LiteralPath $from -Destination $to
    }
    Assert-RecordEquality $originalBefore @(Candidate-Records $copyRoot) 'Copied original evidence'
    Assert-RecordEquality $originalBefore @(Candidate-Records $originalEvidence) 'Original evidence after copy'
    $report.original_evidence_unchanged=$true
    Checkpoint 'retained-original-inventory' ([ordered]@{files=$originalBefore})
    $report.status='PHASE_11A_RECOVERY_VERIFIED_PENDING_REVIEW'
}catch{$report.error=$_.Exception.Message;Write-Warning ("Recovery stopped: "+$report.error);Write-Warning $_.InvocationInfo.PositionMessage}
Checkpoint 'phase11a-recovery-report' $report
$share=Join-Path (Join-Path $env:USERPROFILE 'Downloads') ('DAKZO-Phase11A-recovery-evidence-'+$nonce+'.zip')
try{
    if(Test-Path -LiteralPath $share){throw 'Recovery ZIP collision.'};Add-Type -AssemblyName System.IO.Compression.FileSystem
    [IO.Compression.ZipFile]::CreateFromDirectory($evidence,$share,[IO.Compression.CompressionLevel]::Optimal,$false)
    Write-Host "phase11a_recovery_share_zip=$share";Write-Host "phase11a_recovery_share_zip_sha256=$(Get-Sha $share)"
}catch{Write-Warning ("Recovery ZIP failed; preserve evidence directory: "+$_.Exception.Message)}
Write-Host "Status: $($report.status)"
if($report.status -cne 'PHASE_11A_RECOVERY_VERIFIED_PENDING_REVIEW'){throw 'Recovery did not qualify. Preserve both runs.'}
