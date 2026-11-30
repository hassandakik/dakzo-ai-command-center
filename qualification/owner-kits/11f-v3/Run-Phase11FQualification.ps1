# DAKZO Phase 11F: isolated owner-preview release qualification.
[CmdletBinding()]
param([Parameter(Mandatory=$true)][switch]$QualifyConfirmed)
$ErrorActionPreference='Stop'
Set-StrictMode -Version 2.0
if(!$QualifyConfirmed){throw 'Explicit -QualifyConfirmed required.'}
if($env:OS -cne 'Windows_NT'){throw 'Windows required.'}
$identity=[Security.Principal.WindowsIdentity]::GetCurrent()
$principal=New-Object Security.Principal.WindowsPrincipal($identity)
if($principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)){throw 'Run in ordinary, non-elevated PowerShell.'}
if(@(Get-ChildItem Env:|Where-Object {$_.Name -match '^(GIT_|DAKZO_|WEBVIEW2_|TAURI_|RUSTC$|RUSTC_WRAPPER$|RUSTC_WORKSPACE_WRAPPER$|RUSTFLAGS$|CARGO_ENCODED_RUSTFLAGS$|CARGO_BUILD_RUSTC$|CARGO_BUILD_TARGET$|CARGO_TARGET_DIR$|CARGO_TARGET_|CARGO_PROFILE_|NODE_OPTIONS$|NODE_PATH$|NPM_CONFIG_)'}).Count){throw 'Unexpected build or lab environment override. Use a clean ordinary PowerShell session.'}
$kit=(Resolve-Path -LiteralPath $PSScriptRoot).Path
$pins=[ordered]@{
    'DAKZO-Phase11E-evidence-34144a07763a4709b318e37cf9d73caa.zip' = '6099f8c0b51dccc996189df518d8b2612f96dc5ea119b111f40da6c71c5290bd'
    'DAKZO-Phase11E-v1-offline-review.json' = 'a8f891ff243ac020183b0a6cdb5d6db1d1609a368f384d46cd2638a87721f18b'
    'DEPENDENCIES.json' = '94bb951999b83ff4c2aeb25b033ac2218282cd7675099dcb6651efa981ea6391'
    'Install-DAKZO-LockedPreview.ps1' = '19b6548d6ce0995c16d1faafcd57d5cda5d4be3849ee51ed34a64483b98e76cb'
    'PREVIEW-README.txt' = '8d3ca19902ea3b5d8f2c51e7db41a273c30379d80472b92d4d0aa54dd09bf590'
    'RELEASE-LIMITATIONS.json' = '0bf53a729bbb3ca72158bd3fc15dc3bf733baa34ae758168eb0f83d74f3ee790'
    'candidate-manifest.json' = 'bb17fb267733b007a5b2c319a2a9f8f6088bdc84271c5e297006f4223fd204f1'
    'candidate-source.zip' = '37dcb06d6440c58b6fda6776acac25514a34509ce1a071c085466657e467ac2a'
    'expected-tests.json' = '64e00f94c334f7ddb882e86eb9a12e4847e4cdda06c222bc0ab8bcf1c6102777'
    'overlay/index.html' = '1276d8eb83e5da4aecdaff9e641c0628bef9311d16c2bf24374f40e5a1aa339e'
    'overlay/src-tauri/Cargo.toml' = '6228f8843c1c6a47373c4ae9d43514bca7316ef04af4e47f74193aabb8e11616'
    'overlay/src-tauri/build.rs' = '841300be4957179bd7d7a6b4cfbd865c376d04c6acec21d0f1b7d953dbf02302'
    'overlay/src-tauri/capabilities/default.json' = 'd282d04719a2facbb14944e03463e8be835aa0c2c84dff6e3406a5783abfe5fa'
    'overlay/src-tauri/src/controller.rs' = '87a4b8ebf6b5fb61e4d9e51ed8d1d3ead123f0331f7e0b56e04dc398e0d0e8b5'
    'overlay/src-tauri/src/main.rs' = '3039ceb0bb18a61ae40eeeb231ad60d75dc405352faf5c4b5cdec2edb6fe6f24'
    'overlay/src-tauri/tauri.conf.json' = '49dc7a3840d04543792479104363091a9755704823c8cab146a2997b76606e38'
    'overlay/src/release-preview.tsx' = '3a0755451d6adf56cda74db22ffa577b48f3e3ecbca4b58380dbf81875f147db'
    'parent-archives/DAKZO-Phase10F-v2-offline-review.json' = '55547cba47ac135ad84add7db2d42bb54cd1d11f54c6d475963f272db50306c2'
    'parent-archives/DAKZO-Phase11A-recovery-evidence-0c78c5820d8b49f8831ba89d31f491e0.zip' = '1835fec05ec798dd25a4b1155937c9c523d281656ecfda0a87c6f9e12a217dc3'
    'parent-archives/DAKZO-Phase11B-evidence-1264cb6b32c54e919a95c91128be15a9.zip' = 'c9878041661ecd9d1e54dc6685c3f26aaffd50bc2f4e891735e7c8fcad701df0'
    'parent-archives/DAKZO-Phase11B-evidence-8a9d74f4287a4ccbb069f16f87e5ec2c.zip' = 'bb167a23b25d3b7649fc99f38798abe741a01d31228a8348b91b65fe22b180f3'
    'parent-archives/DAKZO-Phase11B-evidence-e2b8a2b9046e4b688daae9b80dcf7089.zip' = '0204089dcd44e614194172c7829474038811904f4dc7a40eb12d9c637bc9680d'
    'parent-archives/DAKZO-Phase11B-v3-offline-review.json' = '54cc0f95bb0a9e25ecc6b90d9838c9268564cd6ebab88f83de5aeeef636983da'
    'parent-archives/DAKZO-Phase11C-evidence-a3ce350d57be4ddd8bb7a25ce371652f.zip' = 'dafe42094940e20d662a7146b5bba5cfdc933f222ad007d98e703699caa8811d'
    'parent-archives/DAKZO-Phase11C-v1-offline-review.json' = '04d9cd21408afd1b592c360181ecf7d97e8822fffa118be43a63e24a031b9e82'
    'parent-archives/DAKZO-Phase11D-evidence-5eecc3e866ae49e3b45345f225a966b5.zip' = 'f69d81fdd874a10bc4625f0984c322e0640608643b82b918f922012426cf6983'
    'parent-archives/DAKZO-Phase11D-v1-offline-review.json' = '2705594da696d1ca78a3a42a93bdee91774401de4e24d031bfb282e74911674e'
    'parent-evidence-manifest.json' = '9634810f1a09b13a013509129c8bc28323a2a7917ef9149ae297d093766ce49d'
    'parent-source-manifest.json' = '7951286024609cdbecbb752f67dce573ca69096c81f063ec0a9d146fb863ee6f'
    'qualification/read-preview-db.mjs' = '455f980add39d93a578408baf64ea02d964733171972c98cfcda8c2b83b52dd8'
    'qualification/release-pipe-audit.mjs' = 'cce59a66ddf1be0be78e1301b37ab91b556ec39e03df958106cd68650dd3d4f8'
    'qualification/status-poll.test.mjs' = 'f9f7798b6a95958171db3e45a596ee4a265b292f93811c9a7cf5950d170b3013'
    'prior-v1-failure.json' = '79e41ed9122ddfe2995d9cf75d61368436a89ee40f1eb5affee33d3600c7f257'
    'prior-v2-failure.json' = '489d005a0a3409d154ca1d17f2dec14da88c006a250e74375a8fbdd4a72489e3'
    'security-audit-notes.json' = 'c4e48026c4a1179b51ce0878d915497743e15ee753ffa487e8fd1bc77b7bd992'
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
function Candidate-Records([string]$Directory,[bool]$BuildTree=$false){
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
            if($BuildTree -and $item.PSIsContainer -and $relative -cin @('node_modules','dist','src-tauri/gen/schemas','src-tauri/permissions/autogenerated','src-tauri/permissions/schemas')){continue}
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
    Assert-Exit $Result 'Candidate test compilation'
    $found=@();$finished=0
    foreach($line in $Result.Lines){
        if(!$line.StartsWith('{')){continue}
        $j=$line|ConvertFrom-Json
        if($j.reason -ceq 'build-finished'){
            if(!$j.success){throw 'Cargo reported failed test build.'};$finished++;continue
        }
        if($j.reason -cne 'compiler-artifact'){continue}
        if($j.target.name -cne 'dakzo-foundation' -or @($j.target.kind) -cnotcontains 'bin' -or !$j.profile.test -or !$j.executable){continue}
        if($j.fresh){throw 'Fresh isolated test build unexpectedly reported a cached artifact.'}
        $source=(Resolve-Path -LiteralPath ([string]$j.target.src_path)).Path
        $expectedSource=(Resolve-Path -LiteralPath (Join-Path $candidate 'src-tauri\src\main.rs')).Path
        if($source -ine $expectedSource){throw 'Test artifact source differs.'}
        $found+=[string]$j.executable
    }
    if($finished -ne 1 -or $found.Count -ne 1){throw 'Cannot identify unique successful candidate test artifact from Cargo JSON.'}
    $p=(Resolve-Path -LiteralPath $found[0]).Path
    $t=(Resolve-Path -LiteralPath $target).Path
    if(!$p.StartsWith($t+'\',[StringComparison]::OrdinalIgnoreCase) -or (Split-Path -Leaf $p) -cnotmatch '^dakzo[-_]foundation-[a-f0-9]+\.exe$'){throw 'Test executable outside isolated target or unexpected name.'}
    Assert-Plain $p $false
    $relative=$p.Substring($t.Length+1).Replace('\','/')
    return (Plain-Relative $t $relative)
}
function Assert-TestIdentity([string]$Path,[string]$Digest){
    Assert-Plain $Path $false
    if((Get-Sha $Path) -cne $Digest){throw 'Pinned test executable changed. Preserve evidence.'}
}
function Checkpoint([string]$Name,$Value){
    $p=Join-Path $evidence ($Name+'.json');Save-NewText $p (ConvertTo-Json -InputObject $Value -Depth 20)
    $h=Get-Sha $p;Save-NewText (Join-Path $evidence ($Name+'.sha256')) ($h+"`n")
    Write-Host "phase11f_checkpoint=$Name,$h"
}
function Quote([string]$s){if($s -match '["\r\n]' -or $s.EndsWith('\')){throw 'Unsupported trusted path.'};return ('"'+$s+'"')}
function Invoke-Process([string]$Exe,[string]$Arguments,[string]$Directory,[string]$Name,[int]$Seconds){
    Assert-Plain $Exe $false;Assert-Plain $Directory $true
    $stdout=Join-Path $evidence ($Name+'.stdout.log');$stderr=Join-Path $evidence ($Name+'.stderr.log')
    if((Test-Path -LiteralPath $stdout) -or (Test-Path -LiteralPath $stderr)){throw 'Log collision.'}
    Write-Host "phase11f_start=$Name"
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
    if($Name -cnotin @('candidate-test-build','release-build')){foreach($line in $out){Write-Host $line}};foreach($line in $err){Write-Host $line}
    Write-Host "phase11f_exit=$Name,$code"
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

function Get-EntryHash($Entry){$stream=$Entry.Open();$hasher=[Security.Cryptography.SHA256]::Create();try{return ([BitConverter]::ToString($hasher.ComputeHash($stream))).Replace('-','').ToLowerInvariant()}finally{$hasher.Dispose();$stream.Dispose()}}
function Verify-Zip([string]$Path,$Records){
    Assert-Plain $Path $false;$zip=[IO.Compression.ZipFile]::OpenRead($Path)
    try{
        $expected=@{};foreach($r in $Records){Assert-RelativePath $r.path $true;if($expected.ContainsKey($r.path)){throw 'Duplicate archive manifest path.'};$expected[$r.path]=$r}
        if($zip.Entries.Count -ne $expected.Count){throw 'Archive entry count differs.'}
        $seen=@{};foreach($entry in $zip.Entries){$name=$entry.FullName.Replace('\','/');Assert-RelativePath $name $true
            if($seen.ContainsKey($name) -or !$expected.ContainsKey($name)){throw "Unexpected archive path: $name"};$seen[$name]=$true;$r=$expected[$name]
            if($name -cne $r.path -or $entry.Length -ne $r.bytes -or (Get-EntryHash $entry) -cne $r.sha256){throw "Archive entry differs: $name"}
        }
    }finally{$zip.Dispose()}
}
function Verify-PriorFailure {
    Assert-Plain $priorZip $false
    if((Get-Sha $priorZip) -cne $prior.archive_sha256){throw 'Original Phase 11F failed evidence archive checksum differs. Preserve it.'}
    $z=[IO.Compression.ZipFile]::OpenRead($priorZip)
    try{
        $seen=@{};foreach($entry in $z.Entries){$name=$entry.FullName.Replace('\','/');Assert-RelativePath $name $true;if($seen.ContainsKey($name)){throw 'Duplicate failed evidence entry.'};$seen[$name]=$true}
        foreach($name in @('phase11f-report.json','candidate-registration-exit.json')){
            $digest=if($name -ceq 'phase11f-report.json'){$prior.report_sha256}else{$prior.registration_exit_sha256}
            $entry=$z.GetEntry($name);if($null -eq $entry -or (Get-EntryHash $entry) -cne $digest){throw ('Original failed checkpoint differs: '+$name)}
        }
        $reader=New-Object IO.StreamReader($z.GetEntry('phase11f-report.json').Open())
        try{$r=$reader.ReadToEnd()|ConvertFrom-Json}finally{$reader.Dispose()}
        $reader=New-Object IO.StreamReader($z.GetEntry('candidate-registration-exit.json').Open())
        try{$x=$reader.ReadToEnd()|ConvertFrom-Json}finally{$reader.Dispose()}
        if($r.run_id -cne $prior.run_id -or $r.status -cne $prior.status -or $r.release_build_passed -or $r.release_pipe_cases_passed -ne 0 -or $x.code -ne $prior.registration_exit){throw 'Original failed run status differs.'}
    }finally{$z.Dispose()}
    Write-Host 'phase11f_prior_v1_failed_evidence_verified=1'
}
function Read-ZipJson($Zip,[string]$Name,[string]$Digest){
    $entry=$Zip.GetEntry($Name)
    if($null -eq $entry -or $entry.Length -gt 16MB -or (Get-EntryHash $entry) -cne $Digest){throw "Prior v2 checkpoint differs: $Name"}
    $reader=New-Object IO.StreamReader($entry.Open())
    try{return ($reader.ReadToEnd()|ConvertFrom-Json)}finally{$reader.Dispose()}
}
function Verify-PriorV2Failure {
    Assert-Plain $priorV2Zip $false
    if((Get-Sha $priorV2Zip) -cne $priorV2.archive_sha256){throw 'Phase 11F v2 failed evidence archive checksum differs.'}
    $z=[IO.Compression.ZipFile]::OpenRead($priorV2Zip)
    try{
        $seen=@{};foreach($entry in $z.Entries){$name=$entry.FullName.Replace('\','/');Assert-RelativePath $name $true;if($seen.ContainsKey($name)){throw 'Duplicate v2 failed evidence entry.'};$seen[$name]=$true}
        $r=Read-ZipJson $z 'phase11f-report.json' $priorV2.report_sha256
        if($r.run_id -cne $priorV2.run_id -or $r.status -cne $priorV2.status -or $r.error -cne 'Regression binary changed.' -or $r.candidate_manifest_sha256 -cne $priorV2.original_candidate_manifest_sha256 -or $r.runner_sha256 -cne $priorV2.original_runner_sha256 -or $r.release_build_passed -or $r.release_pipe_cases_passed -ne 0 -or $r.gui_first_passed -or $r.gui_reopen_passed -or !$r.frontend_build_passed -or !$r.frontend_typecheck_passed -or $r.ui_poll_tests_passed -ne 6){throw 'Prior v2 failed run status differs.'}
        foreach($step in @('candidate-registration','candidate-regression')){
            $digest=if($step -ceq 'candidate-registration'){$priorV2.registration_exit_sha256}else{$priorV2.regression_exit_sha256}
            $exitRecord=Read-ZipJson $z ($step+'-exit.json') $digest
            if($exitRecord.code -ne 0){throw 'Prior v2 test process exit differs.'}
            foreach($stream in @('stdout','stderr')){
                $entry=$z.GetEntry($step+'.'+$stream+'.log')
                $want=if($stream -ceq 'stdout'){$exitRecord.stdout_sha256}else{$exitRecord.stderr_sha256}
                if($null -eq $entry -or (Get-EntryHash $entry) -cne $want){throw 'Prior v2 process log differs.'}
            }
        }
        $nested=$z.GetEntry($prior.archive_name)
        if($null -eq $nested -or (Get-EntryHash $nested) -cne $prior.archive_sha256){throw 'Prior v2 archive no longer retains exact v1 failure.'}
        $m=$z.GetEntry('candidate-manifest.json');if($null -eq $m -or (Get-EntryHash $m) -cne $priorV2.original_candidate_manifest_sha256){throw 'Prior v2 candidate manifest differs.'}
    }finally{$z.Dispose()}
    Write-Host 'phase11f_prior_v2_failed_evidence_verified=1'
}
function Copy-TreeEvidence([string]$From,[string]$Name,[int]$MaxFiles,[int64]$MaxBytes){
    if(!(Test-Path -LiteralPath $From)){return}
    $dest=Join-Path $evidence $Name;New-PlainDirectory $dest
    $records=@(Candidate-Records $From);if($records.Count -gt $MaxFiles -or ($records|Measure-Object bytes -Sum).Sum -gt $MaxBytes){throw 'Share evidence exceeds bound.'}
    foreach($r in $records){Copy-Pinned (Plain-Relative $From $r.path $true) (New-RelativeFilePath $dest $r.path)}
    Assert-RecordEquality $records @(Candidate-Records $dest) "$Name copy"
    Checkpoint ($Name+'-inventory') ([ordered]@{schema=1;run_id=$nonce;files=$records})
}
function Assert-Exit($r,[string]$what){if($r.Code -ne 0){throw "$what failed with exit code $($r.Code)."}}
function Verify-Candidate([bool]$Built){
    if(!$Built){Assert-RecordEquality $manifest.files @(Candidate-Records $candidate) 'Fresh source candidate';Write-Host 'phase11f_candidate_verified=109/109';return}
    $fixed=@($manifest.files|Where-Object {!$_.path.StartsWith('src-tauri/gen/schemas/',[StringComparison]::Ordinal)})
    Assert-RecordEquality $fixed @(Candidate-Records $candidate $true) 'Non-generated source after build';Write-Host "phase11f_fixed_source_verified=$($fixed.Count)/$($fixed.Count)"
}
function Copy-BuildEvidence {
    # These are generated outputs, not pre-pinned input sources. Retain the
    # exact ACL and schema products for later review instead of assuming unchanged.
    Copy-TreeEvidence (Join-Path $candidate 'src-tauri\gen\schemas') 'generated-schemas' 40 20MB
    Copy-TreeEvidence (Join-Path $candidate 'src-tauri\permissions\autogenerated') 'generated-permissions' 40 2MB
    Copy-TreeEvidence (Join-Path $candidate 'src-tauri\permissions\schemas') 'generated-permission-schemas' 40 16MB
}
function OldDbInventory {
    $old=Join-Path $local 'com.dakzo.foundationpreview';$out=@()
    if(Test-Path -LiteralPath $old){Assert-Plain $old $true
        foreach($name in @('synthetic-preview.sqlite','synthetic-preview.sqlite-wal','synthetic-preview.sqlite-shm','synthetic-preview.sqlite-journal','synthetic-preview.controller-lock.sqlite','synthetic-preview.controller-lock.sqlite-wal','synthetic-preview.controller-lock.sqlite-shm','synthetic-preview.controller-lock.sqlite-journal')){
            $p=Join-Path $old $name;if(Test-Path -LiteralPath $p){Assert-Plain $p $false;$out+=[pscustomobject]@{path=$name;bytes=(Get-Item -LiteralPath $p).Length;sha256=(Get-Sha $p)}}
        }
    };return $out
}
function Assert-NoDakzo {
    if(@(Get-Process -Name 'dakzo-foundation','dakzo_foundation*','dakzo_phase10d','broker' -ErrorAction SilentlyContinue).Count){throw 'Close all DAKZO processes normally. Do not overlap runs.'}
}
function Wait-ControllerExit {
    $watch=[Diagnostics.Stopwatch]::StartNew();while(@(Get-Process -Name 'dakzo-foundation' -ErrorAction SilentlyContinue).Count -gt 0 -and $watch.Elapsed.TotalSeconds -lt 12){Start-Sleep -Milliseconds 250}
    Assert-NoDakzo
}
function Verify-Pe([string]$Path){
    Assert-Plain $Path $false;$length=(Get-Item -LiteralPath $Path).Length
    if($length -lt 4096 -or $length -gt 256MB){throw 'Release executable size out of bounds.'}
    $stream=[IO.File]::OpenRead($Path);$reader=New-Object IO.BinaryReader($stream)
    try{if($reader.ReadUInt16() -ne 0x5a4d){throw 'Missing PE DOS header.'};$stream.Position=0x3c;$pe=$reader.ReadInt32();if($pe -lt 64 -or $pe -gt ($length-256)){throw 'Invalid PE offset.'};$stream.Position=$pe
        if($reader.ReadUInt32() -ne 0x4550 -or $reader.ReadUInt16() -ne 0x8664){throw 'Not a Windows x64 PE.'};$stream.Position=$pe+24
        if($reader.ReadUInt16() -ne 0x20b){throw 'Not PE32+.'};$stream.Position=$pe+24+68;if($reader.ReadUInt16() -ne 2){throw 'Not Windows GUI subsystem.'}
    }finally{$reader.Dispose();$stream.Dispose()}
    $sig=Get-AuthenticodeSignature -LiteralPath $Path
    if($sig.Status.ToString() -cne 'NotSigned'){throw 'Unexpected signature state for this unsigned local build. Review provenance.'}
    Checkpoint 'release-pe' ([ordered]@{machine='AMD64';format='PE32+';subsystem='Windows GUI';bytes=$length;sha256=(Get-Sha $Path);authenticode_status=$sig.Status.ToString();signed=$false})
}
function Get-ReleaseBinary($Result){
    $found=@();foreach($line in $Result.Lines){if(!$line.StartsWith('{')){continue};$j=$line|ConvertFrom-Json
        if($j.reason -ceq 'compiler-artifact' -and $j.target.name -ceq 'dakzo-foundation' -and @($j.target.kind) -contains 'bin' -and !$j.profile.test -and $j.executable){$found+=[string]$j.executable}
    }
    if($found.Count -ne 1){throw 'Exact release executable not identified by Cargo.'};$p=(Resolve-Path -LiteralPath $found[0]).Path
    $root=(Resolve-Path -LiteralPath $target).Path;if(!$p.StartsWith($root+'\',[StringComparison]::OrdinalIgnoreCase) -or (Split-Path -Leaf $p) -ine 'dakzo-foundation.exe'){throw 'Release executable outside isolated target.'};Assert-Plain $p $false;return $p
}
function Get-PackageRecords([string]$Path){return @(Candidate-Records $Path)}
function Save-GuiDatabase([string]$Step,[string]$BinaryHash,[int]$GuiPid){
    Assert-Plain $guiData $true;$db=Plain-Relative $guiData 'synthetic-preview.sqlite'
    if((Get-Item -LiteralPath $db).Length -gt 8MB){throw 'Unexpected preview database size.'}
    foreach($suffix in @('-wal','-shm','-journal')){$p=$db+$suffix;if(Test-Path -LiteralPath $p){Assert-Plain $p $false;if($suffix -ne '-shm' -and (Get-Item -LiteralPath $p).Length -ne 0){throw 'Unexpected nonempty SQLite sidecar after clean GUI close. Preserve evidence.'}}}
    if(Test-Path -LiteralPath (Join-Path $guiData 'security-11a-audit-v1')){throw 'Unexpected authorization journal in locked preview.'}
    $dir=Join-Path $evidence ('gui-'+$Step);New-PlainDirectory $dir;Copy-Pinned $db (Join-Path $dir 'synthetic-preview.sqlite')
    $lock=Join-Path $guiData 'synthetic-preview.controller-lock.sqlite';if(Test-Path -LiteralPath $lock){Copy-Pinned $lock (Join-Path $dir 'synthetic-preview.controller-lock.sqlite')}
    $out=Join-Path $evidence ('gui-'+$Step+'-readback.json');$argsLine=(Quote (Plain-Relative $kit 'qualification/read-preview-db.mjs'))+' '+(Quote (Join-Path $dir 'synthetic-preview.sqlite'))+' '+(Quote $out)+' '+$nonce+' '+$Step
    if($Step -ceq 'reopen'){$argsLine+=' '+(Quote (Join-Path $evidence 'gui-first-readback.json'))}
    $r=Invoke-Process $node $argsLine $stage ('gui-'+$Step+'-db') 60;Require-Line $r "phase11f_gui_${Step}_database_verified=1"
    $readback=[IO.File]::ReadAllText($out)|ConvertFrom-Json
    if($readback.run_id -cne $nonce -or $readback.step -cne $Step -or $readback.database_sha256 -cne (Get-Sha $db) -or $readback.supervisor.stop_generation -ne 1 -or $readback.supervisor.stop_latched -ne 1 -or @($readback.tasks).Count -ne 1 -or $readback.operations -ne 0 -or $readback.leases -ne 0 -or $readback.production_effects){throw 'GUI database readback differs.'}
    Checkpoint ('gui-'+$Step+'-verified') ([ordered]@{run_id=$nonce;owner_visual_confirmation=$true;process_pid=$GuiPid;process_exit=0;binary_sha256=$BinaryHash;database_sha256=(Get-Sha $db);readback_sha256=(Get-Sha $out);no_dakzo_process_remaining_observed=$true;hostile_renderer_qualified=$false})
}
function Run-Gui([string]$Step,[string]$Exe,[string]$Hash){
    Assert-NoDakzo;if((Get-Sha $Exe) -cne $Hash){throw 'Installed binary changed.'}
    Write-Host ''
    if($Step -ceq 'first'){
        Write-Host 'GUI CHECK 1: A locked preview window will open. Verify Controller = Connected and Execution locked.' -ForegroundColor Cyan
        Write-Host 'Click Create blocked sample request ONCE. Confirm exactly one BLOCKED row.' -ForegroundColor Cyan
        Write-Host 'Click Emergency stop ONCE. Confirm SET / Generation 1 and acknowledgement. Close the window normally (X).' -ForegroundColor Cyan
    }else{
        Write-Host 'GUI CHECK 2: Reopened preview. Confirm the same one BLOCKED row and SET / Generation 1 persist.' -ForegroundColor Cyan
        Write-Host 'Do not create or stop again. Close normally (X).' -ForegroundColor Cyan
    }
    $process=Start-Process -FilePath $Exe -WorkingDirectory (Split-Path -Parent $Exe) -PassThru
    try{$pidValue=$process.Id;$null=$process.Handle
        if(!$process.WaitForExit(900000)){throw 'GUI did not close within the qualification bound. Close it normally; preserve this run. No forced termination attempted.'};$process.Refresh();if($process.ExitCode -ne 0){throw "GUI exit code $($process.ExitCode)."}
    }finally{$process.Dispose()}
    Wait-ControllerExit
    $confirmation=Read-Host "Type GUI-$($Step.ToUpperInvariant())-VERIFIED only if you observed ALL requested items (otherwise type FAIL)"
    if($confirmation -cne ('GUI-'+$Step.ToUpperInvariant()+'-VERIFIED')){throw 'Owner did not confirm graphical observations.'}
    Save-GuiDatabase $Step $Hash $pidValue
}
# No dependency on old temp candidates or Downloads evidence files.
Add-Type -AssemblyName System.IO.Compression.FileSystem
Assert-Kit
$parentZip=Plain-Relative $kit 'DAKZO-Phase11E-evidence-34144a07763a4709b318e37cf9d73caa.zip'
$parentReview=Plain-Relative $kit 'DAKZO-Phase11E-v1-offline-review.json'
$review=[IO.File]::ReadAllText($parentReview)|ConvertFrom-Json
$parentSource=[IO.File]::ReadAllText((Plain-Relative $kit 'parent-source-manifest.json'))|ConvertFrom-Json
$parentInventory=[IO.File]::ReadAllText((Plain-Relative $kit 'parent-evidence-manifest.json'))|ConvertFrom-Json
$manifest=[IO.File]::ReadAllText((Plain-Relative $kit 'candidate-manifest.json'))|ConvertFrom-Json
$tests=[IO.File]::ReadAllText((Plain-Relative $kit 'expected-tests.json'))|ConvertFrom-Json
if($review.status -cne 'PHASE_11E_BOUNDED_SECURITY_AUDIT_ACCEPTED' -or $review.run_id -cne '34144a07763a4709b318e37cf9d73caa' -or $review.evidence_zip_sha256 -cne (Get-Sha $parentZip) -or $review.production_release_authorized -or $review.ordinary_passed -ne 258 -or $review.live_pipe_cases_passed -ne 14 -or $review.candidate_manifest_sha256 -cne (Get-Sha (Plain-Relative $kit 'parent-source-manifest.json')) -or $manifest.parent_manifest_sha256 -cne $review.candidate_manifest_sha256 -or @($parentSource.files).Count -ne 108 -or @($parentInventory.files).Count -ne 173 -or @($manifest.files).Count -ne 109 -or @($manifest.overlay).Count -ne 8 -or @($tests.tests).Count -ne 329){throw 'Accepted parent or candidate scope differs.'}
Verify-Zip $parentZip $parentInventory.files
$parentRecords=@($parentInventory.files|Where-Object {$_.path.StartsWith('qualified-source/',[StringComparison]::Ordinal)}|ForEach-Object {[pscustomobject]@{path=$_.path.Substring(17);bytes=$_.bytes;sha256=$_.sha256}})
Assert-RecordEquality $parentSource.files $parentRecords 'Accepted 11E source in evidence'
$old=@{};foreach($r in $parentSource.files){$old[$r.path]=$r};$changes=@{};foreach($r in $manifest.overlay){$changes[$r.path]=$r}
foreach($r in $manifest.files){if($changes.ContainsKey($r.path)){$c=$changes[$r.path];if($c.sha256 -cne $r.sha256 -or $c.bytes -ne $r.bytes -or ($old.ContainsKey($r.path) -and $c.expected_base_sha256 -cne $old[$r.path].sha256) -or (!$old.ContainsKey($r.path) -and $null -ne $c.expected_base_sha256)){throw 'Overlay manifest differs.'}}elseif(!$old.ContainsKey($r.path) -or $r.sha256 -cne $old[$r.path].sha256 -or $r.bytes -ne $old[$r.path].bytes){throw 'Unchanged parent source differs.'}}
$sourceZip=Plain-Relative $kit 'candidate-source.zip';Verify-Zip $sourceZip $manifest.files
Write-Host 'phase11f_parent_evidence_verified=173/173';Write-Host 'phase11f_parent_source_verified=108/108';Write-Host 'phase11f_candidate_archive_verified=109/109'
$local=[Environment]::GetFolderPath([Environment+SpecialFolder]::LocalApplicationData);Assert-Plain $local $true
if((Resolve-Path -LiteralPath $local).Path -ine (Resolve-Path -LiteralPath $env:LOCALAPPDATA).Path){throw 'LocalAppData mismatch.'}
$temp=(Resolve-Path -LiteralPath $env:TEMP).Path;Assert-Plain $temp $true
$downloads=Join-Path $env:USERPROFILE 'Downloads';Assert-Plain $downloads $true
$prior=[IO.File]::ReadAllText((Plain-Relative $kit 'prior-v1-failure.json'))|ConvertFrom-Json
$priorZip=Join-Path $downloads $prior.archive_name
if(!(Test-Path -LiteralPath $priorZip -PathType Leaf)){throw 'Restore the original failed Phase 11F evidence ZIP to Downloads. No new run was created.'}
Verify-PriorFailure
$priorV2=[IO.File]::ReadAllText((Plain-Relative $kit 'prior-v2-failure.json'))|ConvertFrom-Json
$priorV2Zip=Join-Path $downloads $priorV2.archive_name
if(!(Test-Path -LiteralPath $priorV2Zip -PathType Leaf)){throw 'Restore the failed Phase 11F v2 evidence ZIP to Downloads. No new run was created.'}
Verify-PriorV2Failure
$guiData=Join-Path $local 'com.dakzo.releasepreview11f';if(Test-Path -LiteralPath $guiData){throw 'Locked preview data already exists. Preserve it; do not run a fresh GUI qualification over it.'}
Assert-NoDakzo
$oldBefore=@(OldDbInventory)
$nonce=[Guid]::NewGuid().ToString('N');$base=Join-Path $local 'DAKZO-ReleaseQualification';if(!(Test-Path -LiteralPath $base)){New-PlainDirectory $base};Assert-Plain $base $true
$stage=Join-Path $temp ('D11F-'+$nonce);$evidence=Join-Path $base $nonce;New-PlainDirectory $stage;New-PlainDirectory $evidence
$candidate=Join-Path $stage 'candidate';$target=Join-Path $stage 'target';$uiSmoke=Join-Path $stage 'ui-smoke';$package=Join-Path $stage 'package';$wire=Join-Path $stage 'wire-fixture'
New-PlainDirectory $candidate;New-PlainDirectory $target;New-PlainDirectory $uiSmoke;New-PlainDirectory $package
$report=[ordered]@{schema=1;candidate='phase11f-locked-owner-preview-v3';run_id=$nonce;status='PHASE_11F_FAILED_OR_INCONCLUSIVE';parent_run_id=$review.run_id;parent_review_sha256=(Get-Sha $parentReview);parent_report_sha256=$review.report_sha256;parent_evidence_zip_sha256=(Get-Sha $parentZip);candidate_manifest_sha256=(Get-Sha (Plain-Relative $kit 'candidate-manifest.json'));runner_sha256=(Get-Sha $PSCommandPath);parent_verified=$true;prior_failed_run_id=$prior.run_id;prior_failed_archive_sha256=$prior.archive_sha256;prior_failed_report_sha256=$prior.report_sha256;prior_v2_failed_run_id=$priorV2.run_id;prior_v2_failed_archive_sha256=$priorV2.archive_sha256;prior_v2_failed_report_sha256=$priorV2.report_sha256;test_executable_sha256=$null;single_test_binary_verified=$false;candidate_verified=$false;registered=0;ordinary_passed=0;ignored=0;ui_poll_tests_passed=0;frontend_typecheck_passed=$false;frontend_build_passed=$false;release_build_passed=$false;release_executable_sha256=$null;release_pipe_cases_passed=0;install_verified=$false;tampered_package_rejected=$false;gui_first_passed=$false;gui_reopen_passed=$false;retire_restore_passed=$false;old_db_inventory_unchanged=$false;package_manifest_sha256=$null;package_zip_sha256=$null;package_zip_name=$null;preview_only=$true;production_release_authorized=$false;general_execution_authorized=$false;third_party_audit_performed=$false;dependency_advisory_scan_performed=$false;signed_provenance_verified=$false;clean_machine_qualified=$false;hostile_renderer_qualified=$false;error=$null}
Write-Host "phase11f_run_id=$nonce";Write-Host "phase11f_stage=$stage";Write-Host "phase11f_evidence=$evidence"
Checkpoint 'initial' $report
Checkpoint 'development-db-before' ([ordered]@{files=$oldBefore})
try{
    Copy-Pinned $priorZip (Join-Path $evidence $prior.archive_name)
    Copy-Pinned (Plain-Relative $kit 'prior-v1-failure.json') (Join-Path $evidence 'prior-v1-failure.json')
    Copy-Pinned $priorV2Zip (Join-Path $evidence $priorV2.archive_name)
    Copy-Pinned (Plain-Relative $kit 'prior-v2-failure.json') (Join-Path $evidence 'prior-v2-failure.json')
    [IO.Compression.ZipFile]::ExtractToDirectory($sourceZip,$candidate)
    Verify-Candidate $false
    foreach($n in @('candidate-manifest.json','expected-tests.json','parent-source-manifest.json','parent-evidence-manifest.json','DAKZO-Phase11E-v1-offline-review.json','DEPENDENCIES.json','RELEASE-LIMITATIONS.json','qualification/release-pipe-audit.mjs','qualification/read-preview-db.mjs','qualification/status-poll.test.mjs','Install-DAKZO-LockedPreview.ps1','PREVIEW-README.txt')){Copy-Pinned (Plain-Relative $kit $n) (New-RelativeFilePath $evidence $n)}
    # Retain eight exact postimages, including release config and UI.
    $changed=Join-Path $evidence 'release-source-changes';New-PlainDirectory $changed
    foreach($r in $manifest.overlay){Copy-Pinned (Plain-Relative $candidate $r.path) (New-RelativeFilePath $changed $r.path)}
    $node=(Get-Command node.exe -CommandType Application -ErrorAction Stop|Select-Object -First 1).Source
    $npmCmd=(Get-Command npm.cmd -CommandType Application -ErrorAction Stop|Select-Object -First 1).Source
    $npm=Join-Path (Split-Path -Parent $npmCmd) 'node_modules\npm\bin\npm-cli.js';Assert-Plain $npm $false
    $cargo=(Get-Command cargo.exe -CommandType Application -ErrorAction Stop|Select-Object -First 1).Source
    $rustc=(Get-Command rustc.exe -CommandType Application -ErrorAction Stop|Select-Object -First 1).Source
    $nv=Invoke-Process $node '--version' $stage 'node-version' 30;Assert-Exit $nv 'Node version'
    $rv=Invoke-Process $rustc '-vV' $stage 'rustc-version' 30;Assert-Exit $rv 'Rust version';Require-Line $rv 'host: x86_64-pc-windows-msvc'
    $cv=Invoke-Process $cargo '--version' $stage 'cargo-version' 30;Assert-Exit $cv 'Cargo version'
    $a=Get-Item -LiteralPath $candidate;while($null -ne $a){foreach($n in @('config','config.toml')){if(Test-Path -LiteralPath (Join-Path $a.FullName ('.cargo\'+$n))){throw 'Unexpected ancestor Cargo config.'}};$a=$a.Parent}
    # Verify the installed runtime without installing or downloading anything.
    $webview=@();foreach($key in @('HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}','HKLM:\SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}','HKCU:\SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}')){if(Test-Path -LiteralPath $key){$v=Get-ItemProperty -LiteralPath $key -Name pv -ErrorAction SilentlyContinue;if($null -ne $v -and $v.pv -match '^\d+\.\d+\.\d+\.\d+$' -and $v.pv -ne '0.0.0.0'){$webview+=$v.pv}}}
    Checkpoint 'toolchain' ([ordered]@{node_sha256=(Get-Sha $node);npm_cli_sha256=(Get-Sha $npm);cargo_launcher_sha256=(Get-Sha $cargo);rustc_launcher_sha256=(Get-Sha $rustc);webview_registry_versions=$webview;offline_build_requested=$true;toolchain_provenance_certified=$false})
    $npmResult=Invoke-Process $node ((Quote $npm)+' ci --offline --ignore-scripts --no-audit --no-fund --update-notifier=false') $candidate 'frontend-install-offline' 900;Assert-Exit $npmResult 'Offline npm install'
    $tsc=Plain-Relative $candidate 'node_modules/typescript/bin/tsc';$vite=Plain-Relative $candidate 'node_modules/vite/bin/vite.js'
    $type=Invoke-Process $node ((Quote $tsc)+' --noEmit') $candidate 'frontend-typecheck' 180;Assert-Exit $type 'Frontend typecheck';$report.frontend_typecheck_passed=$true
    $front=Invoke-Process $node ((Quote $vite)+' build') $candidate 'frontend-build' 180;Assert-Exit $front 'Frontend build';$report.frontend_build_passed=$true
    $dist=Join-Path $candidate 'dist';Assert-Plain $dist $true;Assert-Plain (Join-Path $dist 'index.html') $false
    Copy-TreeEvidence $dist 'frontend-dist' 40 16MB
    Save-NewText (Join-Path $uiSmoke 'package.json') '{"type":"module"}'
    Copy-Pinned (Plain-Relative $kit 'qualification/status-poll.test.mjs') (Join-Path $uiSmoke 'status-poll.test.mjs')
    $uic=Invoke-Process $node ((Quote $tsc)+' '+(Quote (Plain-Relative $candidate 'src/status-poll.ts'))+' --target ES2022 --module ESNext --skipLibCheck --outDir '+(Quote $uiSmoke)) $candidate 'ui-poll-compile' 180;Assert-Exit $uic 'Polling test compile'
    $ui=Invoke-Process $node (Quote (Plain-Relative $uiSmoke 'status-poll.test.mjs')) $uiSmoke 'ui-poll-tests' 60;Require-Line $ui 'phase11d_ui_poll_tests=6/6';$report.ui_poll_tests_passed=6
    foreach($case in @('one-request-no-overlap','busy-or-stopping-skips','stop-invalidates-delayed-success','start-invalidates-delayed-error','current-error-clears-and-next-read-recovers','pending-at-arrival-rejects-response')){Require-Line $ui "phase11d_ui_case=$case,pass=1"}
    Copy-Pinned (Plain-Relative $uiSmoke 'status-poll.js') (Join-Path $evidence 'status-poll.js')
    Verify-Candidate $true
    $common=' --locked --offline --manifest-path '+(Quote (Join-Path $candidate 'src-tauri\Cargo.toml'))+' --target-dir '+(Quote $target)+' --bin dakzo-foundation'
    # Build once. Cargo must not be invoked between the test listing and regression.
    $compiled=Invoke-Process $cargo ('test --no-run --message-format=json-render-diagnostics'+$common) $candidate 'candidate-test-build' 3600
    Assert-Exit $compiled 'Candidate test compilation'
    $testBinary=Get-TestBinary $compiled;$testHash=Get-Sha $testBinary
    $testDir=Join-Path $candidate 'src-tauri';Assert-Plain $testDir $true
    $report.test_executable_sha256=$testHash
    Checkpoint 'test-binary-bound' ([ordered]@{run_id=$nonce;candidate_manifest_sha256=$report.candidate_manifest_sha256;test_executable_sha256=$testHash;test_executable_bytes=(Get-Item -LiteralPath $testBinary).Length;test_executable_path=$testBinary;working_directory=$testDir;cargo_build_stdout_sha256=(Get-Sha (Plain-Relative $evidence 'candidate-test-build.stdout.log'));compiled_once_before_test_execution=$true})
    Assert-TestIdentity $testBinary $testHash
    $listing=Invoke-Process $testBinary '--list' $testDir 'candidate-registration' 120;Assert-Exit $listing 'Candidate registration';Require-Line $listing '329 tests, 0 benchmarks'
    Assert-TestIdentity $testBinary $testHash
    $reg=Invoke-Process $testBinary '--test-threads=1' $testDir 'candidate-regression' 3600;Assert-Exit $reg 'Regression tests'
    Assert-TestIdentity $testBinary $testHash
    Verify-NamedTests (Plain-Relative $evidence 'candidate-registration.stdout.log') (Plain-Relative $evidence 'candidate-regression.stdout.log');$report.registered=329;$report.ordinary_passed=261;$report.ignored=68;$report.single_test_binary_verified=$true
    Checkpoint 'regression-verified' ([ordered]@{registered=329;ordinary_passed=261;ignored=68;new_release_tests_passed=3;test_executable_sha256=$testHash;all_named_outcomes_verified=$true;direct_test_execution=$true;same_image_before_and_after_both_invocations=$true})
    Verify-Candidate $true
    # custom-protocol is the explicit embedded-asset release feature; no Vite dev server.
    $build=Invoke-Process $cargo ('build --release --features custom-protocol --message-format=json-render-diagnostics'+$common) $candidate 'release-build' 3600;Assert-Exit $build 'Release build'
    $exe=Get-ReleaseBinary $build;$exeHash=Get-Sha $exe;Verify-Pe $exe;$report.release_build_passed=$true;$report.release_executable_sha256=$exeHash
    Verify-Candidate $true;Copy-BuildEvidence
    # Authorize one bounded release audit, not lab starts or any external work.
    $cases=@('unarmed-effects-and-restart','release-lab-status-denied','release-activation-denied','release-webview-override-denied','release-old-app-path-denied','wrong-protocol','non-rfc-session','wrong-db-leaf','nonfile-sqlite-sidecar','replayed-stop','foreign-session','skipped-sequence','unknown-operation','extra-snapshot-field','oversized-frame','truncated-frame','invalid-utf8','duplicate-sequence-field')
    Checkpoint 'execution-intent' ([ordered]@{run_id=$nonce;owner_confirmed=$true;scope='fixed release-preview pipe audit and manual GUI smoke only';executable_sha256=$exeHash;cases=$cases;no_general_execution=$true})
    $pipeArgs=(Quote (Plain-Relative $kit 'qualification/release-pipe-audit.mjs'))+' '+(Quote $exe)+' '+(Quote $wire)+' '+$exeHash+' '+$nonce
    $wireResult=Invoke-Process $node $pipeArgs $stage 'release-pipe-audit' 900;Require-Line $wireResult 'phase11f_live_pipe_cases=18/18'
    $w=[IO.File]::ReadAllText((Plain-Relative $wire 'results.json'))|ConvertFrom-Json
    if($w.schema -ne 1 -or $w.run_id -cne $nonce -or $w.executable_sha256 -cne $exeHash -or $w.passed -ne 18 -or @($w.cases).Count -ne 18 -or !$w.all_children_exited -or $w.production_effects_authorized){throw 'Release pipe summary differs.'}
    for($i=0;$i -lt $cases.Count;$i++){$case=$cases[$i];Require-Line $wireResult "phase11f_wire_case=$case,pass=1";$c=$w.cases[$i];$t=[IO.File]::ReadAllText((Plain-Relative $wire ($case+'/transcript.json')))|ConvertFrom-Json;if($c.name -cne $case -or !$c.passed -or $t.name -cne $case -or !$t.passed -or $t.run_id -cne $nonce -or @($t.records).Count -ne $c.records -or @($t.records|Where-Object {$_.event -ceq 'exit'}).Count -lt 1){throw "Release pipe transcript differs: $case"}}
    $report.release_pipe_cases_passed=18;Wait-ControllerExit
    if((Get-Sha $exe) -cne $exeHash){throw 'Release binary changed.'}
    Copy-Pinned $exe (Join-Path $package 'dakzo-foundation.exe')
    foreach($n in @('Install-DAKZO-LockedPreview.ps1','DEPENDENCIES.json','RELEASE-LIMITATIONS.json')){Copy-Pinned (Plain-Relative $kit $n) (Join-Path $package $n)}
    Copy-Pinned (Plain-Relative $kit 'PREVIEW-README.txt') (Join-Path $package 'README.txt')
    $packageManifest=[ordered]@{schema=1;version='0.1.0';run_id=$nonce;identifier='com.dakzo.releasepreview11f';channel='locked-owner-preview';preview_only=$true;production_release_authorized=$false;general_execution_authorized=$false;authenticode_signed=$false;candidate_manifest_sha256=$report.candidate_manifest_sha256;parent_review_sha256=$report.parent_review_sha256;executable_sha256=$exeHash;files=@(Get-PackageRecords $package)}
    $pm=Join-Path $package 'package-manifest.json';Save-NewText $pm (ConvertTo-Json -InputObject $packageManifest -Depth 8);$pmHash=Get-Sha $pm;$report.package_manifest_sha256=$pmHash;Copy-Pinned $pm (Join-Path $evidence 'package-manifest.json')
    $installer=Join-Path $package 'Install-DAKZO-LockedPreview.ps1'
    # All installation operations use the same script destined for the package,
    # confined to the new qualification version directory, not the primary app.
    & $installer -Action Install -Confirmed -ExpectedManifestSha256 $pmHash -QualificationRun $nonce
    $installed=Join-Path $stage ('install-test\versions\'+$nonce);$retired=Join-Path $stage ('install-test\retired\'+$nonce)
    Assert-RecordEquality @(Get-PackageRecords $package) @(Get-PackageRecords $installed) 'Installed package';$report.install_verified=$true
    $tamper=Join-Path $stage 'tamper-test';New-PlainDirectory $tamper;foreach($r in @(Get-PackageRecords $package)){Copy-Pinned (Plain-Relative $package $r.path) (Join-Path $tamper $r.path)}
    [IO.File]::AppendAllText((Join-Path $tamper 'README.txt'),"`nfixed corruption test`n");$rejected=$false
    try{& (Join-Path $tamper 'Install-DAKZO-LockedPreview.ps1') -Action Verify -Confirmed -ExpectedManifestSha256 $pmHash -QualificationRun $nonce}catch{if($_.Exception.Message -notlike 'Package file differs: README.txt*'){throw};$rejected=$true}
    if(!$rejected){throw 'Tampered package was not rejected.'};$report.tampered_package_rejected=$true
    Checkpoint 'install-verified' ([ordered]@{package_manifest_sha256=$pmHash;installed_files=@(Get-PackageRecords $installed);tampered_package_rejected=$true;real_installation_replaced=$false})
    if(Test-Path -LiteralPath $guiData){throw 'Unexpected preview data before GUI launch.'}
    $installedExe=Plain-Relative $installed 'dakzo-foundation.exe'
    Run-Gui 'first' $installedExe $exeHash;$report.gui_first_passed=$true
    Run-Gui 'reopen' $installedExe $exeHash;$report.gui_reopen_passed=$true
    $dataHash=Get-Sha (Plain-Relative $guiData 'synthetic-preview.sqlite')
    & $installer -Action Retire -Confirmed -ExpectedManifestSha256 $pmHash -QualificationRun $nonce
    Assert-RecordEquality @(Get-PackageRecords $package) @(Get-PackageRecords $retired) 'Retired package'
    & $installer -Action Restore -Confirmed -ExpectedManifestSha256 $pmHash -QualificationRun $nonce
    Assert-RecordEquality @(Get-PackageRecords $package) @(Get-PackageRecords $installed) 'Restored package'
    & $installer -Action Retire -Confirmed -ExpectedManifestSha256 $pmHash -QualificationRun $nonce
    if((Test-Path -LiteralPath $installed) -or (Get-Sha (Plain-Relative $guiData 'synthetic-preview.sqlite')) -cne $dataHash){throw 'Rollback or preview data preservation differs.'}
    Assert-RecordEquality @(Get-PackageRecords $package) @(Get-PackageRecords $retired) 'Final retired package';$report.retire_restore_passed=$true
    Checkpoint 'rollback-verified' ([ordered]@{retired=$true;restored_and_reverified=$true;final_fixture_retired=$true;preview_database_preserved=$true;preview_database_sha256=$dataHash;package_manifest_sha256=$pmHash})
    $after=@(OldDbInventory);Assert-RecordEquality $oldBefore $after 'Development database fixed file inventory';$report.old_db_inventory_unchanged=$true;Checkpoint 'development-db-after' ([ordered]@{files=$after})
    Verify-Candidate $true;Assert-Kit;Verify-PriorFailure;Verify-PriorV2Failure;if((Get-Sha (Join-Path $evidence $prior.archive_name)) -cne $prior.archive_sha256 -or (Get-Sha (Join-Path $evidence $priorV2.archive_name)) -cne $priorV2.archive_sha256){throw 'Retained failed archive differs.'};Wait-ControllerExit
    if((Get-Sha $exe) -cne $exeHash -or (Get-Sha $testBinary) -cne $testHash -or (Get-Sha $pm) -cne $pmHash){throw 'Source build or package identity changed.'}
    $report.candidate_verified=$true
    # Only create the installable ZIP after every gate above succeeds.
    $packageName='DAKZO-LockedPreview-0.1.0-'+$nonce+'.zip';$releaseZip=Join-Path $downloads $packageName
    if(Test-Path -LiteralPath $releaseZip){throw 'Release ZIP collision.'};[IO.Compression.ZipFile]::CreateFromDirectory($package,$releaseZip,[IO.Compression.CompressionLevel]::Optimal,$false)
    Verify-Zip $releaseZip @(Get-PackageRecords $package)
    $report.package_zip_sha256=Get-Sha $releaseZip;$report.package_zip_name=$packageName
    Copy-Pinned $releaseZip (Join-Path $evidence $packageName)
    $report.status='PHASE_11F_LOCKED_PREVIEW_QUALIFICATION_PASSED_PENDING_REVIEW'
    Write-Host "phase11f_release_zip=$releaseZip";Write-Host "phase11f_release_zip_sha256=$($report.package_zip_sha256)";Write-Host "phase11f_package_manifest_sha256=$pmHash"
}catch{$report.error=$_.Exception.Message;Write-Warning ('Phase 11F stopped: '+$report.error);Write-Warning $_.InvocationInfo.PositionMessage}
try{Copy-TreeEvidence $wire 'wire-fixture' 180 32MB}catch{$report.status='PHASE_11F_FAILED_OR_INCONCLUSIVE';$report.error='Evidence copy failed: '+$_.Exception.Message;Write-Warning $report.error}
Checkpoint 'phase11f-report' $report
$share=Join-Path $downloads ('DAKZO-Phase11F-evidence-'+$nonce+'.zip')
if(Test-Path -LiteralPath $share){throw 'Evidence ZIP collision.'}
[IO.Compression.ZipFile]::CreateFromDirectory($evidence,$share,[IO.Compression.CompressionLevel]::Optimal,$false)
Write-Host "phase11f_share_zip=$share";Write-Host "phase11f_share_zip_sha256=$(Get-Sha $share)";Write-Host "Status: $($report.status)"
if($report.status -ceq 'PHASE_11F_FAILED_OR_INCONCLUSIVE'){throw 'Phase 11F stopped. Preserve all files. Do not rerun automatically.'}
