# DAKZO Phase 11A: isolated source candidate, not an installation or release.
# Runner revision 2: archive path handling; identical controller-policy-v1 overlay.
[CmdletBinding()]
param([Parameter(Mandatory=$true)][switch]$SecurityCandidateConfirmed)
Set-StrictMode -Version Latest
$ErrorActionPreference='Stop'
if(!$SecurityCandidateConfirmed){throw 'Explicit owner confirmation required.'}
if($env:OS -cne 'Windows_NT'){throw 'Windows qualification required.'}
$identity=[Security.Principal.WindowsIdentity]::GetCurrent()
$principal=New-Object Security.Principal.WindowsPrincipal($identity)
if($principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)){throw 'Use ordinary, non-elevated PowerShell.'}
if(Get-Process -Name 'dakzo-foundation','dakzo_phase10d' -ErrorAction SilentlyContinue){throw 'Close DAKZO and its development session.'}
if(@(Get-ChildItem Env: | Where-Object {$_.Name -match '^(GIT_|DAKZO_|RUSTC$|RUSTC_WRAPPER$|RUSTC_WORKSPACE_WRAPPER$|RUSTFLAGS$|CARGO_ENCODED_RUSTFLAGS$|CARGO_BUILD_RUSTC$)'}).Count){throw 'Inherited execution overrides detected; use a fresh ordinary PowerShell.'}
$kit=(Resolve-Path -LiteralPath $PSScriptRoot).Path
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
$nonce=[Guid]::NewGuid().ToString('N')
$base=Join-Path $app 'phase11a-security-lab'
if(!(Test-Path -LiteralPath $base)){[void](New-Item -ItemType Directory -Path $base)};Assert-Plain $base $true
$evidence=Join-Path $base $nonce
$temp=(Resolve-Path -LiteralPath $env:TEMP).Path;Assert-Plain $temp $true
$stage=Join-Path $temp ('D11A-'+$nonce);$candidate=Join-Path $stage 'src';$target=Join-Path $stage 'target'
if((Test-Path -LiteralPath $stage) -or (Test-Path -LiteralPath $evidence)){throw 'Unexpected run collision.'}
[void](New-Item -ItemType Directory -Path $evidence)
Write-Host "phase11a_run_id=$nonce";Write-Host "phase11a_evidence=$evidence";Write-Host "phase11a_candidate=$candidate"
$report=[ordered]@{schema=1;run_id=$nonce;candidate='phase11a-controller-policy-v1';runner_revision=2;previous_attempt_run=$failed11ARun;previous_attempt_report_sha256=$failed11AHash;path_policy_verified=$false;archive_inventory_verified=$false;status='PHASE_11A_FAILED_OR_INCONCLUSIVE';baseline_commit=$acceptedCommit;accepted_10e_run=$acceptedRun;accepted_10e_sha256=$acceptedReport;accepted_10f_run=$accepted10F;accepted_10f_manual_exception=$true;source_bundle_sha256=$changes.source_bundle_sha256;runner_sha256=(Get-Sha $PSCommandPath);candidate_manifest_sha256=$pins['candidate-manifest.json'];parent_before=$false;review_before=$false;candidate_staged=$false;test_registration_verified=$false;regression_verified=$false;regression_summary=$null;new_ordinary_tests_passed=0;owner_journal_fixture_verified=$false;candidate_test_executable_sha256=$null;candidate_sources_after=$false;review_after=$false;parent_after_unchanged=$false;production_execution_authorized=$false;strong_owner_identity_verified=$false;production_filesystem_isolation_verified=$false;production_network_isolation_verified=$false;production_process_tree_containment_verified=$false;live_application_effects_exercised=$false;error=$null}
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
# Verify the ZIP inventory and hash each regular payload before extraction.
# A pinned Git commit is the source; the archive does not confer permissions.
function Archive-Records([string]$Path){
    Assert-Plain $Path $false
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $zip=[IO.Compression.ZipFile]::OpenRead($Path)
    try{
        $seen=@{};$directoryNames=@{};$fileNames=@{};$sum=[long]0;$n=0
        if($zip.Entries.Count -gt 4000){throw 'Archive entry count exceeds bound.'}
        foreach($entry in $zip.Entries){
            $name=$entry.FullName;$directory=$name.EndsWith('/')
            $relative=if($directory){$name.Substring(0,$name.Length-1)}else{$name}
            Assert-RelativePath $relative $true
            if($seen.ContainsKey($relative)){throw "Duplicate or case-colliding archive entry: $relative"};$seen[$relative]=$true
            $parts=$relative.Split('/')
            $prefix=''
            for($i=0;$i -lt $parts.Length-1;$i++){
                $prefix=if($prefix -eq ''){$parts[$i]}else{$prefix+'/'+$parts[$i]}
                if($fileNames.ContainsKey($prefix) -or ($directoryNames.ContainsKey($prefix) -and $directoryNames[$prefix] -cne $prefix)){throw "Archive parent collision: $relative"}
                $directoryNames[$prefix]=$prefix
            }
            if($directory){
                if($entry.Length -ne 0 -or $fileNames.ContainsKey($relative) -or ($directoryNames.ContainsKey($relative) -and $directoryNames[$relative] -cne $relative)){throw "Invalid archive directory: $relative"}
                $directoryNames[$relative]=$relative;continue
            }
            if($directoryNames.ContainsKey($relative)){throw "Archive file-directory collision: $relative"};$fileNames[$relative]=$true
            $n++;$sum+=$entry.Length
            if($n -gt 2000 -or $entry.Length -gt 100MB -or $sum -gt 500MB){throw "Archive payload exceeds bound: $relative"}
            $stream=$entry.Open();$sha=[Security.Cryptography.SHA256]::Create()
            try{$hash=([BitConverter]::ToString($sha.ComputeHash($stream))).Replace('-','').ToLowerInvariant()}finally{$stream.Dispose();$sha.Dispose()}
            [pscustomobject]@{path=$relative;bytes=$entry.Length;sha256=$hash}
        }
    }finally{$zip.Dispose()}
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
try{
    Checkpoint 'initial' $report
    $pathTests=Test-PathPolicy;Checkpoint 'path-policy' $pathTests;$report.path_policy_verified=$true
    $before=Parent-Snapshot;Checkpoint 'parent-before' $before;$report.parent_before=$true
    Review-10E '10e-before';$report.review_before=$true
    [void](New-Item -ItemType Directory -Path $stage);[void](New-Item -ItemType Directory -Path $candidate)
    $git=(Get-Command git.exe -CommandType Application -ErrorAction Stop|Select-Object -First 1).Source
    $cargo=(Get-Command cargo.exe -CommandType Application -ErrorAction Stop|Select-Object -First 1).Source
    $archive=Join-Path $stage 'baseline.zip';$emptyGit=Join-Path $stage 'empty-git-config';Save-NewText $emptyGit ''
    $env:GIT_NO_LAZY_FETCH='1';$env:GIT_TERMINAL_PROMPT='0';$env:GIT_CONFIG_NOSYSTEM='1';$env:GIT_CONFIG_GLOBAL=$emptyGit
    try{
        $g=Invoke-Process $git '--no-optional-locks --no-replace-objects -c core.fsmonitor=false rev-parse --verify HEAD' $repo 'git-head' 60
        Require-Line $g $acceptedCommit
        $g=Invoke-Process $git ('--no-optional-locks --no-replace-objects -c core.fsmonitor=false archive --format=zip --output='+(Quote $archive)+' '+$acceptedCommit) $repo 'git-archive' 300
        if($g.Code -ne 0){throw 'Local committed baseline archive unavailable. Do not fetch or reset automatically.'}
    }finally{foreach($k in @('GIT_NO_LAZY_FETCH','GIT_TERMINAL_PROMPT','GIT_CONFIG_NOSYSTEM','GIT_CONFIG_GLOBAL')){Remove-Item "Env:$k" -ErrorAction SilentlyContinue}}
    # Preflight the complete trusted ZIP before extraction, then compare its
    # actual extracted files with the ZIP payload hashes before copying overlays.
    $zipRecords=@(Archive-Records $archive|Sort-Object path)
    if($zipRecords.Count -lt 20){throw 'Committed baseline archive incomplete.'}
    Checkpoint 'archive-inventory' ([ordered]@{archive_sha256=(Get-Sha $archive);files=$zipRecords})
    Expand-Archive -LiteralPath $archive -DestinationPath $candidate
    $archived=@(Candidate-Records $candidate|Sort-Object path)
    Assert-RecordEquality $zipRecords $archived 'Extracted archive'
    $report.archive_inventory_verified=$true
    Write-Host "phase11a_archive_inventory_verified=$($archived.Count)/$($zipRecords.Count)"
    Checkpoint 'archive-extracted' ([ordered]@{count=$archived.Count;all_paths_and_hashes_match=$true})
    foreach($entry in $manifest.source_files){
        $from=Plain-Relative $repo $entry.path;$to=New-RelativeFilePath $candidate $entry.path
        Copy-Item -LiteralPath $from -Destination $to -Force
    }
    Assert-SourceRecords $candidate $manifest.source_files
    foreach($entry in $changes.overlay){
        $from=Plain-Relative $kit ('overlay/'+$entry.path);$to=New-RelativeFilePath $candidate $entry.path
        if($null -eq $entry.expected_base_sha256){if(Test-Path -LiteralPath $to){throw 'Unexpected new overlay destination.'}}
        elseif(!(Test-Path -LiteralPath $to) -or (Get-Sha $to) -cne $entry.expected_base_sha256){throw 'Overlay preimage differs.'}
        if((Get-Sha $from) -cne $entry.sha256){throw 'Overlay postimage differs.'}
        Copy-Item -LiteralPath $from -Destination $to -Force
    }
    Assert-SourceRecords $candidate $changes.overlay
    $candidateRecords=@(Candidate-Records $candidate|Sort-Object path)
    Checkpoint 'candidate-before' ([ordered]@{baseline_archive_sha256=(Get-Sha $archive);staged_files=$candidateRecords;overlay=$changes.overlay})
    $report.candidate_staged=$true
    [void](Plain-Relative $candidate 'src-tauri/migrations/0001_foundation.sql')
    [void](Plain-Relative $candidate 'src-tauri/Cargo.lock')
    $cargoArgs='test --locked --offline --manifest-path '+(Quote (Join-Path $candidate 'src-tauri\Cargo.toml'))+' --target-dir '+(Quote $target)+' --bin dakzo-foundation'
    $expected=@{};foreach($test in @($baselineTests.tests)+@($changes.new_tests)){
        if($expected.ContainsKey($test.name)){throw 'Duplicate test inventory entry.'};$expected[$test.name]=$test.outcome
    }
    if($expected.Count -ne 290){throw 'Unexpected combined test inventory.'}
    $listing=Invoke-Process $cargo ($cargoArgs+' -- --list') $candidate 'candidate-registration' 3600
    Require-Line $listing '290 tests, 0 benchmarks'
    $names=@($listing.Lines|Where-Object {$_ -cmatch '^\S+: test$'}|ForEach-Object {$_.Substring(0,$_.Length-6)})
    if($names.Count -ne $expected.Count -or @($names|Sort-Object -Unique).Count -ne $names.Count){throw 'Test registration count differs.'}
    foreach($name in $names){if(!$expected.ContainsKey($name)){throw "Unexpected registered test: $name"}}
    $binary=Get-TestBinary $listing;$binaryHash=Get-Sha $binary
    $report.candidate_test_executable_sha256=$binaryHash;$report.test_registration_verified=$true
    Checkpoint 'registered-tests' ([ordered]@{count=$names.Count;test_executable_sha256=$binaryHash;names=$names})
    $reg=Invoke-Process $cargo ($cargoArgs+' -- --test-threads=1') $candidate 'candidate-regression' 3600
    if($reg.Code -ne 0 -or (Get-Sha (Get-TestBinary $reg)) -cne $binaryHash){throw 'Regression failed or test executable changed.'}
    $summary=@($reg.Lines|Where-Object {$_ -cmatch '^test result: ok\. 226 passed; 0 failed; 64 ignored; 0 measured; 0 filtered out;'})
    if($summary.Count -ne 1){throw 'Expected exact ordinary regression counts (226 passed / 64 ignored).'}
    $observed=@{}
    foreach($line in $reg.Lines){
        $m=[regex]::Match($line,'^test (\S+) \.\.\. (ok|ignored)(?:,.*)?$')
        if($m.Success){$name=$m.Groups[1].Value;if($observed.ContainsKey($name)){throw 'Duplicate test outcome.'};$observed[$name]=$m.Groups[2].Value}
    }
    if($observed.Count -ne $expected.Count){throw 'Observed test inventory differs.'}
    foreach($name in $expected.Keys){if(!$observed.ContainsKey($name) -or $observed[$name] -cne $expected[$name]){throw "Test outcome differs: $name"}}
    $report.regression_summary=$summary[0];$report.regression_verified=$true;$report.new_ordinary_tests_passed=17
    Checkpoint 'regression-verified' ([ordered]@{passed=226;ignored=64;failed=0;new_ordinary_tests_passed=17;test_executable_sha256=$binaryHash;all_named_outcomes_verified=$true})
    $ownerTest='security11a::tests::owner_qualification_retains_synthetic_journal'
    $env:DAKZO_PHASE11A_RUN=$nonce
    try{$r=Invoke-Process $cargo ($cargoArgs+' '+$ownerTest+' -- --ignored --exact --nocapture --test-threads=1') $candidate 'owner-journal' 300}
    finally{Remove-Item Env:DAKZO_PHASE11A_RUN -ErrorAction SilentlyContinue}
    if($r.Code -ne 0 -or (Get-Sha (Get-TestBinary $r)) -cne $binaryHash -or @($r.Lines|Where-Object {$_ -cmatch '^test result: ok\. 1 passed; 0 failed; 0 ignored; 0 measured; 289 filtered out;'}).Count -ne 1){throw 'Explicit synthetic journal test failed or binary changed.'}
    # libtest prints the first nocapture marker after the test name on the
    # same line. Match the exact marker either standalone or with that prefix.
    foreach($marker in @('phase11a_intent_persisted_before_synthetic_dispatch=1','phase11a_reopened_journal_pair_verified=1','phase11a_restart_replay_denied=1','phase11a_interrupted_intent_blocks_restart=1','phase11a_synthetic_journal_fixture_verified=1')){
        if(@($r.Lines|Where-Object {$_ -ceq $marker -or $_ -ceq ('test '+$ownerTest+' ... '+$marker)}).Count -ne 1){throw "Missing journal marker: $marker"}
    }
    $journal=Verify-SyntheticJournal;Checkpoint 'journal-verified' $journal;$report.owner_journal_fixture_verified=$true
    $candidateAfter=@(Candidate-Records $candidate|Sort-Object path)
    Assert-RecordEquality $candidateRecords $candidateAfter 'Final candidate'
    $report.candidate_sources_after=$true
    Checkpoint 'candidate-after' ([ordered]@{count=$candidateAfter.Count;all_paths_and_hashes_match=$true})
    Assert-Kit;Review-10E '10e-after';$report.review_after=$true
    $after=Parent-Snapshot;Checkpoint 'parent-after' $after
    if((ConvertTo-Json -InputObject $before -Depth 12 -Compress) -cne (ConvertTo-Json -InputObject $after -Depth 12 -Compress)){throw 'Prior source or evidence changed.'}
    $report.parent_after_unchanged=$true
    $report.status='PHASE_11A_BOUNDED_CONTROLLER_SECURITY_PASSED_PENDING_REVIEW'
}catch{
    $report.error=$_.Exception.Message;Write-Warning ("Phase 11A stopped: "+$report.error);Write-Warning ("Location: "+$_.InvocationInfo.PositionMessage)
}finally{
    foreach($k in @('GIT_NO_LAZY_FETCH','GIT_TERMINAL_PROMPT','GIT_CONFIG_NOSYSTEM','GIT_CONFIG_GLOBAL','DAKZO_PHASE11A_RUN')){Remove-Item "Env:$k" -ErrorAction SilentlyContinue}
}
# Independent finalization after the qualification try/catch. Checkpoints and
# raw logs are already durable even if the final report or ZIP fails.
try{
    Checkpoint 'phase11a-report' $report
    Write-Host "phase11a_report=$(Join-Path $evidence 'phase11a-report.json')"
    Write-Host "phase11a_report_sha256=$(Get-Sha (Join-Path $evidence 'phase11a-report.json'))"
}catch{Write-Warning ("FINALIZATION_FAILED: "+$_.Exception.Message);throw 'Final report not verified. Preserve checkpoints; no retry or acceptance.'}
try{
    $share=Join-Path (Join-Path $env:USERPROFILE 'Downloads') ('DAKZO-Phase11A-v2-evidence-'+$nonce+'.zip')
    if(Test-Path -LiteralPath $share){throw 'Evidence ZIP collision.'}
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    [IO.Compression.ZipFile]::CreateFromDirectory($evidence,$share,[IO.Compression.CompressionLevel]::Optimal,$false)
    Write-Host "phase11a_share_zip=$share";Write-Host "phase11a_share_zip_sha256=$(Get-Sha $share)"
}catch{Write-Warning ("Evidence ZIP failed; use retained evidence directory. "+$_.Exception.Message)}
Write-Host "Status: $($report.status)"
if($report.status -cne 'PHASE_11A_BOUNDED_CONTROLLER_SECURITY_PASSED_PENDING_REVIEW'){throw 'Phase 11A did not qualify. Preserve run; send output and evidence, do not rerun automatically.'}
