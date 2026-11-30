# Phase 11D: bounded performance and usability qualification. Windows PowerShell 5.1.
[CmdletBinding()]
param([Parameter(Mandatory=$true)][switch]$QualifyConfirmed)
Set-StrictMode -Version Latest
$ErrorActionPreference='Stop'
if(!$QualifyConfirmed){throw 'Explicit confirmation of fixed disposable performance tests required.'}
if($env:OS -cne 'Windows_NT'){throw 'Windows qualification required.'}
$identity=[Security.Principal.WindowsIdentity]::GetCurrent()
$principal=New-Object Security.Principal.WindowsPrincipal($identity)
if($principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)){throw 'Use ordinary non-elevated PowerShell.'}
if(Get-Process -Name 'dakzo-foundation','dakzo_foundation*','dakzo_phase10d','broker' -ErrorAction SilentlyContinue){throw 'Close DAKZO and any previous qualification. Do not overlap runs.'}
if(@(Get-ChildItem Env: | Where-Object {$_.Name -match '^(GIT_|DAKZO_|RUSTC$|RUSTC_WRAPPER$|RUSTC_WORKSPACE_WRAPPER$|RUSTFLAGS$|CARGO_ENCODED_RUSTFLAGS$|CARGO_BUILD_RUSTC$|CARGO_TARGET_DIR$|NODE_OPTIONS$|NODE_PATH$|NPM_CONFIG_)'}).Count){throw 'Inherited execution overrides detected; use fresh ordinary PowerShell.'}
$kit=(Resolve-Path -LiteralPath $PSScriptRoot).Path
$acceptedRun='1264cb6b32c54e919a95c91128be15a9'
$acceptedReport='bf8c1a029c56ee8d2a811263df31a701522b53eb62ca72c84e4a6f637bcaa08a'
$acceptedZipHash='c9878041661ecd9d1e54dc6685c3f26aaffd50bc2f4e891735e7c8fcad701df0'
$accepted11cRun='a3ce350d57be4ddd8bb7a25ce371652f'
$accepted11cReport='4c15568e3a1e294356e0d9c5de0f1b578a1ecb399ed98ad96346783b6fc0b530'
$accepted11cZipHash='dafe42094940e20d662a7146b5bba5cfdc933f222ad007d98e703699caa8811d'

