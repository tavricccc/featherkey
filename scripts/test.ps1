#Requires -Version 7
param(
    [Parameter(Mandatory)][ValidateSet('CI','FAST','AFFECTED','FULL','RELEASE')][string]$Level,
    [string]$BaseRef='origin/main',
    [ValidateSet('Branch','Commit','Worktree')][string]$ChangeScope='Branch',
    [ValidateRange(1,32)][int]$Jobs=4,
    [switch]$RetryFailures,
    [switch]$CiSafe,
    [switch]$PlanOnly,
    [ValidateSet('x64','x86')][string]$Architecture='x64',
    [ValidateRange(0,1024)][double]$TestLoad=0,
    [ValidateSet('fail-fast','continue')][string]$FailurePolicy='fail-fast',
    [string[]]$DiagnosticTests=@(),
    [switch]$ReleaseVerify,
    [string]$SnapshotId,
    [string]$SnapshotHash,
    [string]$ReportDirectory,
    [string]$CiPartition,
    [switch]$DiagnosticRun
)
$ErrorActionPreference='Stop'
if($DiagnosticRun -and (!$CiPartition -or !$ReleaseVerify -or !$CiSafe -or $FailurePolicy -ne 'continue' -or $env:GITHUB_ACTIONS -ne 'true')){throw 'DiagnosticRun requires CI partition verification with continue policy.'}
if($ReleaseVerify -and ($Level -ne 'RELEASE' -or !$SnapshotId -or !$SnapshotHash -or !$ReportDirectory)){throw 'ReleaseVerify requires RELEASE, a sealed snapshot and a separate report directory.'}
if($CiPartition -and (!$ReleaseVerify -or !$CiSafe -or $env:GITHUB_ACTIONS -ne 'true' -or $RetryFailures -or $DiagnosticTests.Count)){
    throw 'A CI partition requires GitHub Actions and CI-safe RELEASE verification without replays.'
}
if($Architecture -eq 'x86' -and $Level -notin 'AFFECTED','RELEASE'){throw '-Architecture x86 is supported by AFFECTED/RELEASE; CI, FAST and FULL use the x64 baseline.'}
$root=Split-Path $PSScriptRoot -Parent
. "$PSScriptRoot/test-resources.ps1"
. "$PSScriptRoot/test-ctest.ps1"
Import-Module "$PSScriptRoot/test-support.psm1" -ErrorAction Stop
Import-Module "$PSScriptRoot/test-plan.psm1" -ErrorAction Stop
Import-Module "$PSScriptRoot/release-support.psm1" -ErrorAction Stop
if($CiPartition){Import-Module "$PSScriptRoot/release-ci.psm1" -ErrorAction Stop}
$ciSelection=$null
$channel=Get-Content -LiteralPath "$root/RELEASE-CHANNEL.json" -Raw|ConvertFrom-Json
$version=$channel.version
$sourceStart=$null;$sourceEnd=$null;$releaseData=$null;$snapshot=$null;$packagingPermit=$null
$requestedLevel=$Level
$changeSet=if($Level -eq 'CI'){[pscustomobject]@{Paths=@();Error=$null;Range=$null;EffectiveBase=$null}}else{Get-VerificationChanges $root $BaseRef $ChangeScope}
# Only genuinely unbounded x86 impact needs dual-architecture release acceptance.
# Determine the effective level before naming the report/receipt directory.
if($Level -eq 'AFFECTED' -and $Architecture -eq 'x86' -and ($changeSet.Error -or (Select-VerificationPlan $changeSet.Paths).Full)){$Level='RELEASE'}
$runId=[guid]::NewGuid().ToString('N')
if($ReleaseVerify){$runId=$SnapshotId}
$reportRoot=Join-Path $root "build/reports/$($Level.ToLowerInvariant())-$((Get-Date).ToString('yyyyMMdd-HHmmss'))-$($runId.Substring(0,8))"
if($ReleaseVerify){$reportRoot=[IO.Path]::GetFullPath($ReportDirectory)}
$eventsRoot=Join-Path $reportRoot 'events'
$null=New-Item -ItemType Directory -Path $eventsRoot -Force
$consoleLog=Join-Path $reportRoot 'console.log'
Start-Transcript -Path $consoleLog -Force | Out-Null
$previousRunId=$env:SHANJIE_TEST_RUN_ID
$previousTimingsDirectory=$env:SHANJIE_TEST_TIMINGS_DIR
$previousLevel=$env:SHANJIE_TEST_LEVEL
$previousCoreReuse=$env:SHANJIE_REUSE_HEAVY_CORE_RESULTS
$previousSnapshotId=$env:SHANJIE_RELEASE_SNAPSHOT_ID
$previousSnapshotHash=$env:SHANJIE_RELEASE_SNAPSHOT_SHA256
$previousPermit=$env:SHANJIE_RELEASE_PACKAGING_PERMIT
$previousStopOnFailure=$env:SHANJIE_TEST_STOP_ON_FAILURE
$previousDiagnosticRun=$env:SHANJIE_DIAGNOSTIC_RUN
$env:SHANJIE_DIAGNOSTIC_RUN=if($DiagnosticRun){'1'}else{$null}
# A nested test invocation must not inherit another run's sealed inputs/permit.
$env:SHANJIE_RELEASE_SNAPSHOT_ID=$null
$env:SHANJIE_RELEASE_SNAPSHOT_SHA256=$null
$env:SHANJIE_RELEASE_PACKAGING_PERMIT=$null
$env:SHANJIE_TEST_STOP_ON_FAILURE=if($FailurePolicy -eq 'fail-fast'){'1'}else{$null}
$env:SHANJIE_TEST_LEVEL=$Level
$env:SHANJIE_REUSE_HEAVY_CORE_RESULTS=if(Test-BetaCoreResultReuse $Level ([bool]$CiSafe) ($channel.prerelease -eq $true)){'1'}else{$null}
$env:SHANJIE_TEST_RUN_ID=$runId
$env:SHANJIE_TEST_TIMINGS_DIR=$eventsRoot
$whole=[Diagnostics.Stopwatch]::StartNew()
$resourceSampler=$null
$changedPaths=@()
$pathReasons=[ordered]@{}
$selectedByPreset=[ordered]@{}
$unselectedByPreset=[ordered]@{}
$inventoryByPreset=[ordered]@{}
$schedulingByPreset=[ordered]@{}
$presets=@()
$testResults=@()
$ctestReports=@()
$diagnosticReports=@()
$diagnosticResults=@()
$stoppedAfterWave=$null
$overallStatus='passed'
$failureMessage=$null
$requestedLabels=[Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
$forceFull=$false
$skipTests=$false
$needsProduct=$false
$skipSettingsBuild=$false
$notes=[Collections.Generic.List[string]]::new()
$additionalVerification=@()

function Add-Label([string]$Label,[string]$Reason) {
    [void]$requestedLabels.Add($Label)
    $pathReasons[$Label]=$Reason
}
function Get-ChangedPathList([string]$Ref,[string]$Scope='Branch') {
    Get-VerificationChanges $root $Ref $Scope
}
function Test-DocumentationOnly([string]$Path) {
    return (Test-VerificationDocumentation $Path)
}
function Classify-ChangedPath([string]$Path) {
    if (Test-DocumentationOnly $Path) { $pathReasons[$Path]='Documentation-only change; no build or tests.'; return }
    $impact=Get-VerificationImpact $Path
    $pathReasons[$Path]=$impact.Reason
    if($impact.Full){$script:forceFull=$true}
    foreach($label in $impact.Labels){Add-Label $label "$Path`: $($impact.Reason)"}
}

try {
    if($Level -eq 'RELEASE'){
        $sourceStart=Get-ReleaseIdentity $root
        if(!$PlanOnly -and !$sourceStart.clean){throw 'Commit the intended source first; RELEASE requires a clean commit before building its snapshot.'}
    }
    if($Level -ne $requestedLevel){$notes.Add('Unbounded x86 impact: expanded AFFECTED to dual-architecture RELEASE; packaging still requires both architectures to pass.')}
    $changedPaths=@($changeSet.Paths)
    if ($changeSet.Error) { $forceFull=$true;$notes.Add($changeSet.Error) }
    if($Level -ne 'CI'){$notes.Add("Change scope=$ChangeScope; committed range=$($changeSet.Range); staged, unstaged and untracked paths are included. Narrow scopes do not validate older branch commits.")}
    foreach($path in $changedPaths){Classify-ChangedPath $path}
    $codeChanges=@($changedPaths | Where-Object { !(Test-DocumentationOnly $_) })
    if ($Level -in @('FAST','AFFECTED') -and $changedPaths.Count -and !$codeChanges.Count) { $skipTests=$true }
    if (!$changedPaths.Count -and !$changeSet.Error -and $Level -eq 'AFFECTED') { $skipTests=$true;$notes.Add('No changed paths were found; selected no affected tests.') }
    if ($forceFull -and $Level -eq 'AFFECTED') { $notes.Add('Impact could not be bounded safely; expanded selection to FULL.') }
    if ($Level -eq 'FAST' -and !$skipTests) {
        $requestedLabels.Clear()
        [void]$requestedLabels.Add('fast')
        if(!$pathReasons.Contains('fast')){$pathReasons['fast']='FAST source coverage and Rust unit smoke checks.'}
        if(!$changedPaths.Count -and !$changeSet.Error){$notes.Add('No changed paths were found; running the FAST smoke set.')}
    }
    if ($Level -eq 'AFFECTED' -and !$skipTests) {
        # Bounded impact runs only the mapped rows (plus their fixtures); FAST is its own level.
        if($forceFull){[void]$requestedLabels.Add('full')}
    }
    if ($Level -eq 'FULL') { $requestedLabels.Clear();[void]$requestedLabels.Add('full') }
    if ($Level -eq 'CI') { $requestedLabels.Clear();[void]$requestedLabels.Add('ci');$notes.Add('Fixed CI baseline: ignores change impact and never expands to FULL or builds the product.') }
    if ($Level -eq 'RELEASE') { $requestedLabels.Clear();[void]$requestedLabels.Add('full');[void]$requestedLabels.Add('release') }
    $skipTests = $skipTests -and $Level -in @('FAST','AFFECTED') -and !$forceFull
    if($Level -ne 'CI'){
        $additionalVerification=@(Get-AdditionalVerificationPlan -Paths $changedPaths -Labels @($requestedLabels) -CiSafe:$CiSafe)
        foreach($item in $additionalVerification){
            Write-Host "[$($item.kind)] $($item.id): $($item.reason)"
            if($item.command){Write-Host "  $($item.command)"}
        }
        if($additionalVerification.Count){Write-Host 'Advisories only: planned CTest rows and extra checks are not PASS results. Credit actual matching JUnit/JSON evidence; do not run legacy wrappers again for those cases.'}
    }
    $presetLabels=[ordered]@{}
    foreach($preset in @('windows-x64')+@($(if($Level -eq 'RELEASE' -or ($Level -eq 'AFFECTED' -and $Architecture -eq 'x86')){'windows-x86'}))|Where-Object{$_}){
        $presetLabels[$preset]=@(if(!$skipTests){Get-VerificationPresetLabels $Level $Architecture $preset @($requestedLabels)})
    }
    if($PlanOnly){
        $overallStatus='planned'
        $notes.Add('Plan only: CMake inventory, builds and tests were not executed.')
        Write-Host "Requested CTest labels: $(@($requestedLabels) -join ', '); skip=$skipTests"
        Write-Host "Change scope: $ChangeScope; committed range: $($changeSet.Range); effective base: $($changeSet.EffectiveBase)"
        foreach($path in $changedPaths){Write-Host "$path : $($pathReasons[$path])"}
        return
    }
    $resourceSampler=Start-ResourceSampler
    $presets=@(if(!$skipTests){'windows-x64'})
    if($Level -eq 'RELEASE'){$presets+=@('windows-x86')}
    if($ReleaseVerify){$presets=@("windows-$Architecture")}
    if(!$skipTests -and $Level -eq 'AFFECTED' -and $Architecture -eq 'x86'){$presets+=@('windows-x86')}
    if($Level -eq 'RELEASE'){
        # Build both architectures before freezing any input or linking harnesses.
        if($ReleaseVerify){
            $snapshot=Get-ReleaseSnapshot $root $SnapshotId $SnapshotHash -VerifyFiles -AllowDiagnostic:$DiagnosticRun
            if($snapshot.source.commit -cne $sourceStart.commit -or $snapshot.source.version -cne $sourceStart.version){throw 'Verification snapshot belongs to another source.'}
        }else{
            Invoke-Timed -Name 'Build both release architectures' -Category 'build.product' -Details @{architecture='all'} -Action {
                & "$PSScriptRoot/build.ps1" -Architecture all -PackageTargetsOnly -RefreshContributors
                & "$PSScriptRoot/prepare-licenses.ps1"
            }
            $snapshot=Invoke-Timed -Name 'Seal dual-architecture release snapshot' -Category 'release.snapshot' -Action {New-ReleaseSnapshot $root $runId $sourceStart}
        }
        $env:SHANJIE_RELEASE_SNAPSHOT_ID=$snapshot.id
        $env:SHANJIE_RELEASE_SNAPSHOT_SHA256=$snapshot.sha256
        $needsProduct=$true
    }
    foreach($preset in $presets) {
        Invoke-Timed -Name "CMake configure ($preset)" -Category 'build.cmake.configure' -Details @{preset=$preset} -Action {
            $nativeRoot=if($snapshot){Join-Path $snapshot.root 'native'}else{''}
            & cmake --preset $preset "-DSHANJIE_RELEASE_NATIVE_ROOT=$nativeRoot"
            if($LASTEXITCODE){throw "CMake configure failed for $preset."}
        }
    }

    foreach($preset in $presets) {
        $binaryDirectory=Join-Path $root "build/cmake/$preset"
        $inventory=Get-CtestInventory $binaryDirectory
        $inventoryByPreset[$preset]=$inventory
        $labels=@(Get-VerificationPresetLabels $Level $Architecture $preset @($requestedLabels))
        if($skipTests){$labels=@()}
        $selection=Get-SelectedTests $inventory $labels $preset
        if($ReleaseVerify){
            $selection.Selected=@($selection.Selected | Where-Object name -NotIn 'full.core-suite','release.package')
        }
        if($CiPartition){
            $ciSelection=Get-CiSelection $snapshot $CiPartition $reportRoot $inventory $preset
            if(@($ciSelection.selected | Where-Object {$_ -notin $selection.Selected.name}).Count){
                throw 'The CI partition includes tests outside the authorized RELEASE selection.'
            }
            $selection.Selected=@($selection.Selected | Where-Object name -In $ciSelection.selected)
        }
        if($Level -eq 'CI'){Assert-FixedCiSelection $selection.Selected}
        $selectedByPreset[$preset]=$selection.Selected
        $unselectedByPreset[$preset]=$selection.Omitted
        $needsProduct=$Level -ne 'CI' -and ($needsProduct -or [bool](@($selection.Selected | Where-Object { ($_.labels | Where-Object { $_ -in @('tsf','english','submission','word','private-desktop','smoke','models','ui','mode','package') }) }).Count))
    }

    if ($Level -eq 'AFFECTED' -and !$forceFull) {
        $needsUiOutput = [bool](@($changedPaths | Where-Object { $_ -match '^(ui/|scripts/verify-ui\.ps1$|tests/candidate_host_smoke\.cpp$)' }).Count) -or
            [bool](@($selectedByPreset.Values | ForEach-Object { $_ } | Where-Object { $_.name -match '^release\.ui\.(candidate\.|verify$|setup$)' }).Count)
        $skipSettingsBuild = !$needsUiOutput
        if ($skipSettingsBuild) { $notes.Add('AFFECTED product prerequisites omit WinUI publish because no changed path or selected interactive UI case needs it; FULL and RELEASE still include WinUI publish.') }
    }

    if($snapshot.diagnostic){
        $notes.Add('Resume uses a sealed snapshot of the selected tests and their current build inputs.')
    } elseif($Level -eq 'RELEASE'){
        $notes.Add('Both product architectures were built and sealed before CMake configuration. All release tests and packaging use that snapshot.')
    } elseif($Level -eq 'FULL' -or ($Level -eq 'AFFECTED' -and $forceFull)) {
        $buildArchitecture='x64'
        Invoke-Timed -Name "Build $buildArchitecture release product" -Category 'build.product' -Details @{architecture=$buildArchitecture;incremental='Cargo, WinUI, model and data receipts'} -Action {
            & "$PSScriptRoot/build.ps1" -Architecture $buildArchitecture
        }
        $needsProduct=$true
    } elseif($needsProduct) {
        $buildArchitecture=if($Architecture -eq 'x86' -and $Level -eq 'AFFECTED'){'all'}else{'x64'}
        Invoke-Timed -Name "Build $buildArchitecture product prerequisites" -Category 'build.product' -Details @{architecture=$buildArchitecture;incremental='Cargo, WinUI, model and data receipts'} -Action {
            if ($skipSettingsBuild) { & "$PSScriptRoot/build.ps1" -Architecture $buildArchitecture -SkipSettings }
            else { & "$PSScriptRoot/build.ps1" -Architecture $buildArchitecture }
        }
    }

    if(!$skipTests) {
        foreach($preset in $presets) {
            $selected=@($selectedByPreset[$preset]|Where-Object name -NE 'release.package')
            if($CiPartition){$selected=@($selected|Where-Object name -NotIn @($ciSelection.reused.Keys))}
            if(!$selected.Count){continue}
            if($snapshot){$null=Get-ReleaseSnapshot $root $snapshot.id $snapshot.sha256 -VerifyFiles -AllowDiagnostic:$DiagnosticRun}
            Invoke-CmakeBuild $preset $selected
            $binaryDirectory=Join-Path $root "build/cmake/$preset"
            $costDataPath=Get-CtestCostDataPath $binaryDirectory
            # Diagnostics use one CTest invocation per partition. CTest itself keeps fixture,
            # resource-lock and processor semantics; no later wave is lost after a failed row.
            $waves=if($DiagnosticRun){@([pscustomobject]@{tag='diagnose';tests=$selected;exclude_setup_fixtures=@();reason='Collect independent failures without a wave gate.'})}else{@(Get-CtestExecutionWaves $inventoryByPreset[$preset] $selected)}
            $schedulingByPreset[$preset]=[ordered]@{
                cost_data_path=$costDataPath
                cost_data_existed_before=(Test-Path -LiteralPath $costDataPath)
                waves=@($waves | ForEach-Object { [ordered]@{ tag=$_.tag; count=$_.tests.Count; tests=@($_.tests | ForEach-Object name); exclude_setup_fixtures=$_.exclude_setup_fixtures; reason=$_.reason } })
            }
            $priorFailed=@(if($waves.Count -gt 1){Read-CtestPreviousFailures $costDataPath})
            for($waveIndex=0;$waveIndex -lt $waves.Count;$waveIndex++) {
                $wave=$waves[$waveIndex]
                Invoke-CtestSelection $preset $binaryDirectory $wave.tests -ReportTag $wave.tag -ExcludeFixtureSetup $wave.exclude_setup_fixtures
                if($priorFailed.Count -and $waveIndex -lt ($waves.Count - 1)){
                    $upcoming=[Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
                    for($nextIndex=$waveIndex+1;$nextIndex -lt $waves.Count;$nextIndex++){
                        foreach($upcomingRow in $waves[$nextIndex].tests){[void]$upcoming.Add($upcomingRow.name)}
                    }
                    $carryOver=@($priorFailed | Where-Object { $upcoming.Contains($_) })
                    if($carryOver.Count){Merge-CtestPreviousFailures $costDataPath $carryOver}
                }
            }
            $schedulingByPreset[$preset]['cost_data_exists_after']=(Test-Path -LiteralPath $costDataPath)
            if($snapshot){
                $null=Get-ReleaseSnapshot $root $snapshot.id $snapshot.sha256 -VerifyFiles -AllowDiagnostic:$DiagnosticRun
                if(!$CiPartition -or 'RuntimePayload' -in $ciSelection.fixtures){
                    Assert-ReleaseRuntimeFixture $snapshot (Join-Path $root "build/cmake/$preset/test-payload-$($snapshot.id)") $preset.Substring(8)
                }
            }
        }
    }
    if($snapshot -and !$ReleaseVerify){
        $prepackRows=@($selectedByPreset.Values|ForEach-Object{$_}|Where-Object name -NE 'release.package')
        $prepackCases=@($prepackRows|ForEach-Object{[pscustomobject]@{name=$_.name;preset=$_.preset;selected=$true;reason=$_.reason}})
        $prepackTimings=@(Get-ChildItem -LiteralPath $eventsRoot -Filter '*.json'|ForEach-Object{Get-Content -LiteralPath $_.FullName -Raw|ConvertFrom-Json})
        $permitRecord=[ordered]@{schema=4;level='RELEASE';status='tests-passed';ci_safe=[bool]$CiSafe;ctest=$ctestReports;results=@(Read-CtestResults $ctestReports);selection=@{selected=$prepackRows};subcases=@(Read-HarnessCaseResults $prepackCases $prepackTimings);release=@{architectures=@('x64','x86');candidate_id=$runId;snapshot_sha256=$snapshot.sha256}}
        $packagingPermit=New-ReleasePackagingPermit $root (Join-Path $reportRoot 'packaging-permit.json') $permitRecord
        $env:SHANJIE_RELEASE_PACKAGING_PERMIT=$packagingPermit.path
        $packageRows=@($selectedByPreset['windows-x64']|Where-Object name -EQ 'release.package')
        if($packageRows.Count -ne 1){throw 'RELEASE inventory must contain exactly one deferred package test.'}
        Invoke-CtestSelection 'windows-x64' (Join-Path $root 'build/cmake/windows-x64') $packageRows -ReportTag 'package'
        $null=Get-ReleaseSnapshot $root $snapshot.id $snapshot.sha256 -VerifyFiles
    }
} catch {
    $overallStatus='failed'
    $failureMessage=$_.Exception.Message
    Write-Host "FAILED: $failureMessage"
    if($DiagnosticTests -and $DiagnosticTests.Count -and !$PlanOnly -and $inventoryByPreset.Count){
        Write-Host "Running explicitly requested post-failure diagnostic tests: $($DiagnosticTests -join ', ')"
        foreach($diagPreset in $inventoryByPreset.Keys){
            $inv=$inventoryByPreset[$diagPreset]
            if(!$inv -or !$inv.tests){continue}
            $matched=@($inv.tests | Where-Object { $_.name -in $DiagnosticTests } | ForEach-Object { [pscustomobject]@{name=$_.name;preset=$diagPreset} })
            if(!$matched.Count){continue}
            try {
                Invoke-CmakeBuild $diagPreset $matched
                Invoke-CtestSelection $diagPreset (Join-Path $root "build/cmake/$diagPreset") $matched -ReportTag 'diag' -DiagnosticOnly
            } catch {
                $notes.Add("Post-failure diagnostic execution on $diagPreset reported failure: $($_.Exception.Message)")
            }
        }
    }
} finally {
    $whole.Stop()
    $resourceUsage=Stop-ResourceSampler $resourceSampler
    try { $testResults=@(Read-CtestResults $ctestReports) }
    catch { $overallStatus='failed';$failureMessage=$_.Exception.Message;$notes.Add("Could not read CTest JUnit: $failureMessage") }
    if($diagnosticReports.Count){
        try { $diagnosticResults=@(Read-CtestResults $diagnosticReports) }
        catch { $notes.Add("Could not read diagnostic CTest JUnit: $($_.Exception.Message)") }
    }
    $firstFailure=$testResults | Where-Object { $_.status -ne 'passed' } | Select-Object -First 1
    $observed=[Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
    foreach($result in $testResults){[void]$observed.Add("$($result.preset)::$($result.name)")}
    $executedCount=$testResults.Count
    if($CiPartition -and !$DiagnosticRun){
        foreach($name in $ciSelection.reused.Keys){
            $testResults+=,[pscustomobject]@{name=$name;preset="windows-$Architecture";status='passed';evidence_mode='reused';
                duration_seconds=0;attempts=@();source=$ciSelection.reused[$name]}
            [void]$observed.Add("windows-${Architecture}::$name")
        }
    }
    foreach($selected in @($selectedByPreset.Values | ForEach-Object { $_ })) {
        $key="$($selected.preset)::$($selected.name)"
        if(!$observed.Contains($key)){
            $notRunReason=if($overallStatus -eq 'failed' -and $FailurePolicy -eq 'fail-fast' -and $firstFailure){"Stopped early after failure in $($firstFailure.preset)::$($firstFailure.name)."}elseif($overallStatus -eq 'failed'){'CTest did not return a JUnit result; see the stage failure and log.'}else{'Selected in the plan but not started.'}
            $testResults+=,[pscustomobject]@{name=$selected.name;class=$null;preset=$selected.preset;status='not-run';duration_seconds=$null;failure=$null;reason=$notRunReason;log=$null}
        }
    }
    $notRunRows=@($testResults | Where-Object status -eq 'not-run')
    if($overallStatus -eq 'passed' -and @($testResults | Where-Object status -NE 'passed').Count){
        $overallStatus='failed'
        $failureMessage='Some selected tests failed or did not run; see the per-test results and CTest logs.'
    }
    $timingEvents=@(Get-ChildItem -LiteralPath $eventsRoot -Filter '*.json' -File -ErrorAction SilentlyContinue | ForEach-Object { Get-Content -LiteralPath $_.FullName -Raw | ConvertFrom-Json })
    $timings=@(Get-ExclusiveTestTimings $timingEvents | Sort-Object started_utc)
    foreach($hit in $timings|Where-Object{ $_.category -eq 'core.result-cache' -and $_.details.cache -eq 'hit' }){
        $notes.Add("Core assertions reused a verified passing result instead of executing again: $($hit.details.receipt)")
        foreach($result in $testResults|Where-Object name -eq $hit.test_name){$result|Add-Member -NotePropertyName core_result_reused -NotePropertyValue $true}
    }
    foreach($hit in $timings|Where-Object{ $_.category -eq 'core.heavy-result-cache' -and $_.details.cache -eq 'hit' }){
        $reused=@($hit.details.binaries)
        $notes.Add("Beta release reused prior passing results for $($reused -join ', '): $($hit.details.receipt). These binaries did not run again.")
        foreach($result in $testResults|Where-Object name -eq $hit.test_name){$result|Add-Member -NotePropertyName core_reused_binaries -NotePropertyValue $reused}
    }
    $caseRows=@(
        foreach($row in $selectedByPreset.Values | ForEach-Object { $_ }){[pscustomobject]@{name=$row.name;preset=$row.preset;reason=$row.reason;selected=$true}}
        foreach($row in $unselectedByPreset.Values | ForEach-Object { $_ }){[pscustomobject]@{name=$row.name;preset=$row.preset;reason=$row.reason;selected=$false}}
    )
    $subcases=@(Read-HarnessCaseResults $caseRows $timings)
    if($overallStatus -eq 'passed' -and @($subcases | Where-Object { $_.selected -and $_.status -ne 'passed' }).Count){
        $overallStatus='failed';$failureMessage='Some selected harness combinations did not pass or did not run; see subcases.'
    }
    $allSelected=@($selectedByPreset.Values | ForEach-Object { $_ })
    $allOmitted=@($unselectedByPreset.Values | ForEach-Object { $_ })
    if($skipTests){$allOmitted+=,[pscustomobject]@{name='CTest inventory';labels=@();reason='Inventory was not configured because this change needs no build or tests.';preset=$null}}
    if(!$skipTests){
        foreach($preset in $presets | Where-Object { $_ -notin $inventoryByPreset.Keys }){
            $allOmitted+=,[pscustomobject]@{name='CTest inventory';labels=@();reason='CMake configuration or CTest inventory failed before test rows could be listed.';preset=$preset}
        }
    }
    if($Level -eq 'RELEASE'){
        try {
            $sourceEnd=Get-ReleaseIdentity $root
            if($overallStatus -eq 'passed' -and (!$sourceStart.clean -or !$sourceEnd.clean -or $sourceStart.commit -cne $sourceEnd.commit -or $sourceStart.version -cne $sourceEnd.version)){throw 'Release source changed during acceptance.'}
            $releaseData=[ordered]@{source_start=$sourceStart;source_end=$sourceEnd;architectures=@('x64','x86');candidate_id=$runId;snapshot_sha256=$snapshot.sha256;packaging_permit=$packagingPermit.path;artifacts=$null}
            if($overallStatus -eq 'passed' -and !$ReleaseVerify){
                $null=Get-ReleaseSnapshot $root $snapshot.id $snapshot.sha256 -VerifyFiles -AllowDiagnostic:$DiagnosticRun
                Assert-ReleasePackageCopy $snapshot (Join-Path $root "build/release-candidates/$runId/package")
                $releaseData.artifacts=Get-ReleaseArtifacts $root $runId $ctestReports $packagingPermit.path
            }
        }catch{$overallStatus='failed';$failureMessage=$_.Exception.Message}
    }
    $report=[ordered]@{
        schema=if($DiagnosticRun){'diagnostic-1'}elseif($CiPartition){6}elseif($Level -eq 'RELEASE'){4}else{3}
        diagnostic=[bool]$DiagnosticRun
        diagnostic_partition=if($DiagnosticRun){$CiPartition}else{$null}
        version=$version
        commit=if($sourceEnd){$sourceEnd.commit}else{(& git -C $root rev-parse HEAD)}
        worktree_dirty=if($sourceEnd){!$sourceEnd.clean}else{[bool](@(& git -C $root status --porcelain --untracked-files=normal).Count)}
        level=$Level
        requested_level=$requestedLevel
        architecture=$Architecture
        plan_only=[bool]$PlanOnly
        status=$overallStatus
        wall_seconds=[Math]::Round($whole.Elapsed.TotalSeconds,3)
        ctest_parallel=$Jobs
        resource_usage=$resourceUsage
        base_ref=$BaseRef
        change_scope=$ChangeScope
        change_range=$changeSet.Range
        changed_paths=$changedPaths
        impact_reasons=$pathReasons
        additional_verification=$additionalVerification
        verification_summary=(Get-VerificationCompletion $Level $overallStatus $additionalVerification $skipTests)
        selection=[ordered]@{selected=$allSelected;not_selected=$allOmitted;requested_labels=@($requestedLabels);preset_labels=$presetLabels;notes=@($notes);reason=if($Level -eq 'CI'){'Fixed CI baseline; no impact expansion.'}elseif($skipTests){'Documentation-only or no changes.'}elseif($forceFull -and $Level -eq 'AFFECTED'){'Conservative FULL expansion with additional mapped regressions retained.'}else{"$Level change-impact selection."}}
        results=$testResults
        subcases=$subcases
        flaky_tests=@($testResults | Where-Object flaky | ForEach-Object name)
        release=$releaseData
        timings=$timings
        ctest=$ctestReports
        retry_failures=[bool]$RetryFailures
        ci_safe=[bool]$CiSafe
        release_verify=([bool]$ReleaseVerify -and !$DiagnosticRun)
        failure_handling=[ordered]@{
            policy=$FailurePolicy
            stop_on_failure=($FailurePolicy -eq 'fail-fast')
            stopped_early=($overallStatus -eq 'failed' -and $FailurePolicy -eq 'fail-fast' -and $notRunRows.Count -gt 0)
            stopped_after_wave=$stoppedAfterWave
            executed_tests=$executedCount
            not_run_tests=$notRunRows.Count
            not_run_names=@($notRunRows | ForEach-Object name)
            first_failure=if($firstFailure){[ordered]@{name=$firstFailure.name;preset=$firstFailure.preset;status=$firstFailure.status;duration_seconds=$firstFailure.duration_seconds;failure=$firstFailure.failure;log=$firstFailure.log;junit=$firstFailure.junit}}else{$null}
            diagnostics=[ordered]@{requested=@($DiagnosticTests);reports=$diagnosticReports;results=$diagnosticResults}
        }
        scheduling=[ordered]@{
            schedule_random=$false
            test_load=$TestLoad
            core_cost_history=(Join-Path $root 'build/test/core-cost-data.json')
            presets=$schedulingByPreset
        }
        cache=[ordered]@{cmake='incremental targets keyed by source and architecture';cargo='Cargo fingerprint cache';models='content hashes and pinned input receipts';ui='source/toolchain key plus output hashes';worktree_cache='reused when valid'}
        comparison=[ordered]@{legacy_seconds=$null;full_seconds=$null;saved_seconds=$null;speedup_percent=$null;status='not-measured';benchmark_command='pwsh -File scripts/benchmark-verification.ps1'}
        junit=$ctestReports
        console_log=$consoleLog
        failure=$failureMessage
        generated_utc=[DateTimeOffset]::UtcNow.ToString('O')
    }
    if($DiagnosticRun -and $snapshot -and $testResults){
        $runtimeBinaries=[ordered]@{}
        foreach($entry in $snapshot.files.GetEnumerator()){
            if($entry.Key -match '\.(?:dll|exe|lib)$'){$runtimeBinaries[$entry.Key]=$entry.Value}
        }
        $harnesses=[ordered]@{}
        $catalog=Get-Content -LiteralPath "$($snapshot.root)/ci-plan.json" -Raw | ConvertFrom-Json
        $passedNames=@($testResults | Where-Object status -eq 'passed' | ForEach-Object name)
        foreach($row in $catalog.rows | Where-Object {$_.preset -eq "windows-$Architecture" -and $_.name -in $passedNames}){
            $index=[array]::IndexOf([object[]]$row.command,'-HarnessPath')
            if($index -ge 0){
                $harness=$row.command[$index+1]
                if(Test-Path -LiteralPath $harness -PathType Leaf){
                    $harnesses[$row.name]=(Get-FileHash -LiteralPath $harness).Hash.ToLowerInvariant()
                }
            }
        }
        $report['diagnostic_binaries']=@{runtime=$runtimeBinaries;harnesses=$harnesses}
        $report['run_id']=$env:GITHUB_RUN_ID
        $report['run_attempt']=$env:GITHUB_RUN_ATTEMPT
    }
    $json=Join-Path $reportRoot 'report.json'
    [IO.File]::WriteAllText($json,($report|ConvertTo-Json -Depth 18),[Text.UTF8Encoding]::new($false))
    Write-Host "Test report: $json"
    Write-Host "Verification scope: $($report.verification_summary.status); follow-up required=$($report.verification_summary.follow_up_required)"
    Write-Host "Selected CTest rows: $($allSelected.Count); not selected: $($allOmitted.Count); elapsed: $($whole.Elapsed.TotalSeconds.ToString('F3'))s"
    Stop-Transcript | Out-Null
    if($ReleaseVerify -and !$DiagnosticRun){
        if($CiPartition -and $overallStatus -eq 'passed'){
            Complete-CiTestReport $snapshot $reportRoot $CiPartition
        }
        $receipt=@{schema=if($CiPartition){6}else{1};architecture=$Architecture;status=$overallStatus;commit=$sourceEnd.commit;
            version=$sourceEnd.version;partition=$CiPartition;snapshot_id=$snapshot.id;snapshot_sha256=$snapshot.sha256;
            run_id=$env:GITHUB_RUN_ID;run_attempt=$env:GITHUB_RUN_ATTEMPT;root=$reportRoot;
            files=(Get-RelativeFileEntries -Root $reportRoot -Paths @('.') -RequirePaths)}
        $receipt | ConvertTo-Json -Depth 10 | Set-Content (Join-Path $reportRoot 'evidence.json') -Encoding utf8NoBOM
    }
    $env:SHANJIE_TEST_RUN_ID=$previousRunId
    $env:SHANJIE_TEST_TIMINGS_DIR=$previousTimingsDirectory
    $env:SHANJIE_TEST_LEVEL=$previousLevel
    $env:SHANJIE_REUSE_HEAVY_CORE_RESULTS=$previousCoreReuse
    $env:SHANJIE_RELEASE_SNAPSHOT_ID=$previousSnapshotId
    $env:SHANJIE_RELEASE_SNAPSHOT_SHA256=$previousSnapshotHash
    $env:SHANJIE_RELEASE_PACKAGING_PERMIT=$previousPermit
    $env:SHANJIE_TEST_STOP_ON_FAILURE=$previousStopOnFailure
    $env:SHANJIE_DIAGNOSTIC_RUN=$previousDiagnosticRun
}
if($overallStatus -ne 'passed'){throw $failureMessage}
if($Level -eq 'RELEASE' -and !$ReleaseVerify -and $CiSafe -and $env:GITHUB_ACTIONS -eq 'true'){
    & "$PSScriptRoot/package.ps1" -ExportCiArtifact -ReportPath $json
}
