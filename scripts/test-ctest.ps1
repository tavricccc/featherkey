# Dot-sourced by test.ps1: CTest discovery, fixture scheduling and execution share run state.
function Get-CtestInventory([string]$BinaryDirectory) {
    $raw=& ctest --test-dir $BinaryDirectory -C Release --show-only=json-v1 2>&1
    if ($LASTEXITCODE) { throw "CTest inventory failed for $BinaryDirectory`: $raw" }
    $text=($raw | Out-String).Trim()
    return (ConvertFrom-Json -InputObject $text)
}
function Get-TestLabels($Test) {
    $property=$Test.properties | Where-Object name -eq 'LABELS' | Select-Object -First 1
    if (!$property) { return @() }
    return @($property.value | ForEach-Object { ([string]$_ -split ';') })
}
function Get-TestFixtureProperty($Test,[string]$PropertyName) {
    $property=$Test.properties | Where-Object name -eq $PropertyName | Select-Object -First 1
    if (!$property) { return @() }
    return @($property.value | ForEach-Object { ([string]$_ -split ';') })
}
function Get-TestNumericProperty($Test,[string]$PropertyName,[double]$DefaultValue=0) {
    $property=$Test.properties | Where-Object name -eq $PropertyName | Select-Object -First 1
    if (!$property -or $null -eq $property.value) { return $DefaultValue }
    $parsed=0.0
    if ([double]::TryParse([string]$property.value,[Globalization.NumberStyles]::Float,[Globalization.CultureInfo]::InvariantCulture,[ref]$parsed)) { return $parsed }
    return $DefaultValue
}
function Get-CtestCostDataPath([string]$BinaryDirectory) {
    Join-Path $BinaryDirectory 'Testing/Temporary/CTestCostData.txt'
}
function Read-CtestPreviousFailures([string]$CostDataPath) {
    if (!$CostDataPath -or !(Test-Path -LiteralPath $CostDataPath)) { return @() }
    $lines = Get-Content -LiteralPath $CostDataPath
    $sepIndex = [Array]::IndexOf($lines, '---')
    if ($sepIndex -lt 0 -or $sepIndex -ge ($lines.Count - 1)) { return @() }
    return @($lines[($sepIndex + 1)..($lines.Count - 1)] | ForEach-Object { $_.Trim() } | Where-Object { $_ })
}
function Merge-CtestPreviousFailures([string]$CostDataPath, [string[]]$PreservedNames) {
    if (!$CostDataPath -or !$PreservedNames -or !$PreservedNames.Count -or !(Test-Path -LiteralPath $CostDataPath)) { return }
    $lines = @(Get-Content -LiteralPath $CostDataPath)
    $sepIndex = [Array]::IndexOf($lines, '---')
    $costRows = if ($sepIndex -ge 0) { if ($sepIndex -gt 0) { @($lines[0..($sepIndex - 1)]) } else { @() } } else { $lines }
    $existing = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    $failedRows = [Collections.Generic.List[string]]::new()
    if ($sepIndex -ge 0 -and $sepIndex -lt ($lines.Count - 1)) {
        foreach ($entry in $lines[($sepIndex + 1)..($lines.Count - 1)]) {
            $trimmed = $entry.Trim()
            if ($trimmed -and $existing.Add($trimmed)) { $failedRows.Add($trimmed) }
        }
    }
    foreach ($name in $PreservedNames) {
        if ($name -and $existing.Add($name)) { $failedRows.Add($name) }
    }
    $output = [Collections.Generic.List[string]]::new()
    foreach ($row in $costRows) { $output.Add($row) }
    $output.Add('---')
    foreach ($row in $failedRows) { $output.Add($row) }
    [IO.File]::WriteAllText($CostDataPath, (($output -join "`n") + "`n"), [Text.UTF8Encoding]::new($false))
}
# Separate multi-processor heavy suites (e.g. full.core-suite with PROCESSORS 4)
# into an upfront priority wave so CTest's single-slot backfill cannot starve
# them behind dozens of short 1-processor tests.
# When both FAST baseline checks and broader regressions are selected, gate
# subsequent waves behind the FAST baseline so baseline failures stop early.
function Get-CtestExecutionWaves($Inventory,[object[]]$Selected) {
    if (!$Selected -or !$Selected.Count) { return @() }
    $byName=@{}
    if ($Inventory -and $Inventory.tests) {
        foreach ($item in $Inventory.tests) { $byName[$item.name]=$item }
    }
    $waves=[Collections.Generic.List[object]]::new()
    $assigned=[Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
    $completedFixtures=[Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)

    $fastRows=@(
        foreach ($row in $Selected) {
            $meta=$byName[$row.name]
            $labels=if($meta){@(Get-TestLabels $meta)}else{@()}
            if ('fast' -in $labels) { $row }
        }
    )
    if ($fastRows.Count -and $fastRows.Count -lt $Selected.Count) {
        $fastReq=[Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
        foreach ($row in $fastRows) {
            $meta=$byName[$row.name]
            if ($meta) {
                foreach ($fixture in (Get-TestFixtureProperty $meta 'FIXTURES_REQUIRED')) {
                    if ($fixture) { [void]$fastReq.Add($fixture) }
                }
            }
        }
        $fastWave=[Collections.Generic.List[object]]::new()
        foreach ($row in $Selected) {
            $meta=$byName[$row.name]
            if (!$meta) { continue }
            $setups=@(Get-TestFixtureProperty $meta 'FIXTURES_SETUP' | Where-Object { $_ -and $fastReq.Contains($_) })
            if ($setups.Count -and $assigned.Add($row.name)) {
                $fastWave.Add($row)
                foreach ($fixture in $setups) { [void]$completedFixtures.Add($fixture) }
            }
        }
        foreach ($row in $fastRows) {
            if ($assigned.Add($row.name)) {
                $fastWave.Add($row)
                $meta=$byName[$row.name]
                if ($meta) {
                    foreach ($fixture in (Get-TestFixtureProperty $meta 'FIXTURES_SETUP')) {
                        if ($fixture) { [void]$completedFixtures.Add($fixture) }
                    }
                }
            }
        }
        if ($fastWave.Count -lt $Selected.Count) {
            $waves.Add([pscustomobject]@{
                tag='fast'
                tests=@($fastWave)
                exclude_setup_fixtures=@()
                reason='FAST baseline gate runs first so baseline failures stop before heavy suites and broader regressions.'
            })
        } else {
            $assigned.Clear()
            $completedFixtures.Clear()
        }
    }

    $remainingPool=@($Selected | Where-Object { !$assigned.Contains($_.name) })
    $heavyMultiProc=@(
        foreach ($row in $remainingPool) {
            $meta=$byName[$row.name]
            if ($meta -and (Get-TestNumericProperty $meta 'PROCESSORS' 1) -ge 2) { $row }
        }
    )
    if ($heavyMultiProc.Count) {
        $excludeBeforeHeavy=@($completedFixtures | Sort-Object)
        $requiredFixtures=[Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
        foreach ($row in $heavyMultiProc) {
            $meta=$byName[$row.name]
            if ($meta) {
                foreach ($fixture in (Get-TestFixtureProperty $meta 'FIXTURES_REQUIRED')) {
                    if ($fixture -and !$completedFixtures.Contains($fixture)) { [void]$requiredFixtures.Add($fixture) }
                }
            }
        }
        $heavyWave=[Collections.Generic.List[object]]::new()
        foreach ($row in $remainingPool) {
            $meta=$byName[$row.name]
            if (!$meta) { continue }
            $setups=@(Get-TestFixtureProperty $meta 'FIXTURES_SETUP' | Where-Object { $_ -and $requiredFixtures.Contains($_) })
            if ($setups.Count -and $assigned.Add($row.name)) {
                $heavyWave.Add($row)
                foreach ($fixture in $setups) { [void]$completedFixtures.Add($fixture) }
            }
        }
        foreach ($row in $heavyMultiProc) {
            if ($assigned.Add($row.name)) {
                $heavyWave.Add($row)
                $meta=$byName[$row.name]
                if ($meta) {
                    foreach ($fixture in (Get-TestFixtureProperty $meta 'FIXTURES_SETUP')) {
                        if ($fixture) { [void]$completedFixtures.Add($fixture) }
                    }
                }
            }
        }
        $postHeavy=@($Selected | Where-Object { !$assigned.Contains($_.name) })
        if ($waves.Count -gt 0 -or $postHeavy.Count -gt 0) {
            $waves.Add([pscustomobject]@{
                tag='heavy'
                tests=@($heavyWave)
                exclude_setup_fixtures=$excludeBeforeHeavy
                reason='Priority wave for multi-processor heavy suites so 1-processor tests cannot starve them via backfill.'
            })
        } else {
            $assigned.Clear()
            $completedFixtures.Clear()
        }
    }

    $finalRemaining=@($Selected | Where-Object { !$assigned.Contains($_.name) })
    if ($waves.Count -eq 0) {
        return @(
            [pscustomobject]@{
                tag=''
                tests=@($Selected)
                exclude_setup_fixtures=@()
                reason='Single wave ordered by CTest per-architecture CTestCostData.txt and initial COST hints.'
            }
        )
    }
    if ($finalRemaining.Count) {
        $waves.Add([pscustomobject]@{
            tag='remaining'
            tests=@($finalRemaining)
            exclude_setup_fixtures=@($completedFixtures | Sort-Object)
            reason='Remaining 1-processor tests scheduled longest-first by per-architecture CTestCostData.txt and initial COST.'
        })
    }
    return @($waves)
}
function Get-SelectedTests($Inventory,[string[]]$Levels,[string]$Preset) {
    $selected=[Collections.Generic.List[object]]::new()
    $omitted=[Collections.Generic.List[object]]::new()
    foreach($test in $Inventory.tests) {
        $labels=Get-TestLabels $test
        $matches=@($labels | Where-Object { $_ -in $Levels })
        if($matches.Count -and $CiSafe -and 'ui' -in $labels -and 'ci-safe' -notin $labels) {
            $omitted.Add([pscustomobject]@{name=$test.name;labels=$labels;reason='Skipped in CI-safe mode: interactive WinUI/candidate-host checks require a local Windows verification session; CI still compiles the WinUI project.';preset=$Preset})
            continue
        }
        if ($matches.Count) {
            $reason=if($Level -in @('FAST','AFFECTED')) { ($matches | ForEach-Object { if($pathReasons.Contains($_)){$pathReasons[$_]}else{"Selected by $Level level."} }) -join ' ' } else { "$Level level selects the $($matches -join ', ') test group." }
            $selected.Add([pscustomobject]@{name=$test.name;labels=$labels;reason=$reason;preset=$Preset})
        } else {
            $reason=if($skipTests){'Documentation-only change; build and test not needed.'}elseif($Level -eq 'CI'){'Outside the fixed CI baseline; full product and desktop acceptance run locally or before release.'}elseif($Level -eq 'FAST'){'Outside the FAST smoke set.'}elseif($Level -eq 'AFFECTED'){'No selected label matches the changed modules.'}elseif($Level -eq 'FULL'){'Release-only check; outside FULL.'}elseif($Level -eq 'RELEASE' -and $Preset -eq 'windows-x86' -and $test.name -notlike 'release.*'){'x64 FULL suites are already run on the x64 preset; this x86 pass contains only x86 release checks.'}else{'Test is not selected for this architecture preset.'}
            $omitted.Add([pscustomobject]@{name=$test.name;labels=$labels;reason=$reason;preset=$Preset})
        }
    }
    $requiredFixtures=[Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
    foreach($test in $Inventory.tests | Where-Object name -In $selected.name) { foreach($fixture in (Get-TestFixtureProperty $test 'FIXTURES_REQUIRED')) { if($fixture){[void]$requiredFixtures.Add($fixture)} } }
    if($requiredFixtures.Count) {
        foreach($test in $Inventory.tests) {
            $setup=Get-TestFixtureProperty $test 'FIXTURES_SETUP'
            $missing=@($setup | Where-Object { $_ -in $requiredFixtures -and !($selected.name -contains $test.name) })
            if($missing.Count) {
                for($index=$omitted.Count-1;$index -ge 0;$index--) { if($omitted[$index].name -eq $test.name){$omitted.RemoveAt($index)} }
                $selected.Add([pscustomobject]@{name=$test.name;labels=(Get-TestLabels $test);reason="CTest fixture setup for $($missing -join ', ') is required by selected tests.";preset=$Preset})
            }
        }
    }
    return [pscustomobject]@{Selected=@($selected);Omitted=@($omitted)}
}
function Get-CmakeTargets([object[]]$Tests) {
    $targets=[Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
    foreach($test in $Tests) {
        $name=$test.name
        if($name -match '\.tsf-smoke\.') {[void]$targets.Add('shanjie_tsf_smoke')}
        if($name -match '\.word\.add\.') {[void]$targets.Add('shanjie_add_word_popup')}
        if($name -match '\.english\.') {[void]$targets.Add('shanjie_english_keys')}
        if($name -match '\.submission\.') {[void]$targets.Add('shanjie_submission')}
        if($name -match '\.private\.tsf-compat\.') {[void]$targets.Add('shanjie_tsf_compat')}
        if($name -match '\.private\.popup-lifecycle\.') {[void]$targets.Add('shanjie_popup_lifecycle')}
        if($name -match '\.ui\.candidate\.') {[void]$targets.Add('shanjie_candidate_host')}
        if($name -match '\.mode\.') {[void]$targets.Add('shanjie_mode_smoke')}
        if($name -match '\.interaction\.') {[void]$targets.Add('shanjie_windows_interaction')}
    }
    return @($targets)
}
function Invoke-CmakeBuild([string]$Preset,[object[]]$Tests) {
    $targets=@(Get-CmakeTargets $Tests)
    if (!$targets.Count) { return }
    $stage=Start-TestStage -Name "Incremental C++ harness build ($Preset)" -Category 'build.cpp.harness'
    $status='passed';$errorMessage=$null
    try {
        & cmake --build --preset $Preset --target @targets --config Release --parallel $Jobs
        if ($LASTEXITCODE) { throw "CMake harness build failed for $Preset." }
        Complete-TestStage -Stage $stage -Details @{preset=$Preset;targets=$targets;cache='CMake incremental build'}
    } catch { $status='failed';$errorMessage=$_.Exception.Message;Complete-TestStage -Stage $stage -Status $status -Details @{preset=$Preset;targets=$targets} -ErrorMessage $errorMessage;throw }
}
function Invoke-CtestSelection([string]$Preset,[string]$BinaryDirectory,[object[]]$Tests,[string]$ReportTag='',[string[]]$ExcludeFixtureSetup=@(),[switch]$DiagnosticOnly) {
    if (!$Tests.Count) { return }
    $names=@($Tests | ForEach-Object name)
    $regex='^(' + (($names | ForEach-Object { [regex]::Escape($_) }) -join '|') + ')$'
    $loadVar=Get-Variable -Name TestLoad -ErrorAction SilentlyContinue
    $loadLimit=if($loadVar -and $null -ne $loadVar.Value){[double]$loadVar.Value}else{0.0}
    $policyVar=Get-Variable -Name FailurePolicy -ErrorAction SilentlyContinue
    $policy=if($policyVar -and $policyVar.Value){[string]$policyVar.Value}else{'fail-fast'}
    $stopOnFailure=(!$DiagnosticOnly) -and ($policy -eq 'fail-fast')
    $stage=Start-TestStage -Name "CTest execution ($Preset)" -Category 'ctest.run'
    $status='passed';$errorMessage=$null
    $previousAttempt=$env:SHANJIE_CTEST_ATTEMPT
    $previousParent=$env:SHANJIE_TEST_PARENT_STAGE_ID
    $env:SHANJIE_TEST_PARENT_STAGE_ID=$stage.Id
    $waveReports=[Collections.Generic.List[object]]::new()
    try {
        $maxAttempts=if($RetryFailures -and !$DiagnosticOnly){2}else{1}
        $ctestExit=0
        for($attempt=1;$attempt -le $maxAttempts;$attempt++) {
            $suffix=$(if($ReportTag){"-$ReportTag"})+$(if($attempt -gt 1){'-retry'})
            $log=Join-Path $reportRoot "ctest-$Preset$suffix.log"
            $junit=Join-Path $reportRoot "junit-$Preset$suffix.xml"
            $ctestArguments=@('--test-dir',$BinaryDirectory,'-C','Release','--output-on-failure','--test-output-size-passed','0','--test-output-size-failed','0','--output-log',$log,'--output-junit',$junit,'--parallel',"$Jobs",'--no-tests=error')
            if($stopOnFailure){$ctestArguments+='--stop-on-failure'}
            if($loadLimit -gt 0){$ctestArguments+=@('--test-load',"$loadLimit")}
            if($ExcludeFixtureSetup -and $ExcludeFixtureSetup.Count){
                $fixtureRegex='^(' + (($ExcludeFixtureSetup | ForEach-Object { [regex]::Escape($_) }) -join '|') + ')$'
                $ctestArguments+=@('-FS',$fixtureRegex)
            }
            if($attempt -eq 1){$ctestArguments+=@('-R',$regex)}else{$ctestArguments+='--rerun-failed'}
            $reportEntry=[pscustomobject]@{preset=$Preset;wave=$ReportTag;attempt=$attempt;log=$log;junit=$junit;tests=$names;stop_on_failure=$stopOnFailure;diagnostic=[bool]$DiagnosticOnly;snapshot_id=$env:SHANJIE_RELEASE_SNAPSHOT_ID;snapshot_sha256=$env:SHANJIE_RELEASE_SNAPSHOT_SHA256}
            $waveReports.Add($reportEntry)
            if($DiagnosticOnly){$script:diagnosticReports += $reportEntry}else{$script:ctestReports += $reportEntry}
            $env:SHANJIE_CTEST_ATTEMPT="$attempt"
            & ctest @ctestArguments
            $ctestExit=$LASTEXITCODE
            $lastTest=Join-Path $BinaryDirectory 'Testing/Temporary/LastTest.log'
            if(Test-Path -LiteralPath $lastTest){Copy-Item -LiteralPath $lastTest -Destination (Join-Path $reportRoot "LastTest-$Preset$suffix.log") -Force}
            if(!$ctestExit){
                # If attempt 1 stopped early due to --stop-on-failure and retry
                # recovered the flaky test, execute only the unstarted rows once.
                if($attempt -gt 1 -and $stopOnFailure){
                    $executed=[Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
                    foreach($r in (Read-CtestResults @($waveReports))){[void]$executed.Add($r.name)}
                    $unstarted=@($names | Where-Object { !$executed.Contains($_) })
                    if($unstarted.Count){
                        $resumeSuffix=$(if($ReportTag){"-$ReportTag"})+'-resume'
                        $resumeLog=Join-Path $reportRoot "ctest-$Preset$resumeSuffix.log"
                        $resumeJunit=Join-Path $reportRoot "junit-$Preset$resumeSuffix.xml"
                        $resumeRegex='^(' + (($unstarted | ForEach-Object { [regex]::Escape($_) }) -join '|') + ')$'
                        $resumeArgs=@('--test-dir',$BinaryDirectory,'-C','Release','--output-on-failure','--test-output-size-passed','0','--test-output-size-failed','0','--output-log',$resumeLog,'--output-junit',$resumeJunit,'--parallel',"$Jobs",'--no-tests=error','--stop-on-failure')
                        if($loadLimit -gt 0){$resumeArgs+=@('--test-load',"$loadLimit")}
                        if($ExcludeFixtureSetup -and $ExcludeFixtureSetup.Count){
                            $fixtureRegex='^(' + (($ExcludeFixtureSetup | ForEach-Object { [regex]::Escape($_) }) -join '|') + ')$'
                            $resumeArgs+=@('-FS',$fixtureRegex)
                        }
                        $resumeArgs+=@('-R',$resumeRegex)
                        $resumeEntry=[pscustomobject]@{preset=$Preset;wave=$ReportTag;attempt=1;resumed=$true;log=$resumeLog;junit=$resumeJunit;tests=$unstarted;stop_on_failure=$true;diagnostic=$false;snapshot_id=$env:SHANJIE_RELEASE_SNAPSHOT_ID;snapshot_sha256=$env:SHANJIE_RELEASE_SNAPSHOT_SHA256}
                        $waveReports.Add($resumeEntry)
                        $script:ctestReports += $resumeEntry
                        $env:SHANJIE_CTEST_ATTEMPT='1'
                        & ctest @resumeArgs
                        $ctestExit=$LASTEXITCODE
                        if(Test-Path -LiteralPath $lastTest){Copy-Item -LiteralPath $lastTest -Destination (Join-Path $reportRoot "LastTest-$Preset$resumeSuffix.log") -Force}
                        $log=$resumeLog;$junit=$resumeJunit
                    }
                }
                break
            }
        }
        if($ctestExit){
            if(!$DiagnosticOnly){$script:stoppedAfterWave=if($ReportTag){$ReportTag}else{'single'}}
            throw "CTest failed for $Preset (exit $ctestExit); see $log and $junit."
        }
    } catch { $status='failed';$errorMessage=$_.Exception.Message;throw }
    finally {
        $env:SHANJIE_CTEST_ATTEMPT=$previousAttempt
        $env:SHANJIE_TEST_PARENT_STAGE_ID=$previousParent
        Complete-TestStage -Stage $stage -Status $status -Details @{preset=$Preset;wave=$ReportTag;selected_tests=$names.Count;stop_on_failure=$stopOnFailure;log=$log;junit=$junit} -ErrorMessage $errorMessage
    }
}