$pins=[ordered]@{
    'accepted-10f-evidence.json'='91b13176e399864ee9425ab26348a1ee1b48e7dd9eb1c6123c235283f02b3783'
    'accepted-11a-parent.json'='855b6e8c67defc0f5a520e2033698a8ee7a362c1986da0299315acb8347fda31'
    'accepted-11b-evidence.json'='7ad93a15c4a243394e172ba71d7aee851f8941a76ff72f9f9b3ff01d9230dcdc'
    'accepted-11b-review.json'='54cc0f95bb0a9e25ecc6b90d9838c9268564cd6ebab88f83de5aeeef636983da'
    'accepted-11b-source.json'='80a914230b1f752016ab16c49efd415d6e2a1e54a76512a020f5a406820789e0'
    'accepted-11c-evidence.json'='5aa9755f4b8ae1de22f1a03e57748f78a91c318020ca04b165f6872214b5fb71'
    'accepted-11c-review.json'='04d9cd21408afd1b592c360181ecf7d97e8822fffa118be43a63e24a031b9e82'
    'accepted-11c-source.json'='18959c7b7005c0128e60059d0afcf23500c40254e0255a285dfb302b3f1aaca5'
    'accepted-11c-tests.json'='6f20846ff553cc80e87a83972467d005c28fe14dd156ddd193bc2602ed5cbe1a'
    'accepted-source-manifest.json'='ff26bccb6e35900dbaa3e16de62d9f0691b3bf99e224e72f746384e24a855eeb'
    'candidate-manifest.json'='5e1d50ec7648f7d233f84094c8b4e7a86a30a612810b673d20e23599b118abb2'
    'expected-tests.json'='e810da7b1043a6f5912762e5b19de0f0a0f19bacd338d1710dedac08c2bd5d68'
    'frontend-patch.json'='3f61ac1a3970dba299f06e74295c1e506cc0bafc2586d35f04a053f62166dcd2'
    'overlay/src/status-poll.ts'='0136de1220f0c585f51a0dcd4f6a915c0301552a724c89527bd086e505e4a350'
    'overlay/src-tauri/src/controller.rs'='ab5d0e27a46e6e87d5b371bfcc14f22b2b9e8e2600f07dc1f2cd13047334d6d7'
    'overlay/src-tauri/src/main.rs'='06c45e20cea57d563aee6ceb683f51e2be3fed2431f6dfafdea66448220c02cb'
    'overlay/src-tauri/src/performance11d.rs'='67f05367fe440a11ce3ec86944d5ab1a9f9ccc0f538eef14434b89c8886eeef7'
    'previous-failed-run.json'='6d8617a56832328c242710f5e95c1b81f0cf322593f11648a7af06755f042326'
    'previous-v2-failed-run.json'='1fc25b85d7887c12996d22b852210e8e3a6da08cb9a98751e1ae7d61e1aa9e43'
    'qualification/status-poll.test.mjs'='f9f7798b6a95958171db3e45a596ee4a265b292f93811c9a7cf5950d170b3013'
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
    Write-Host "phase11d_checkpoint=$Name,$h"
}
function Quote([string]$s){if($s -match '["\r\n]' -or $s.EndsWith('\')){throw 'Unsupported trusted path.'};return ('"'+$s+'"')}
function Invoke-Process([string]$Exe,[string]$Arguments,[string]$Directory,[string]$Name,[int]$Seconds){
    Assert-Plain $Exe $false;Assert-Plain $Directory $true
    $stdout=Join-Path $evidence ($Name+'.stdout.log');$stderr=Join-Path $evidence ($Name+'.stderr.log')
    if((Test-Path -LiteralPath $stdout) -or (Test-Path -LiteralPath $stderr)){throw 'Log collision.'}
    Write-Host "phase11d_start=$Name"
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
    Write-Host "phase11d_exit=$Name,$code"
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
if($review.run_id -cne $acceptedRun -or $review.qualification_report_sha256 -cne $acceptedReport -or $review.evidence_zip_sha256 -cne $acceptedZipHash -or $review.status -cne 'PHASE_11B_BOUNDED_CONTAINED_WORKFLOW_ACCEPTED_OFFLINE_REVIEW' -or @($oldSource.files).Count -ne 106 -or @($oldInventory.files).Count -ne 86 -or @($newSource.files).Count -ne 108 -or @($tests.tests).Count -ne 318 -or @($newSource.overlay).Count -ne 5){throw 'Pinned parent or candidate schema differs.'}
$old11cStage=Join-Path $temp ('D11C-'+$accepted11cRun);Assert-Plain $old11cStage $true
$old11cCandidate=Join-Path $old11cStage 'candidate';Assert-Plain $old11cCandidate $true
$old11cEvidence=Join-Path $app ('phase11c-recovery-lab\'+$accepted11cRun);Assert-Plain $old11cEvidence $true
$old11cZip=Join-Path $downloads ('DAKZO-Phase11C-evidence-'+$accepted11cRun+'.zip');Assert-Plain $old11cZip $false
$old11cSource=[IO.File]::ReadAllText((Plain-Relative $kit 'accepted-11c-source.json'))|ConvertFrom-Json
$old11cInventory=[IO.File]::ReadAllText((Plain-Relative $kit 'accepted-11c-evidence.json'))|ConvertFrom-Json
$old11cReview=[IO.File]::ReadAllText((Plain-Relative $kit 'accepted-11c-review.json'))|ConvertFrom-Json
$old11cTests=[IO.File]::ReadAllText((Plain-Relative $kit 'accepted-11c-tests.json'))|ConvertFrom-Json
if($old11cReview.run_id -cne $accepted11cRun -or $old11cReview.status -cne 'PHASE_11C_BOUNDED_RECOVERY_ACCEPTED_OFFLINE_REVIEW' -or $old11cReview.qualification_report_sha256 -cne $accepted11cReport -or $old11cReview.evidence_zip_sha256 -cne $accepted11cZipHash -or @($old11cSource.files).Count -ne 106 -or @($old11cInventory.files).Count -ne 104 -or @($old11cTests.tests).Count -ne 312){throw 'Phase 11C accepted parent differs.'}
function Verify-Parent {
    if((Get-Sha $old11cZip) -cne $accepted11cZipHash){throw 'Accepted Phase 11C ZIP differs.'}
    Assert-RecordEquality $old11cSource.files @(Candidate-Records $old11cCandidate) 'Accepted 11C candidate'
    Assert-RecordEquality $old11cInventory.files @(Candidate-Records $old11cEvidence) 'Accepted 11C evidence'
    if((Get-Sha (Plain-Relative $old11cEvidence 'phase11c-report.json')) -cne $accepted11cReport){throw 'Accepted 11C report differs.'}
    Verify-NamedTests (Plain-Relative $old11cEvidence 'candidate-registration.stdout.log') (Plain-Relative $old11cEvidence 'candidate-regression.stdout.log') $old11cTests
    Write-Host 'phase11d_parent_11c_candidate_verified=106/106';Write-Host 'phase11d_parent_11c_evidence_verified=104/104';Write-Host 'phase11d_parent_11c_regression_verified=245/245'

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
    Write-Host 'phase11d_previous_failed_evidence_verified=157/157'
    Write-Host 'phase11d_parent_11b_candidate_verified=106/106'
    Write-Host 'phase11d_parent_11b_evidence_verified=86/86'
    Write-Host 'phase11d_earlier_parent_inventories_verified=1'
}
function Verify-Candidate {Assert-RecordEquality $newSource.files @(Candidate-Records $candidate) 'Phase 11D candidate';Write-Host 'phase11d_candidate_verified=108/108'}

function Apply-FrontendPatch([string]$Source,[string]$Destination,$Overlay){
    $p=[IO.File]::ReadAllText((Plain-Relative $kit 'frontend-patch.json'))|ConvertFrom-Json
    if($p.schema -ne 1 -or $p.path -cne 'src/main.tsx' -or $p.pre_sha256 -cne $Overlay.expected_base_sha256 -or $p.post_sha256 -cne $Overlay.sha256 -or $p.post_bytes -ne $Overlay.bytes -or @($p.patches).Count -ne 11){throw 'Frontend patch schema differs.'}
    if((Get-Sha $Source) -cne $p.pre_sha256){throw 'Frontend preimage differs.'}
    $text=[IO.File]::ReadAllText($Source,[Text.UTF8Encoding]::new($false,$true))
    foreach($edit in $p.patches){
        if($edit.kind -ceq 'replace'){
            $anchor=[string]$edit.from;$start=$text.IndexOf($anchor,[StringComparison]::Ordinal)
            if($start -lt 0 -or $start -ne $text.LastIndexOf($anchor,[StringComparison]::Ordinal)){throw 'Frontend replace anchor missing or ambiguous.'}
            $length=$anchor.Length
        }elseif($edit.kind -ceq 'span'){
            $a=[string]$edit.start;$b=[string]$edit.end;$start=$text.IndexOf($a,[StringComparison]::Ordinal);$end=$text.IndexOf($b,[StringComparison]::Ordinal)
            if($start -lt 0 -or $end -le $start -or $start -ne $text.LastIndexOf($a,[StringComparison]::Ordinal) -or $end -ne $text.LastIndexOf($b,[StringComparison]::Ordinal)){throw 'Frontend span anchor missing or ambiguous.'}
            $length=$end-$start
        }else{throw 'Unknown frontend patch mode.'}
        $text=$text.Remove($start,$length).Insert($start,[string]$edit.to)
    }
    if((Get-BodyHash $text) -cne $p.post_sha256 -or [Text.Encoding]::UTF8.GetByteCount($text) -ne $p.post_bytes){throw 'Frontend postimage differs.'}
    Save-NewText $Destination $text
}
function Verify-Metrics {
    $lab=Join-Path $stage 'lab';Assert-Plain $lab $true
    $records=@(Candidate-Records $lab);if($records.Count -ne 3 -or (@($records.path|Sort-Object) -join ',') -cne 'metrics.json,performance.sqlite,rows.json'){throw 'Unexpected benchmark evidence inventory.'}
    $metrics=Plain-Relative $lab 'metrics.json';$m=[IO.File]::ReadAllText($metrics)|ConvertFrom-Json
    if($m.schema -ne 1 -or $m.run_id -cne $nonce -or $m.plan_sha256 -cne $planHash -or $m.task_records -ne 20000 -or $m.foreign_records -ne 1 -or $m.rows_returned -ne 100 -or $m.samples_per_variant -ne 40 -or !$m.read_only_measurements -or !$m.stop_latched -or $m.dispatch_allowed -or $m.production_effects -or $m.database_integrity -cne 'ok' -or $m.foreign_key_violations -ne 0){throw 'Benchmark scope or postconditions differ.'}
    foreach($variant in @($m.baseline,$m.optimized)){
        foreach($name in @('vm_steps','sorts','elapsed_us')){if(@($variant.$name).Count -ne 40){throw 'Incomplete benchmark sample series.'};foreach($x in $variant.$name){if($x -lt 0){throw 'Invalid benchmark sample.'}}}
        if(@($variant.vm_steps|Where-Object {$_ -le 0}).Count){throw 'Invalid VM work sample.'}
    }
    if(@($m.baseline.sorts|Where-Object {$_ -le 0}).Count -or @($m.optimized.sorts|Where-Object {$_ -ne 0}).Count -or @($m.optimized.plan|Where-Object {$_ -clike '*tasks_recent_11d*'}).Count -lt 1 -or @($m.optimized.plan|Where-Object {$_ -clike '*TEMP B-TREE*'}).Count){throw 'Sort/index work differs.'}
    $slow=[int64](($m.baseline.vm_steps|Measure-Object -Minimum).Minimum);$fast=[int64](($m.optimized.vm_steps|Measure-Object -Maximum).Maximum)
    if($fast*4 -gt $slow){throw 'Measured VM work reduction below 75 percent.'}
    if($m.poll.cycles -ne 100 -or $m.poll.baseline_requests -ne 600 -or $m.poll.baseline_replies -ne 600 -or $m.poll.batch_requests -ne 100 -or $m.poll.batch_replies -ne 100 -or $m.poll.batch_bytes -le 0 -or $m.poll.batch_bytes -ge $m.poll.baseline_bytes -or @($m.poll.baseline_us).Count -ne 100 -or @($m.poll.batch_us).Count -ne 100){throw 'Framed poll results differ.'}
    $rows=Plain-Relative $lab 'rows.json';if((Get-Sha $rows) -cne $m.rows_sha256){throw 'Task result hash mismatch.'}
    $values=[IO.File]::ReadAllText($rows)|ConvertFrom-Json;if(@($values).Count -ne 100){throw 'Task result count mismatch.'}
    for($i=0;$i -lt 100;$i++){$id=('{0:x8}-0000-4000-8000-000000000000' -f (19999-$i));if($values[$i].id -cne $id -or $values[$i].state -cne 'BLOCKED' -or $values[$i].version -ne 2 -or $values[$i].blocker -cne 'IMPLEMENTATION_AND_CONTAINMENT_GATES_OPEN'){throw 'Task ordering, scope or state differs.'}}
    $db=Plain-Relative $lab 'performance.sqlite';if((Get-Item -LiteralPath $db).Length -lt 4096 -or (Get-Item -LiteralPath $db).Length -gt 32MB){throw 'Database evidence size differs.'}
    Checkpoint 'metrics-verified' ([ordered]@{task_records=20000;foreign_records=1;rows_returned=100;baseline_min_vm_steps=$slow;optimized_max_vm_steps=$fast;baseline_poll_requests=600;batch_poll_requests=100;metrics_sha256=(Get-Sha $metrics);rows_sha256=(Get-Sha $rows);database_sha256=(Get-Sha $db);wall_clock_timings_informational=$true})
    Write-Host "phase11d_vm_steps_baseline_min=$slow";Write-Host "phase11d_vm_steps_optimized_max=$fast";Write-Host 'phase11d_poll_requests=600/100'
}
function Copy-TreeEvidence([string]$From,[string]$Name,[int]$MaxFiles,[int64]$MaxBytes){
    if(!(Test-Path -LiteralPath $From)){return}
    $dest=Join-Path $evidence $Name;New-PlainDirectory $dest
    $records=@(Candidate-Records $From);if($records.Count -gt $MaxFiles -or ($records|Measure-Object bytes -Sum).Sum -gt $MaxBytes){throw 'Share evidence exceeds bound.'}
    foreach($r in $records){Copy-Pinned (Plain-Relative $From $r.path) (New-RelativeFilePath $dest $r.path)}
    Assert-RecordEquality $records @(Candidate-Records $dest) "$Name copy"
    Checkpoint ($Name+'-inventory') ([ordered]@{schema=1;run_id=$nonce;files=$records})
}
$nonce=[Guid]::NewGuid().ToString('N')
$base=Join-Path $app 'phase11d-performance-lab';if(!(Test-Path -LiteralPath $base)){New-PlainDirectory $base};Assert-Plain $base $true
$stage=Join-Path $temp ('D11D-'+$nonce);$evidence=Join-Path $base $nonce
New-PlainDirectory $stage;New-PlainDirectory $evidence
$candidate=Join-Path $stage 'candidate';$target=Join-Path $stage 'target';$frontend=Join-Path $stage 'frontend-build';$uiSmoke=Join-Path $stage 'ui-smoke'
New-PlainDirectory $candidate;New-PlainDirectory $target;New-PlainDirectory $frontend;New-PlainDirectory $uiSmoke
$report=[ordered]@{schema=1;candidate='phase11d-bounded-performance-usability-v1';run_id=$nonce;status='PHASE_11D_FAILED_OR_INCONCLUSIVE';accepted_11c_report_sha256=$accepted11cReport;accepted_11c_review_sha256=(Get-Sha (Plain-Relative $kit 'accepted-11c-review.json'));accepted_11c_evidence_zip_sha256=$accepted11cZipHash;runner_sha256=(Get-Sha $PSCommandPath);parents_before=$false;parents_after=$false;candidate_verified=$false;registered=0;ordinary_passed=0;ignored=0;frontend_typecheck_passed=$false;frontend_build_passed=$false;ui_poll_tests_passed=0;owner_test_passed=$false;metrics_verified=$false;test_executable_sha256=$null;plan_sha256=$null;production_effects_authorized=$false;live_webview_qualified=$false;production_latency_qualified=$false;error=$null}
Write-Host "phase11d_run_id=$nonce";Write-Host "phase11d_stage=$stage";Write-Host "phase11d_evidence=$evidence"
Checkpoint 'initial' $report
try{
    Verify-Parent;$report.parents_before=$true
    $overlayByPath=@{};foreach($r in $newSource.overlay){if($overlayByPath.ContainsKey($r.path)){throw 'Duplicate overlay'};$overlayByPath[$r.path]=$r}
    foreach($r in $old11cSource.files){
        $src=Plain-Relative $old11cCandidate $r.path;$dest=New-RelativeFilePath $candidate $r.path
        if($overlayByPath.ContainsKey($r.path)){
            $o=$overlayByPath[$r.path];if($o.expected_base_sha256 -cne $r.sha256 -or (Get-Sha $src) -cne $r.sha256){throw 'Overlay preimage differs.'}
            if($o.mode -ceq 'patch'){Apply-FrontendPatch $src $dest $o}
            elseif($o.mode -ceq 'replace'){Copy-Pinned (Plain-Relative $kit ('overlay/'+$r.path)) $dest}
            else{throw 'Unexpected existing overlay mode.'}
        }else{Copy-Pinned $src $dest}
    }
    foreach($o in @($newSource.overlay|Where-Object {$_.mode -ceq 'add'})){
        if($null -ne $o.expected_base_sha256){throw 'Unexpected addition preimage.'}
        Copy-Pinned (Plain-Relative $kit ('overlay/'+$o.path)) (New-RelativeFilePath $candidate $o.path)
    }
    Verify-Candidate
    foreach($n in @('candidate-manifest.json','expected-tests.json','accepted-11c-review.json','frontend-patch.json')){Copy-Pinned (Plain-Relative $kit $n) (Join-Path $evidence $n)}
    # Save exact changed source for independent offline review.
    $qualifiedSource=Join-Path $evidence 'qualified-source';New-PlainDirectory $qualifiedSource
    foreach($o in $newSource.overlay){Copy-Pinned (Plain-Relative $candidate $o.path) (New-RelativeFilePath $qualifiedSource $o.path)}
    Assert-RecordEquality $newSource.overlay @(Candidate-Records $qualifiedSource) 'Changed source evidence'
    # Build only the exact UI source in an isolated tree. No package lifecycle scripts or online install.
    $uiFiles=@('package.json','package-lock.json','tsconfig.json','index.html','src/main.tsx','src/style.css','src/status-poll.ts')
    foreach($n in $uiFiles){Copy-Pinned (Plain-Relative $candidate $n) (New-RelativeFilePath $frontend $n)}
    $node=(Get-Command node.exe -CommandType Application -ErrorAction Stop|Select-Object -First 1).Source
    $npmCmd=(Get-Command npm.cmd -CommandType Application -ErrorAction Stop|Select-Object -First 1).Source
    $npm=Join-Path (Split-Path -Parent $npmCmd) 'node_modules\npm\bin\npm-cli.js';Assert-Plain $npm $false
    $version=Invoke-Process $node '--version' $frontend 'node-version' 30;if($version.Code -ne 0){throw 'Node version discovery failed.'}
    $npmResult=Invoke-Process $node ((Quote $npm)+' ci --offline --ignore-scripts --no-audit --no-fund --update-notifier=false') $frontend 'frontend-install-offline' 900
    if($npmResult.Code -ne 0){throw 'Offline locked UI dependency install failed. No online fallback; preserve evidence.'}
    foreach($n in $uiFiles){if((Get-Sha (Plain-Relative $frontend $n)) -cne (Get-Sha (Plain-Relative $candidate $n))){throw 'UI source changed during dependency install.'}}
    $tsc=Plain-Relative $frontend 'node_modules/typescript/bin/tsc';$vite=Plain-Relative $frontend 'node_modules/vite/bin/vite.js'
    $type=Invoke-Process $node ((Quote $tsc)+' --noEmit') $frontend 'frontend-typecheck' 180;if($type.Code -ne 0){throw 'Full frontend typecheck failed.'};$report.frontend_typecheck_passed=$true
    $build=Invoke-Process $node ((Quote $vite)+' build') $frontend 'frontend-build' 180;if($build.Code -ne 0){throw 'Full frontend build failed.'}
    $dist=Join-Path $frontend 'dist';$null=Plain-Relative $dist 'index.html';$built=@(Candidate-Records $dist);if(@($built|Where-Object {$_.path -cmatch '^assets/[^/]+\.js$'}).Count -lt 1){throw 'No frontend JavaScript artifact.'};$report.frontend_build_passed=$true
    foreach($n in $uiFiles){if((Get-Sha (Plain-Relative $frontend $n)) -cne (Get-Sha (Plain-Relative $candidate $n))){throw 'UI source changed during build.'}}
    Save-NewText (Join-Path $uiSmoke 'package.json') '{"type":"module"}'
    Copy-Pinned (Plain-Relative $kit 'qualification/status-poll.test.mjs') (Join-Path $uiSmoke 'status-poll.test.mjs')
    $compile=Invoke-Process $node ((Quote $tsc)+' --strict --target ES2022 --module ES2022 --skipLibCheck --outDir '+(Quote $uiSmoke)+' '+(Quote (Plain-Relative $frontend 'src/status-poll.ts'))) $frontend 'ui-poll-test-compile' 180;if($compile.Code -ne 0){throw 'Polling test module compilation failed.'}
    $ui=Invoke-Process $node (Quote (Plain-Relative $uiSmoke 'status-poll.test.mjs')) $uiSmoke 'ui-poll-tests' 60
    Require-Line $ui 'phase11d_ui_poll_tests=6/6'
    foreach($case in @('one-request-no-overlap','busy-or-stopping-skips','stop-invalidates-delayed-success','start-invalidates-delayed-error','current-error-clears-and-next-read-recovers','pending-at-arrival-rejects-response')){Require-Line $ui "phase11d_ui_case=$case,pass=1"}
    $report.ui_poll_tests_passed=6;Copy-TreeEvidence $dist 'frontend-dist' 30 16MB
    Copy-Pinned (Plain-Relative $uiSmoke 'status-poll.js') (Join-Path $evidence 'status-poll.js')
    Verify-Candidate
    $cargo=(Get-Command cargo.exe -CommandType Application -ErrorAction Stop|Select-Object -First 1).Source
    $a=Get-Item -LiteralPath $candidate;while($null -ne $a){foreach($n in @('config','config.toml')){if(Test-Path -LiteralPath (Join-Path $a.FullName ('.cargo\'+$n))){throw 'Unexpected ancestor Cargo config. Preserve evidence.'}};$a=$a.Parent}
    $argsBase='test --locked --offline --manifest-path '+(Quote (Join-Path $candidate 'src-tauri\Cargo.toml'))+' --target-dir '+(Quote $target)+' --bin dakzo-foundation'
    $listing=Invoke-Process $cargo ($argsBase+' -- --list') $candidate 'candidate-registration' 3600;Require-Line $listing '318 tests, 0 benchmarks'
    $binary=Get-TestBinary $listing;$binaryHash=Get-Sha $binary;$report.test_executable_sha256=$binaryHash
    $reg=Invoke-Process $cargo ($argsBase+' -- --test-threads=1') $candidate 'candidate-regression' 3600
    if($reg.Code -ne 0 -or (Get-Sha (Get-TestBinary $reg)) -cne $binaryHash -or (Get-Sha $binary) -cne $binaryHash){throw 'Candidate regression failed or binary changed.'}
    Verify-NamedTests (Plain-Relative $evidence 'candidate-registration.stdout.log') (Plain-Relative $evidence 'candidate-regression.stdout.log');$report.registered=318;$report.ordinary_passed=250;$report.ignored=68
    Checkpoint 'regression-verified' ([ordered]@{registered=318;ordinary_passed=250;ignored=68;test_executable_sha256=$binaryHash;all_named_outcomes_verified=$true})
    Verify-Candidate;Verify-Parent
    $plan=[ordered]@{schema=1;run_id=$nonce;scope='fixed-disposable-performance-tests-only';parent_report_sha256=$accepted11cReport;records=20000;samples=40;test_executable_sha256=$binaryHash;owner_confirmed=$true}
    $planFile=Join-Path $stage 'owner-plan.json';Save-NewText $planFile (ConvertTo-Json -InputObject $plan -Depth 5);$planHash=Get-Sha $planFile;$report.plan_sha256=$planHash
    Copy-Pinned $planFile (Join-Path $evidence 'owner-plan.json')
    Checkpoint 'execution-intent' ([ordered]@{run_id=$nonce;plan_sha256=$planHash;test_executable_sha256=$binaryHash;no_general_dispatch=$true})
    $env:DAKZO_11D_RUN=$nonce;$env:DAKZO_11D_PLAN_SHA256=$planHash
    try{$owner=Invoke-Process $binary 'performance11d::tests::phase11d_owner_performance --ignored --exact --nocapture --test-threads=1' (Join-Path $candidate 'src-tauri') 'owner-performance' 660}
    finally{Remove-Item Env:DAKZO_11D_RUN,Env:DAKZO_11D_PLAN_SHA256 -ErrorAction SilentlyContinue}
    if($owner.Code -ne 0 -or @($owner.Lines|Where-Object {$_ -cmatch '^test result: ok\. 1 passed; 0 failed; 0 ignored; 0 measured; 317 filtered out;'}).Count -ne 1){throw 'Owner performance qualification failed or inconclusive.'}
    Require-Line $owner 'phase11d_owner_performance_verified=1';Require-Line $owner 'phase11d_poll_frames=600/100';$report.owner_test_passed=$true
    Verify-Metrics;$report.metrics_verified=$true
    if((Get-Sha $binary) -cne $binaryHash -or (Get-Sha $planFile) -cne $planHash){throw 'Test executable or plan changed.'}
    Verify-Candidate;Verify-Parent;$report.parents_after=$true;$report.candidate_verified=$true
    $report.status='PHASE_11D_BOUNDED_PERFORMANCE_USABILITY_PASSED_PENDING_REVIEW'
}catch{$report.error=$_.Exception.Message;Write-Warning ('Phase 11D stopped: '+$report.error);Write-Warning $_.InvocationInfo.PositionMessage}
try{Copy-TreeEvidence (Join-Path $stage 'lab') 'performance-fixture' 20 64MB}catch{$report.status='PHASE_11D_FAILED_OR_INCONCLUSIVE';$report.error='Evidence copy failed: '+$_.Exception.Message;Write-Warning $report.error}
Checkpoint 'phase11d-report' $report
$share=Join-Path $downloads ('DAKZO-Phase11D-evidence-'+$nonce+'.zip')
try{if(Test-Path -LiteralPath $share){throw 'ZIP collision.'};Add-Type -AssemblyName System.IO.Compression.FileSystem;[IO.Compression.ZipFile]::CreateFromDirectory($evidence,$share,[IO.Compression.CompressionLevel]::Optimal,$false);Write-Host "phase11d_share_zip=$share";Write-Host "phase11d_share_zip_sha256=$(Get-Sha $share)"}catch{Write-Warning ('Evidence ZIP creation failed; preserve evidence directory: '+$_.Exception.Message);throw}
Write-Host "Status: $($report.status)"
if($report.status -ceq 'PHASE_11D_FAILED_OR_INCONCLUSIVE'){throw 'Phase 11D stopped. Preserve run and evidence. Do not rerun automatically.'}
