#Requires -Version 7
param(
    [Parameter(Mandatory)][ValidateSet('infrastructure','upstream-data','prepare-core','shared-unit','windows-unit','core-suite','core-rowstats','core-recovery','mixed-regression','dist-data','runtime-payload','tsf-smoke-standard','tsf-smoke-cold','add-word','english-keys','submission','private-tsf','private-popup','candidate-host','mode-smoke','interaction','ui-verify','ui-setup','ui-startup','ui-disabled','ui-models','package')][string]$CaseId,
    [ValidateSet('x64','x86')][string]$Architecture='x64',
    [ValidateSet('windows','shanjie')][string]$Interaction='windows',
    [string]$Scenario,
    [string]$Mode,
    [string]$HarnessPath,
    [string]$PayloadRoot,
    [string]$TestName
)
$ErrorActionPreference = 'Stop'
$env:SHANJIE_CTEST_TEST_NAME=$TestName
$root = Split-Path $PSScriptRoot -Parent
Import-Module "$PSScriptRoot/test-support.psm1" -ErrorAction Stop
$runId = if ($env:SHANJIE_TEST_RUN_ID) { $env:SHANJIE_TEST_RUN_ID } else { [guid]::NewGuid().ToString('N') }
$caseToken = (($CaseId,$Architecture,$Scenario,$Mode) -join '-') -replace '[^A-Za-z0-9_.-]','_'
$reportsRoot = Join-Path $root 'build/reports'
$currentReportName = "ctest-$runId"
# Direct CTest runs have no shared run ID. Keep their timings with the case
# and never reclaim another active case's directory during parallel execution.
$reportRoot = Join-Path $reportsRoot $currentReportName
if (!$env:SHANJIE_TEST_TIMINGS_DIR) {
    $env:SHANJIE_TEST_TIMINGS_DIR = Join-Path $reportRoot 'events'
}
$expired = (Get-Date).AddDays(-1)
foreach ($staleReport in Get-ChildItem -LiteralPath $reportsRoot -Directory -Filter 'ctest-*' -ErrorAction SilentlyContinue) {
    if ($staleReport.Name -eq $currentReportName -or $staleReport.LastWriteTime -ge $expired -or
        $staleReport.Name -notmatch '^ctest-[a-f0-9]{32}$' -or $staleReport.LinkType) { continue }
    try { Remove-Item -LiteralPath $staleReport.FullName -Recurse -Force -ErrorAction Stop }
    catch { Write-Verbose "Stale ctest report left to another case or a later run: $($staleReport.FullName) ($($_.Exception.Message))" }
}
$resultRoot = Join-Path $reportRoot "cases/$caseToken-$([guid]::NewGuid().ToString('N').Substring(0,8))"
New-Item -ItemType Directory -Path $resultRoot -Force | Out-Null
# Tests (ours and upstream's) leave fixture folders in the temp directory; give each case its own
# and remove it afterwards. A folder a crashed run left behind goes once it is a day old.
$tempRoot=Join-Path $root 'build/tmp'
foreach($stale in Get-ChildItem -LiteralPath $tempRoot -Directory -ErrorAction SilentlyContinue | Where-Object LastWriteTime -lt $expired){
    # Parallel cases clean the same folders. When one deletes a file under another, Remove-Item -Recurse
    # throws even with SilentlyContinue, and that must not fail the case.
    try { Remove-Item -LiteralPath $stale.FullName -Recurse -Force -ErrorAction Stop }
    catch { Write-Verbose "Stale temp folder left to another case or a later run: $($stale.FullName) ($($_.Exception.Message))" }
}
$caseTemp=Join-Path $tempRoot ([guid]::NewGuid().ToString('N').Substring(0,8))
New-Item -ItemType Directory -Path $caseTemp -Force | Out-Null
$previousTemp=$env:TEMP;$previousTmp=$env:TMP
$env:TEMP=$caseTemp;$env:TMP=$caseTemp
$stage = Start-TestStage -Name "CTest $CaseId $Scenario $Mode" -Category "ctest.$CaseId"
$previousParent=$env:SHANJIE_TEST_PARENT_STAGE_ID
$env:SHANJIE_TEST_PARENT_STAGE_ID=$stage.Id
$status = 'passed'
$failure = $null
$snapshot=$null
$runtimeRoot=Join-Path $root 'dist'
$uiRuntimeRoot=$null
try {
    if($env:SHANJIE_RELEASE_SNAPSHOT_ID){
        Import-Module "$PSScriptRoot/release-support.psm1" -ErrorAction Stop
        $snapshot=Get-ReleaseSnapshot $root $env:SHANJIE_RELEASE_SNAPSHOT_ID $env:SHANJIE_RELEASE_SNAPSHOT_SHA256 -AllowDiagnostic:($env:SHANJIE_DIAGNOSTIC_RUN -eq '1')
        $runtimeRoot=$snapshot.runtime_root
        if($PayloadRoot){$PayloadRoot="$PayloadRoot-$($snapshot.id)"}
        if($CaseId -in 'ui-verify','ui-setup','ui-startup','ui-disabled','ui-models' -or ($CaseId -eq 'core-recovery' -and $Scenario -eq 'learning-status-ui')){
            # WinUI temporarily changes installed.json; only a private fixture may
            # be mutable. Its DLL/tools/UI bytes are checked against the seal.
            $uiRuntimeRoot=Join-Path $resultRoot 'runtime'
            $runtimePaths=@('x64','ui','tools')
            if(!$snapshot.diagnostic){$runtimePaths+='x86'}
            foreach($name in $runtimePaths){Copy-ReleaseFiles "$runtimeRoot/$name" "$uiRuntimeRoot/$name"}
            $null=New-Item -ItemType Junction -Path "$uiRuntimeRoot/data" -Target "$runtimeRoot/data"
            Assert-ReleasePayload $snapshot $uiRuntimeRoot $runtimePaths
        }
    }
    $uiArguments=@{RuntimeRoot=if($uiRuntimeRoot){$uiRuntimeRoot}else{$runtimeRoot}}
    Push-Location $root
    try {
        switch ($CaseId) {
            'infrastructure' { & "$root/tests/test_infrastructure.ps1" -ResultRoot $resultRoot }
            'upstream-data' { & "$PSScriptRoot/verify-upstream-data.ps1" }
            'prepare-core' { & "$PSScriptRoot/prepare-core.ps1" }
            'shared-unit' {
                Invoke-Timed -Name 'Shared Rust unit tests' -Category 'rust.unit.shared' -Details @{target='x86_64-pc-windows-msvc'} -Action {
                    cargo test --manifest-path shared/Cargo.toml --lib --target x86_64-pc-windows-msvc
                    if ($LASTEXITCODE) { throw 'Shared Rust unit tests failed.' }
                }
            }
            'windows-unit' {
                $target = if ($Architecture -eq 'x64') { 'x86_64-pc-windows-msvc' } else { 'i686-pc-windows-msvc' }
                $profile = if ($env:SHANJIE_TEST_LEVEL -eq 'RELEASE') { 'release' } else { 'test' }
                Invoke-Timed -Name "Windows Rust unit tests ($Architecture)" -Category 'rust.unit.windows' -Details @{target=$target;profile=$profile;test_threads=1} -Action {
                    $executable = Build-WindowsTestLibrary -Architecture $Architecture -Release:($profile -eq 'release')
                    # Installer journal and progress tests share a process-wide sink.
                    Invoke-Timed -Name "Run Windows Rust unit tests ($Architecture)" -Category 'rust.unit.windows.run' -Details @{ target=$target;test_threads=1 } -Action {
                        & $executable --test-threads=1
                        if ($LASTEXITCODE) { throw "Windows Rust unit tests failed for $Architecture." }
                    }
                }
            }
            'core-suite' {
                if($env:SHANJIE_CORE_SHARD_EVIDENCE){
                    if(!$snapshot){throw 'Core shard aggregation requires a sealed release snapshot.'}
                    Import-Module "$PSScriptRoot/core-shards.psm1" -ErrorAction Stop
                    if($snapshot.files.ContainsKey('ci-plan.json')){
                        if($env:GITHUB_ACTIONS -ne 'true'){throw 'The partitioned CI Core delegate requires GitHub Actions.'}
                        & python "$PSScriptRoot/release_ci.py" core-check --snapshot-root $snapshot.root --snapshot-hash $snapshot.sha256 --evidence-root $env:SHANJIE_CORE_SHARD_EVIDENCE
                        if($LASTEXITCODE){throw 'CI Core coverage is incomplete.'}
                    }else{Assert-CoreShardEvidence $root $snapshot $env:SHANJIE_CORE_SHARD_EVIDENCE}
                }else{
                    $reuseHeavy=$env:SHANJIE_REUSE_HEAVY_CORE_RESULTS -eq '1'
                    $stopOnFailure=$env:SHANJIE_TEST_STOP_ON_FAILURE -eq '1'
                    & "$PSScriptRoot/test-core.ps1" -UseExistingCore -UseExistingModels -RuntimeRoot $runtimeRoot -Rerun:($env:SHANJIE_TEST_LEVEL -notin 'AFFECTED','FULL' -and !$reuseHeavy) -ReuseHeavyResults:$reuseHeavy -StopOnFailure:$stopOnFailure
                }
            }
            'mixed-regression' {
                if (!$Scenario -or !$PayloadRoot) { throw 'Mixed-input CTest rows require a case and a binary fixture.' }
                & "$PSScriptRoot/test-mixed.ps1" -Architecture $Architecture -DataRoot "$runtimeRoot/data" `
                    -Release:($env:SHANJIE_TEST_LEVEL -eq 'RELEASE') -Scenario $Scenario -FixtureRoot $PayloadRoot
            }
            'core-rowstats' { & "$PSScriptRoot/verify-rowstats.ps1" -ResultRoot (Join-Path $resultRoot 'fixture') }
            'dist-data' { & "$PSScriptRoot/verify-upstream-data.ps1" -Dist -RuntimeRoot $runtimeRoot }
            'runtime-payload' {
                if (!$PayloadRoot) { throw 'CTest runtime payload path was not configured.' }
                & "$PSScriptRoot/prepare-test-payload.ps1" -Architecture $Architecture -PayloadRoot $PayloadRoot -RuntimeRoot $runtimeRoot
            }
            'tsf-smoke-standard' {
                & "$PSScriptRoot/verify.ps1" -SmokeOnly -NativeOnly -SmokeCase standard -Interaction $Interaction -Architecture $Architecture -TsfHarnessPath $HarnessPath -ResultRoot $resultRoot -PayloadRoot $PayloadRoot
            }
            'tsf-smoke-cold' {
                & "$PSScriptRoot/verify.ps1" -SmokeOnly -NativeOnly -SmokeCase cold -Interaction windows -Architecture $Architecture -TsfHarnessPath $HarnessPath -ResultRoot $resultRoot -PayloadRoot $PayloadRoot
            }
            'add-word' {
                & "$PSScriptRoot/verify-add-word.ps1" -Architectures $Architecture -ResultRoot $resultRoot -HarnessPath $HarnessPath -PayloadRoot $PayloadRoot
            }
            'english-keys' {
                if (!$Scenario) { throw 'English-key CTest rows require a scenario name.' }
                & "$PSScriptRoot/verify-english-keys.ps1" -Architectures $Architecture -Scenarios $Scenario -ResultRoot $resultRoot -HarnessPath $HarnessPath -PayloadRoot $PayloadRoot
            }
            'submission' {
                if (!$Mode) { throw 'Submission CTest rows require a mode name.' }
                & "$PSScriptRoot/verify-submission.ps1" -Architectures $Architecture -Modes $Mode -ResultRoot $resultRoot -HarnessPath $HarnessPath -PayloadRoot $PayloadRoot
            }
            'private-tsf' {
                if (!$Scenario -or !$HarnessPath -or !$PayloadRoot) { throw 'Private TSF test row is missing its case, harness, or payload.' }
                & "$PSScriptRoot/verify-private-desktop.ps1" -Payload $PayloadRoot -Harness $HarnessPath -Output (Join-Path $resultRoot 'case') -Cases $Scenario
            }
            'private-popup' {
                if (!$Scenario -or !$HarnessPath -or !$PayloadRoot) { throw 'Private popup test row is missing its case, harness, or payload.' }
                & "$PSScriptRoot/verify-private-desktop.ps1" -Payload $PayloadRoot -Harness $HarnessPath -Output (Join-Path $resultRoot 'case') -Cases $Scenario
            }
            'mode-smoke' {
                if (!$HarnessPath) { throw 'Mode smoke CTest row requires its CMake-built executable.' }
                & "$PSScriptRoot/verify-mode.ps1" -RuntimeRoot $runtimeRoot -Architectures $Architecture -HarnessPath $HarnessPath
            }
            'interaction' {
                if (!$HarnessPath) { throw 'Interaction CTest row requires its CMake-built executable.' }
                & "$PSScriptRoot/verify-interaction.ps1" -RuntimeRoot $runtimeRoot -HarnessPath $HarnessPath -ResultRoot (Join-Path $resultRoot 'fixture')
            }
            'candidate-host' {
                if (!$HarnessPath) { throw 'Candidate-host CTest row requires its CMake-built executable.' }
                & "$PSScriptRoot/verify-ui.ps1" @uiArguments -Architecture $Architecture -CandidateHostOnly -HarnessPath $HarnessPath
            }
            'core-recovery' { & "$PSScriptRoot/verify-core-recovery.ps1" -Architectures $Architecture -Cases $Scenario -RuntimeRoot $uiArguments.RuntimeRoot -ResultRoot (Join-Path $resultRoot 'fixture') }
            'ui-verify' { & "$PSScriptRoot/verify-ui.ps1" @uiArguments -SkipCandidateHost -Scenario general -OutputRoot (Join-Path $resultRoot 'ui') }
            'ui-setup' { & "$PSScriptRoot/verify-ui.ps1" @uiArguments -SkipCandidateHost -Scenario setup -OutputRoot (Join-Path $resultRoot 'ui') }
            'ui-startup' { & "$PSScriptRoot/verify-ui.ps1" @uiArguments -SkipCandidateHost -Scenario startup -Phases $Scenario -OutputRoot (Join-Path $resultRoot 'ui') }
            'ui-disabled' { & "$PSScriptRoot/verify-ui.ps1" @uiArguments -SkipCandidateHost -Scenario disabled -OutputRoot (Join-Path $resultRoot 'ui') }
            'package' {
                if(!$snapshot){throw 'RELEASE packaging requires the sealed snapshot and both architectures test evidence; use package.ps1 for a development candidate.'}
                & "$PSScriptRoot/package.ps1" -UseExistingBuild -CandidateId $runId -SnapshotHash $snapshot.sha256 -PackagingPermitPath $env:SHANJIE_RELEASE_PACKAGING_PERMIT
            }
            'ui-models' {
                $fixtures=Join-Path $resultRoot 'fixtures'
                & python "$root/tests/model_sources_fixture.py" $fixtures
                if($LASTEXITCODE){throw 'Model-source fixture preparation failed.'}
                $output=Join-Path $resultRoot 'ui-models'
                $profile=Join-Path $output 'profile'
                $null=New-Item -ItemType Directory -Path $profile -Force
                $start=[Diagnostics.ProcessStartInfo]::new("$($uiArguments.RuntimeRoot)/ui/Featherkey.UI.exe")
                $start.UseShellExecute=$false;$start.CreateNoWindow=$true;$start.WindowStyle=[Diagnostics.ProcessWindowStyle]::Hidden
                $start.WorkingDirectory="$($uiArguments.RuntimeRoot)/ui"
                $start.Environment['LOCALAPPDATA']=$profile
                $start.Environment['SHANJIE_TEST_PROFILE']='1'
                $start.Environment['SHANJIE_TEST_ROOT']=$profile
                $start.Environment['SHANJIE_CORE_LOCAL']='1'
                foreach($argument in @('--verify-model-v2',$output,$fixtures)){$start.ArgumentList.Add($argument)}
                $process=[Diagnostics.Process]::Start($start)
                try {
                    if(!$process.WaitForExit(180000)){$process.Kill($true);$process.WaitForExit();throw 'Model-manager UI verification timed out.'}
                    if($process.ExitCode -or (Get-Content "$output/result.txt" -Raw) -ne 'PASS'){throw "Model-manager verification failed: $output/result.txt"}
                } finally {$process.Dispose()}
            }
        }
    } finally { Pop-Location }
    if($uiRuntimeRoot){Assert-ReleasePayload $snapshot $uiRuntimeRoot @('x64','x86','ui','tools')}
} catch {
    $status = 'failed'
    $failure = $_.Exception.Message
    throw
} finally {
    $env:SHANJIE_TEST_PARENT_STAGE_ID=$previousParent
    $env:TEMP=$previousTemp;$env:TMP=$previousTmp
    try { Remove-Item -LiteralPath $caseTemp -Recurse -Force -ErrorAction Stop }
    catch { Write-Warning "Case temp folder stays until a later run removes it: $caseTemp ($($_.Exception.Message))" }
    if ($status -eq 'passed') {
        $cleanupPaths = @()
        if ($uiRuntimeRoot) { $cleanupPaths += $uiRuntimeRoot }
        $cleanupPaths += @(
            (Join-Path $resultRoot 'fixtures'),
            (Join-Path $resultRoot 'ui-models/profile'),
            (Join-Path $resultRoot 'ui/model-startup')
        )
        foreach ($path in $cleanupPaths) {
            if (Test-Path -LiteralPath $path) {
                try { Remove-Item -LiteralPath $path -Recurse -Force -ErrorAction Stop }
                catch { Write-Verbose "Passed case artifact cleanup skipped: $path ($($_.Exception.Message))" }
            }
        }
    }
    Complete-TestStage -Stage $stage -Status $status -Details @{ architecture=$Architecture; scenario=$Scenario; mode=$Mode; result_root=$resultRoot } -ErrorMessage $failure
}
