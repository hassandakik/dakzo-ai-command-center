# Phase 11E: bounded security audit qualification. Windows PowerShell 5.1.
[CmdletBinding()]
param([Parameter(Mandatory=$true)][switch]$QualifyConfirmed)
Set-StrictMode -Version Latest
$ErrorActionPreference='Stop'
if(!$QualifyConfirmed){throw 'Explicit confirmation of fixed disposable security tests required.'}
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
    'accepted-11d-evidence.json'='6f6875953c88dbc4a4db0373073be4b02ab7c92956dfd8fffe431a5de77c709a'
    'accepted-11d-review.json'='2705594da696d1ca78a3a42a93bdee91774401de4e24d031bfb282e74911674e'
    'accepted-11d-source.json'='5e1d50ec7648f7d233f84094c8b4e7a86a30a612810b673d20e23599b118abb2'
    'accepted-11d-tests.json'='e810da7b1043a6f5912762e5b19de0f0a0f19bacd338d1710dedac08c2bd5d68'
    'accepted-source-manifest.json'='ff26bccb6e35900dbaa3e16de62d9f0691b3bf99e224e72f746384e24a855eeb'
    'candidate-manifest.json'='7951286024609cdbecbb752f67dce573ca69096c81f063ec0a9d146fb863ee6f'
    'expected-tests.json'='0a478af7a996a4d82f5ea74a61f0283f7f07d5f545bef5837e77f759ba251ca7'
    'offline-build-review.json'='3b922263d35673d2490c13daac0dfec44b33904ada8bb621e66d8530b72a5dbd'
    'overlay/src-tauri/src/controller.rs'='b02b55e599908f0fad92dc6e4076c9e2b9e9be0d17f9a48142315ad1e3d10b49'
    'overlay/src-tauri/src/security11a.rs'='4cdff03dbb3be53ba8c3217290486915607548d86be47f66c3d10e7d56c09091'
    'parent-archives/DAKZO-Phase11B-evidence-1264cb6b32c54e919a95c91128be15a9.zip'='c9878041661ecd9d1e54dc6685c3f26aaffd50bc2f4e891735e7c8fcad701df0'
    'parent-archives/DAKZO-Phase11C-evidence-a3ce350d57be4ddd8bb7a25ce371652f.zip'='dafe42094940e20d662a7146b5bba5cfdc933f222ad007d98e703699caa8811d'
    'parent-archives/DAKZO-Phase11D-evidence-5eecc3e866ae49e3b45345f225a966b5.zip'='f69d81fdd874a10bc4625f0984c322e0640608643b82b918f922012426cf6983'
    'previous-failed-run.json'='6d8617a56832328c242710f5e95c1b81f0cf322593f11648a7af06755f042326'
    'previous-v2-failed-run.json'='1fc25b85d7887c12996d22b852210e8e3a6da08cb9a98751e1ae7d61e1aa9e43'
    'qualification/live-pipe-audit.mjs'='4186772e89262aabeaabaa5f0c9d7b970742bd4d09d199643383ee947657dcba'
    'qualification/status-poll.test.mjs'='f9f7798b6a95958171db3e45a596ee4a265b292f93811c9a7cf5950d170b3013'
    'security-audit-notes.json'='c4e48026c4a1179b51ce0878d915497743e15ee753ffa487e8fd1bc77b7bd992'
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
    Write-Host "phase11e_checkpoint=$Name,$h"
}
function Quote([string]$s){if($s -match '["\r\n]' -or $s.EndsWith('\')){throw 'Unsupported trusted path.'};return ('"'+$s+'"')}
function Invoke-Process([string]$Exe,[string]$Arguments,[string]$Directory,[string]$Name,[int]$Seconds){
    Assert-Plain $Exe $false;Assert-Plain $Directory $true
    $stdout=Join-Path $evidence ($Name+'.stdout.log');$stderr=Join-Path $evidence ($Name+'.stderr.log')
    if((Test-Path -LiteralPath $stdout) -or (Test-Path -LiteralPath $stderr)){throw 'Log collision.'}
    Write-Host "phase11e_start=$Name"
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
    Write-Host "phase11e_exit=$Name,$code"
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
$oldZip=Join-Path (Join-Path $kit 'parent-archives') ('DAKZO-Phase11B-evidence-'+$acceptedRun+'.zip');Assert-Plain $oldZip $false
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
if($review.run_id -cne $acceptedRun -or $review.qualification_report_sha256 -cne $acceptedReport -or $review.evidence_zip_sha256 -cne $acceptedZipHash -or $review.status -cne 'PHASE_11B_BOUNDED_CONTAINED_WORKFLOW_ACCEPTED_OFFLINE_REVIEW' -or @($oldSource.files).Count -ne 106 -or @($oldInventory.files).Count -ne 86 -or @($newSource.files).Count -ne 108 -or @($tests.tests).Count -ne 326 -or @($newSource.overlay).Count -ne 2){throw 'Pinned parent or candidate schema differs.'}
$old11cStage=Join-Path $temp ('D11C-'+$accepted11cRun);Assert-Plain $old11cStage $true
$old11cCandidate=Join-Path $old11cStage 'candidate';Assert-Plain $old11cCandidate $true
$old11cEvidence=Join-Path $app ('phase11c-recovery-lab\'+$accepted11cRun);Assert-Plain $old11cEvidence $true
$old11cZip=Join-Path (Join-Path $kit 'parent-archives') ('DAKZO-Phase11C-evidence-'+$accepted11cRun+'.zip');Assert-Plain $old11cZip $false
$old11cSource=[IO.File]::ReadAllText((Plain-Relative $kit 'accepted-11c-source.json'))|ConvertFrom-Json
$old11cInventory=[IO.File]::ReadAllText((Plain-Relative $kit 'accepted-11c-evidence.json'))|ConvertFrom-Json
$old11cReview=[IO.File]::ReadAllText((Plain-Relative $kit 'accepted-11c-review.json'))|ConvertFrom-Json
$old11cTests=[IO.File]::ReadAllText((Plain-Relative $kit 'accepted-11c-tests.json'))|ConvertFrom-Json
if($old11cReview.run_id -cne $accepted11cRun -or $old11cReview.status -cne 'PHASE_11C_BOUNDED_RECOVERY_ACCEPTED_OFFLINE_REVIEW' -or $old11cReview.qualification_report_sha256 -cne $accepted11cReport -or $old11cReview.evidence_zip_sha256 -cne $accepted11cZipHash -or @($old11cSource.files).Count -ne 106 -or @($old11cInventory.files).Count -ne 104 -or @($old11cTests.tests).Count -ne 312){throw 'Phase 11C accepted parent differs.'}
$accepted11dRun='5eecc3e866ae49e3b45345f225a966b5'
$accepted11dReport='516e981ec8aaf53a3345474d1e09d8171d4a8747018f6fb038ad418a985768c2'
$accepted11dZipHash='f69d81fdd874a10bc4625f0984c322e0640608643b82b918f922012426cf6983'
$old11dStage=Join-Path $temp ('D11D-'+$accepted11dRun);Assert-Plain $old11dStage $true
$old11dCandidate=Join-Path $old11dStage 'candidate';Assert-Plain $old11dCandidate $true
$old11dEvidence=Join-Path $app ('phase11d-performance-lab\'+$accepted11dRun);Assert-Plain $old11dEvidence $true
$old11dZip=Join-Path (Join-Path $kit 'parent-archives') ('DAKZO-Phase11D-evidence-'+$accepted11dRun+'.zip')
$old11dSource=[IO.File]::ReadAllText((Plain-Relative $kit 'accepted-11d-source.json'))|ConvertFrom-Json
$old11dInventory=[IO.File]::ReadAllText((Plain-Relative $kit 'accepted-11d-evidence.json'))|ConvertFrom-Json
$old11dReview=[IO.File]::ReadAllText((Plain-Relative $kit 'accepted-11d-review.json'))|ConvertFrom-Json
$old11dTests=[IO.File]::ReadAllText((Plain-Relative $kit 'accepted-11d-tests.json'))|ConvertFrom-Json
if($old11dReview.status -cne 'PHASE_11D_BOUNDED_PERFORMANCE_USABILITY_ACCEPTED_OFFLINE_REVIEW' -or $old11dReview.run_id -cne $accepted11dRun -or $old11dReview.qualification_report_sha256 -cne $accepted11dReport -or $old11dReview.evidence_zip_sha256 -cne $accepted11dZipHash -or @($old11dSource.files).Count -ne 108 -or @($old11dInventory.files).Count -ne 67 -or @($old11dTests.tests).Count -ne 318){throw 'Pinned 11D parent differs.'}
function Verify-Parent {
    if((Get-Sha $old11dZip) -cne $accepted11dZipHash){throw 'Accepted 11D ZIP differs.'}
    Assert-RecordEquality $old11dSource.files @(Candidate-Records $old11dCandidate) 'Accepted 11D candidate'
    Assert-RecordEquality $old11dInventory.files @(Candidate-Records $old11dEvidence) 'Accepted 11D evidence'
    if((Get-Sha (Plain-Relative $old11dEvidence 'phase11d-report.json')) -cne $accepted11dReport){throw 'Accepted 11D report differs.'}
    Verify-NamedTests (Plain-Relative $old11dEvidence 'candidate-registration.stdout.log') (Plain-Relative $old11dEvidence 'candidate-regression.stdout.log') $old11dTests
    Write-Host 'phase11e_parent_11d_candidate_verified=108/108';Write-Host 'phase11e_parent_11d_evidence_verified=67/67';Write-Host 'phase11e_parent_11d_regression_verified=250/250'

    if((Get-Sha $old11cZip) -cne $accepted11cZipHash){throw 'Accepted Phase 11C ZIP differs.'}
    Assert-RecordEquality $old11cSource.files @(Candidate-Records $old11cCandidate) 'Accepted 11C candidate'
    Assert-RecordEquality $old11cInventory.files @(Candidate-Records $old11cEvidence) 'Accepted 11C evidence'
    if((Get-Sha (Plain-Relative $old11cEvidence 'phase11c-report.json')) -cne $accepted11cReport){throw 'Accepted 11C report differs.'}
    Verify-NamedTests (Plain-Relative $old11cEvidence 'candidate-registration.stdout.log') (Plain-Relative $old11cEvidence 'candidate-regression.stdout.log') $old11cTests
    Write-Host 'phase11e_parent_11c_candidate_verified=106/106';Write-Host 'phase11e_parent_11c_evidence_verified=104/104';Write-Host 'phase11e_parent_11c_regression_verified=245/245'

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
    Write-Host 'phase11e_previous_failed_evidence_verified=157/157'
    Write-Host 'phase11e_parent_11b_candidate_verified=106/106'
    Write-Host 'phase11e_parent_11b_evidence_verified=86/86'
    Write-Host 'phase11e_earlier_parent_inventories_verified=1'
}
function Verify-Candidate {Assert-RecordEquality $newSource.files @(Candidate-Records $candidate) 'Phase 11E candidate';Write-Host 'phase11e_candidate_verified=108/108'}

function Copy-TreeEvidence([string]$From,[string]$Name,[int]$MaxFiles,[int64]$MaxBytes){
    if(!(Test-Path -LiteralPath $From)){return}
    $dest=Join-Path $evidence $Name;New-PlainDirectory $dest
    $records=@(Candidate-Records $From);if($records.Count -gt $MaxFiles -or ($records|Measure-Object bytes -Sum).Sum -gt $MaxBytes){throw 'Share evidence exceeds bound.'}
    foreach($r in $records){Copy-Pinned (Plain-Relative $From $r.path) (New-RelativeFilePath $dest $r.path)}
    Assert-RecordEquality $records @(Candidate-Records $dest) "$Name copy"
    Checkpoint ($Name+'-inventory') ([ordered]@{schema=1;run_id=$nonce;files=$records})
}
$nonce=[Guid]::NewGuid().ToString('N')
$base=Join-Path $app 'phase11e-security-audit-lab';if(!(Test-Path -LiteralPath $base)){New-PlainDirectory $base};Assert-Plain $base $true
$stage=Join-Path $temp ('D11E-'+$nonce);$evidence=Join-Path $base $nonce
New-PlainDirectory $stage;New-PlainDirectory $evidence
$candidate=Join-Path $stage 'candidate';$target=Join-Path $stage 'target';$crashStage=Join-Path $temp ('D11C-'+$nonce);$wire=Join-Path $stage 'wire-fixture';$uiSmoke=Join-Path $stage 'ui-smoke'
New-PlainDirectory $candidate;New-PlainDirectory $target;New-PlainDirectory $crashStage;New-PlainDirectory $uiSmoke
$report=[ordered]@{schema=1;candidate='phase11e-bounded-security-audit-v1';run_id=$nonce;status='PHASE_11E_FAILED_OR_INCONCLUSIVE';accepted_11d_report_sha256=$accepted11dReport;accepted_11d_review_sha256=(Get-Sha (Plain-Relative $kit 'accepted-11d-review.json'));accepted_11d_evidence_zip_sha256=$accepted11dZipHash;runner_sha256=(Get-Sha $PSCommandPath);parents_before=$false;parents_after=$false;candidate_verified=$false;registered=0;ordinary_passed=0;ignored=0;new_security_tests_passed=0;ui_poll_tests_passed=0;live_pipe_cases_passed=0;recovery_cases_passed=0;test_executable_sha256=$null;controller_executable_sha256=$null;plan_sha256=$null;recovery_plan_sha256=$null;third_party_audit_performed=$false;production_release_authorized=$false;production_effects_authorized=$false;general_containment_qualified=$false;dependency_advisory_scan_performed=$false;error=$null}
Write-Host "phase11e_run_id=$nonce";Write-Host "phase11e_stage=$stage";Write-Host "phase11e_evidence=$evidence"
Checkpoint 'initial' $report
try{
    Verify-Parent;$report.parents_before=$true
    $overlayByPath=@{};foreach($o in $newSource.overlay){if($overlayByPath.ContainsKey($o.path) -or $o.mode -cne 'replace'){throw 'Unexpected or duplicate overlay'};$overlayByPath[$o.path]=$o}
    foreach($r in $old11dSource.files){
        $src=Plain-Relative $old11dCandidate $r.path;$dest=New-RelativeFilePath $candidate $r.path
        if($overlayByPath.ContainsKey($r.path)){
            $o=$overlayByPath[$r.path];if($o.expected_base_sha256 -cne $r.sha256 -or (Get-Sha $src) -cne $r.sha256){throw 'Overlay preimage differs.'}
            Copy-Pinned (Plain-Relative $kit ('overlay/'+$r.path)) $dest
        }else{Copy-Pinned $src $dest}
    }
    Verify-Candidate
    foreach($n in @('candidate-manifest.json','expected-tests.json','accepted-11d-review.json','security-audit-notes.json','offline-build-review.json','qualification/live-pipe-audit.mjs','qualification/status-poll.test.mjs')){Copy-Pinned (Plain-Relative $kit $n) (New-RelativeFilePath $evidence $n)}
    # Exact manifest-pinned full source snapshot for final audit and packaging review.
    # No live application state, environment variables, credentials or user project reads.
    Copy-TreeEvidence $candidate 'qualified-source' 108 128MB
    Assert-RecordEquality $newSource.files @(Candidate-Records (Join-Path $evidence 'qualified-source')) 'Complete source snapshot'
    # 11D UI source is unchanged; rerun the same retained, pinned compiled module tests.
    $node=(Get-Command node.exe -CommandType Application -ErrorAction Stop|Select-Object -First 1).Source
    Save-NewText (Join-Path $uiSmoke 'package.json') '{"type":"module"}'
    Copy-Pinned (Plain-Relative $kit 'qualification/status-poll.test.mjs') (Join-Path $uiSmoke 'status-poll.test.mjs')
    Copy-Pinned (Plain-Relative $old11dEvidence 'status-poll.js') (Join-Path $uiSmoke 'status-poll.js')
    $ui=Invoke-Process $node (Quote (Plain-Relative $uiSmoke 'status-poll.test.mjs')) $uiSmoke 'ui-poll-tests' 60
    Require-Line $ui 'phase11d_ui_poll_tests=6/6'
    foreach($case in @('one-request-no-overlap','busy-or-stopping-skips','stop-invalidates-delayed-success','start-invalidates-delayed-error','current-error-clears-and-next-read-recovers','pending-at-arrival-rejects-response')){Require-Line $ui "phase11d_ui_case=$case,pass=1"}
    $report.ui_poll_tests_passed=6;Copy-Pinned (Plain-Relative $uiSmoke 'status-poll.js') (Join-Path $evidence 'status-poll.js')
    $cargo=(Get-Command cargo.exe -CommandType Application -ErrorAction Stop|Select-Object -First 1).Source
    $a=Get-Item -LiteralPath $candidate;while($null -ne $a){foreach($n in @('config','config.toml')){if(Test-Path -LiteralPath (Join-Path $a.FullName ('.cargo\'+$n))){throw 'Unexpected ancestor Cargo config. Preserve evidence.'}};$a=$a.Parent}
    $common=' --locked --offline --manifest-path '+(Quote (Join-Path $candidate 'src-tauri\Cargo.toml'))+' --target-dir '+(Quote $target)+' --bin dakzo-foundation'
    $listing=Invoke-Process $cargo ('test'+$common+' -- --list') $candidate 'candidate-registration' 3600;Require-Line $listing '326 tests, 0 benchmarks'
    $binary=Get-TestBinary $listing;$binaryHash=Get-Sha $binary;$report.test_executable_sha256=$binaryHash
    $reg=Invoke-Process $cargo ('test'+$common+' -- --test-threads=1') $candidate 'candidate-regression' 3600
    if($reg.Code -ne 0 -or (Get-Sha (Get-TestBinary $reg)) -cne $binaryHash -or (Get-Sha $binary) -cne $binaryHash){throw 'Candidate regression failed or binary changed.'}
    Verify-NamedTests (Plain-Relative $evidence 'candidate-registration.stdout.log') (Plain-Relative $evidence 'candidate-regression.stdout.log');$report.registered=326;$report.ordinary_passed=258;$report.ignored=68;$report.new_security_tests_passed=8
    Checkpoint 'regression-verified' ([ordered]@{registered=326;ordinary_passed=258;ignored=68;new_security_tests_passed=8;test_executable_sha256=$binaryHash;all_named_outcomes_verified=$true})
    # Actual debug controller, not a Rust unit-test process. No Tauri window launched.
    $build=Invoke-Process $cargo ('build'+$common) $candidate 'controller-build' 3600
    if($build.Code -ne 0){throw 'Debug controller build failed.'}
    $controller=Plain-Relative $target 'debug/dakzo-foundation.exe';$controllerHash=Get-Sha $controller;$report.controller_executable_sha256=$controllerHash
    Verify-Candidate;Verify-Parent
    $cases=@('prepared','sent','uncommitted','recovery-transaction','intent-only','partial-intent','partial-receipt','completed-receipt')
    $recoveryPlan=[ordered]@{schema=1;run_id=$nonce;scope='fixed-disposable-recovery-tests-only';parent_report_sha256=$acceptedReport;cases=$cases;test_executable_sha256=$binaryHash;owner_confirmed=$true}
    $rp=Join-Path $crashStage 'owner-plan.json';Save-NewText $rp (ConvertTo-Json -InputObject $recoveryPlan -Depth 5);$rpHash=Get-Sha $rp;$report.recovery_plan_sha256=$rpHash
    Copy-Pinned $rp (Join-Path $evidence 'recovery-plan.json')
    $wireCases=@('unarmed-effects-and-restart','wrong-protocol','non-rfc-session','wrong-db-leaf','nonfile-sqlite-sidecar','replayed-stop','foreign-session','skipped-sequence','unknown-operation','extra-snapshot-field','oversized-frame','truncated-frame','invalid-utf8','duplicate-sequence-field')
    $plan=[ordered]@{schema=1;run_id=$nonce;scope='fixed-disposable-security-tests-only';parent_report_sha256=$accepted11dReport;test_executable_sha256=$binaryHash;controller_executable_sha256=$controllerHash;recovery_plan_sha256=$rpHash;wire_cases=$wireCases;owner_confirmed=$true;production_effects_authorized=$false}
    $planFile=Join-Path $stage 'owner-plan.json';Save-NewText $planFile (ConvertTo-Json -InputObject $plan -Depth 6);$planHash=Get-Sha $planFile;$report.plan_sha256=$planHash
    Copy-Pinned $planFile (Join-Path $evidence 'owner-plan.json')
    Checkpoint 'execution-intent' ([ordered]@{run_id=$nonce;plan_sha256=$planHash;test_executable_sha256=$binaryHash;controller_executable_sha256=$controllerHash;no_general_dispatch=$true})
    $env:DAKZO_11C_RUN=$nonce;$env:DAKZO_11C_PLAN_SHA256=$rpHash
    try{$crash=Invoke-Process $binary 'supervisor::tests::recovery11c_owner_crash_matrix --ignored --exact --nocapture --test-threads=1' (Join-Path $candidate 'src-tauri') 'recovery-recheck' 660}
    finally{Remove-Item Env:DAKZO_11C_RUN,Env:DAKZO_11C_PLAN_SHA256 -ErrorAction SilentlyContinue}
    if($crash.Code -ne 0 -or @($crash.Lines|Where-Object {$_ -cmatch '^test result: ok\. 1 passed; 0 failed; 0 ignored; 0 measured; 325 filtered out;'}).Count -ne 1){throw 'Recovery recheck failed or inconclusive.'}
    Require-Line $crash 'phase11c_owner_crash_matrix_verified=1'
    foreach($case in $cases){Require-Line $crash "phase11c_case=$case,pass=1";$r=[IO.File]::ReadAllText((Plain-Relative (Join-Path $crashStage 'lab') ($case+'/result.json')))|ConvertFrom-Json
        if($r.run_id -cne $nonce -or $r.case -cne $case -or !$r.child_terminated -or !$r.lock_excluded_while_alive -or !$r.lock_reacquired_after_exit -or !$r.second_recovery_generation_unchanged -or !$r.stop_latched -or $r.dispatch_allowed -or !$r.duplicate_submission_same_id -or $r.db_integrity -cne 'ok' -or !$r.workspace_quarantined -or $r.production_effects){throw "Recovery case postconditions differ: $case"}
        if($case -in @('intent-only','partial-intent','partial-receipt','completed-receipt') -and !$r.replay_denied){throw 'Recovery replay denial missing.'}
    }
    $report.recovery_cases_passed=8
    if((Get-Sha $controller) -cne $controllerHash -or (Get-Sha $binary) -cne $binaryHash -or (Get-Sha $planFile) -cne $planHash -or (Get-Sha $rp) -cne $rpHash){throw 'Plan or executable changed before live audit.'}
    $script=Plain-Relative $kit 'qualification/live-pipe-audit.mjs'
    $argsLine=(Quote $script)+' '+(Quote $controller)+' '+(Quote $wire)+' '+$controllerHash+' '+$nonce
    $live=Invoke-Process $node $argsLine $stage 'live-pipe-audit' 900;Require-Line $live 'phase11e_live_pipe_cases=14/14'
    $result=[IO.File]::ReadAllText((Plain-Relative $wire 'results.json'))|ConvertFrom-Json
    if($result.schema -ne 1 -or $result.run_id -cne $nonce -or $result.executable_sha256 -cne $controllerHash -or $result.passed -ne 14 -or @($result.cases).Count -ne 14 -or !$result.all_children_exited -or $result.production_effects_authorized){throw 'Live-pipe summary differs.'}
    for($i=0;$i -lt $wireCases.Count;$i++){$case=$wireCases[$i];Require-Line $live "phase11e_wire_case=$case,pass=1"
        $rec=$result.cases[$i];$t=[IO.File]::ReadAllText((Plain-Relative $wire ($case+'/transcript.json')))|ConvertFrom-Json
        if($rec.name -cne $case -or !$rec.passed -or !$t.passed -or $t.run_id -cne $nonce -or $t.name -cne $case -or @($t.records).Count -ne $rec.records -or @($t.records|Where-Object {$_.event -ceq 'exit'}).Count -lt 1){throw "Live-pipe transcript differs: $case"}
    }
    $report.live_pipe_cases_passed=14
    if((Get-Sha $controller) -cne $controllerHash -or (Get-Sha $binary) -cne $binaryHash -or (Get-Sha $planFile) -cne $planHash -or (Get-Sha $rp) -cne $rpHash){throw 'Plan or executable changed after audit.'}
    Verify-Candidate;Verify-Parent;$report.parents_after=$true;$report.candidate_verified=$true
    Checkpoint 'audit-tests-verified' ([ordered]@{registered=326;ordinary_passed=258;ignored=68;new_security_tests_passed=8;recovery_cases_passed=8;live_pipe_cases_passed=14;ui_poll_tests_passed=6;source_files_verified=108;controller_executable_sha256=$controllerHash;test_executable_sha256=$binaryHash;full_release_security_certified=$false})
    $report.status='PHASE_11E_BOUNDED_SECURITY_AUDIT_PASSED_PENDING_REVIEW'
}catch{$report.error=$_.Exception.Message;Write-Warning ('Phase 11E stopped: '+$report.error);Write-Warning $_.InvocationInfo.PositionMessage}
try{Copy-TreeEvidence (Join-Path $crashStage 'lab') 'recovery-fixture' 200 64MB;Copy-TreeEvidence $wire 'wire-fixture' 200 64MB}catch{$report.status='PHASE_11E_FAILED_OR_INCONCLUSIVE';$report.error='Evidence copy failed: '+$_.Exception.Message;Write-Warning $report.error}
Checkpoint 'phase11e-report' $report
$share=Join-Path $downloads ('DAKZO-Phase11E-evidence-'+$nonce+'.zip')
try{if(Test-Path -LiteralPath $share){throw 'ZIP collision.'};Add-Type -AssemblyName System.IO.Compression.FileSystem;[IO.Compression.ZipFile]::CreateFromDirectory($evidence,$share,[IO.Compression.CompressionLevel]::Optimal,$false);Write-Host "phase11e_share_zip=$share";Write-Host "phase11e_share_zip_sha256=$(Get-Sha $share)"}catch{Write-Warning ('Evidence ZIP creation failed; preserve evidence directory: '+$_.Exception.Message);throw}
Write-Host "Status: $($report.status)"
if($report.status -ceq 'PHASE_11E_FAILED_OR_INCONCLUSIVE'){throw 'Phase 11E stopped. Preserve run and evidence. Do not rerun automatically.'}
