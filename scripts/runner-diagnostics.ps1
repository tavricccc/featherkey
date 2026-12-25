#Requires -Version 7
param(
    [ValidateSet('pre','post')][string]$Phase = 'pre',
    [string]$OutputPath,
    [string]$RunnerLabel,
    [string]$TestLevel = 'unavailable',
    [int]$Jobs = 0,
    [string]$TestReportPath,
    [string]$CacheSpecJson,
    [switch]$Quiet
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
Import-Module (Join-Path $PSScriptRoot 'runner-environment.psm1') -Force
if (!$OutputPath) { $OutputPath = Join-Path $root 'build/reports/runner-diagnostics.json' }

function Resolve-CacheDiagnostics([string]$SpecJson, [string]$ProjectRoot) {
    $items = [ordered]@{}
    if (!$SpecJson) { return $items }
    try {
        $parsed = ConvertFrom-Json -InputObject $SpecJson -AsHashtable
        if ($parsed -is [System.Collections.IDictionary]) {
            foreach ($name in ($parsed.Keys | Sort-Object)) {
                $entry = $parsed[$name]
                $rawHit = if ($entry -is [System.Collections.IDictionary] -and $entry.ContainsKey('hit')) { [string]$entry['hit'] } else { '' }
                $hitValue = switch ($rawHit.ToLowerInvariant()) {
                    'true' { $true }
                    'false' { $false }
                    default { 'unavailable' }
                }
                $paths = if ($entry -is [System.Collections.IDictionary] -and $entry.ContainsKey('paths')) { @($entry['paths']) } else { @() }
                $sizeMb = if ($paths.Count) { Get-DirectorySizeMb $paths $ProjectRoot } else { 'unavailable' }
                $items[$name] = [ordered]@{
                    hit = $hitValue
                    restored_size_mb = $sizeMb
                }
            }
        }
    } catch {}
    return $items
}

function Find-LatestTestReport([string]$ProjectRoot, [Nullable[DateTimeOffset]]$NotBeforeUtc = $null) {
    $reportsDir = Join-Path $ProjectRoot 'build/reports'
    if (!(Test-Path -LiteralPath $reportsDir)) { return $null }
    $cutoff = if ($null -ne $NotBeforeUtc) { ([DateTimeOffset]$NotBeforeUtc).UtcDateTime.AddSeconds(-2) } else { $null }
    $candidate = Get-ChildItem -LiteralPath $reportsDir -Directory -ErrorAction SilentlyContinue |
        Sort-Object LastWriteTimeUtc -Descending |
        ForEach-Object { Join-Path $_.FullName 'report.json' } |
        Where-Object {
            if (!(Test-Path -LiteralPath $_)) { return $false }
            if ($null -ne $cutoff) {
                return ((Get-Item -LiteralPath $_).LastWriteTimeUtc -ge $cutoff)
            }
            return $true
        } |
        Select-Object -First 1
    return $candidate
}

function Format-EnvironmentSummary($Payload) {
    $r = $Payload.environment.runner
    $c = $Payload.environment.cpu
    $m = $Payload.environment.memory
    $d = $Payload.environment.disks
    $t = $Payload.environment.toolchain
    $g = $Payload.environment.git_and_test
    $lines = @(
        '=== Runner Environment Diagnostics ==='
        "Runner      : OS=$($r.os) | Label=$($r.image_label) | Image=$($r.image_version) | Arch=$($r.architecture) | Env=$($r.runner_environment)"
        "Windows     : $($r.windows_product) | Version=$($r.windows_version) | Build=$($r.windows_build)"
        "CPU         : $($c.manufacturer) | $($c.model) | Logical=$($c.logical_processors) | Physical=$($c.physical_cores) | Clock(MHz) base=$($c.base_clock_mhz) curr=$($c.current_clock_mhz)"
        "Hypervisor  : Present=$($c.virtualization.hypervisor_present) | FirmwareVirt=$($c.virtualization.firmware_enabled) | System=$($c.virtualization.system_manufacturer) / $($c.virtualization.system_model)"
        "Memory (MB) : Total=$($m.total_physical_mb) | Available=$($m.available_physical_mb) | CommitLimit=$($m.commit_limit_mb) | CommitAvail=$($m.commit_available_mb)"
        "Disks (GB)  : System($($d.system.drive))=$($d.system.free_gb)/$($d.system.total_gb) ($($d.system.media_type)) | Workspace($($d.workspace.drive))=$($d.workspace.free_gb)/$($d.workspace.total_gb) ($($d.workspace.media_type))"
        "Toolchain   : VS=$($t.visual_studio) | MSVC=$($t.msvc) | CMake=$($t.cmake) | Ninja=$($t.ninja)"
        "Rust / Pwsh : Rustc=$($t.rustc) | Cargo=$($t.cargo) | PowerShell=$($t.powershell)"
        "Git / CTest : Repo=$($g.repository) | Branch=$($g.branch) | Commit=$($g.commit_sha) | CTest=$($g.ctest_version) | Level=$($g.test_level) | Parallel=$($g.ctest_parallel) | Selected=$($g.selected_test_count)"
    )
    if ($Payload.cache -and $Payload.cache.Count) {
        $cacheParts = @(foreach ($k in $Payload.cache.Keys) {
            $entry = $Payload.cache[$k]
            "${k}:hit=$($entry.hit)/size=$($entry.restored_size_mb)MB"
        })
        $lines += "Cache       : $($cacheParts -join ' | ')"
    }
    return $lines
}

$existing = $null
if ($Phase -eq 'post' -and (Test-Path -LiteralPath $OutputPath)) {
    try { $existing = Get-Content -LiteralPath $OutputPath -Raw | ConvertFrom-Json -AsHashtable } catch {}
}

$environment = if ($existing -and $existing.ContainsKey('environment')) {
    $existing['environment']
} else {
    Get-EnvironmentSnapshot -ProjectRoot $root -ImageLabel $RunnerLabel -LevelName $TestLevel -ParallelJobs $Jobs
}
$cacheDiag = Resolve-CacheDiagnostics -SpecJson $CacheSpecJson -ProjectRoot $root
if (!$cacheDiag.Count -and $existing -and $existing.ContainsKey('cache')) {
    $cacheDiag = $existing['cache']
}

$runtimePerf = [ordered]@{
    status = if ($Phase -eq 'pre') { 'pending' } else { 'unavailable' }
    wall_seconds = 'unavailable'
    ctest_parallel = if ($Jobs -gt 0) { $Jobs } else { 'unavailable' }
    cpu_avg_percent = 'unavailable'
    cpu_peak_percent = 'unavailable'
    ram_peak_used_mb = 'unavailable'
    ram_peak_percent = 'unavailable'
    sample_count = 0
    stage_timings = @()
    test_durations = @()
}

if ($Phase -eq 'post') {
    $notBefore = $null
    if ($existing -and $existing.ContainsKey('collected_utc') -and $existing['collected_utc']) {
        $parsedUtc = [DateTimeOffset]::MinValue
        if ([DateTimeOffset]::TryParse([string]$existing['collected_utc'], [ref]$parsedUtc)) {
            $notBefore = [Nullable[DateTimeOffset]]$parsedUtc
        }
    }
    $reportFile = if ($TestReportPath -and (Test-Path -LiteralPath $TestReportPath)) { $TestReportPath } else { Find-LatestTestReport $root $notBefore }
    if ($reportFile -and (Test-Path -LiteralPath $reportFile)) {
        try {
            $testReport = Get-Content -LiteralPath $reportFile -Raw | ConvertFrom-Json
            $selectedCount = if ($testReport.selection -and $null -ne $testReport.selection.selected) { @($testReport.selection.selected).Count } else { 'unavailable' }
            $environment['git_and_test']['selected_test_count'] = $selectedCount
            if ($testReport.level) { $environment['git_and_test']['test_level'] = [string]$testReport.level }
            $parallelFromReport = if ($testReport.PSObject.Properties['ctest_parallel'] -and $testReport.ctest_parallel) { [int]$testReport.ctest_parallel } elseif ($Jobs -gt 0) { $Jobs } else { 'unavailable' }
            $environment['git_and_test']['ctest_parallel'] = $parallelFromReport

            $resUsage = if ($testReport.PSObject.Properties['resource_usage']) { $testReport.resource_usage } else { $null }
            $stageRows = @()
            if ($testReport.timings) {
                $stageRows = @(
                    $testReport.timings | Where-Object { $_.category -like 'build.*' -or $_.category -like 'ctest.*' -or $_.category -like 'rust.*' -or $_.category -like 'core.*' } |
                    ForEach-Object {
                        [ordered]@{
                            category = [string]$_.category
                            name = Protect-DiagnosticText ([string]$_.name)
                            status = [string]$_.status
                            duration_seconds = [Math]::Round([double]$_.duration_ms / 1000.0, 3)
                            exclusive_seconds = if ($null -ne $_.exclusive_duration_ms) { [Math]::Round([double]$_.exclusive_duration_ms / 1000.0, 3) } else { 'unavailable' }
                        }
                    }
                )
            }
            $testRows = @()
            if ($testReport.results) {
                $testRows = @(
                    $testReport.results |
                    Sort-Object @{ Expression = { if ($null -ne $_.duration_seconds) { [double]$_.duration_seconds } else { -1.0 } }; Descending = $true }, name |
                    ForEach-Object {
                        [ordered]@{
                            name = [string]$_.name
                            preset = [string]$_.preset
                            status = [string]$_.status
                            duration_seconds = if ($null -ne $_.duration_seconds) { [Math]::Round([double]$_.duration_seconds, 3) } else { 'unavailable' }
                        }
                    }
                )
            }
            $runtimePerf = [ordered]@{
                status = Get-ValueOrUnavailable $testReport.status
                wall_seconds = if ($null -ne $testReport.wall_seconds) { [Math]::Round([double]$testReport.wall_seconds, 3) } else { 'unavailable' }
                ctest_parallel = $parallelFromReport
                cpu_avg_percent = if ($resUsage -and $null -ne $resUsage.cpu_avg_percent) { $resUsage.cpu_avg_percent } else { 'unavailable' }
                cpu_peak_percent = if ($resUsage -and $null -ne $resUsage.cpu_peak_percent) { $resUsage.cpu_peak_percent } else { 'unavailable' }
                ram_peak_used_mb = if ($resUsage -and $null -ne $resUsage.ram_peak_used_mb) { $resUsage.ram_peak_used_mb } else { 'unavailable' }
                ram_peak_percent = if ($resUsage -and $null -ne $resUsage.ram_peak_percent) { $resUsage.ram_peak_percent } else { 'unavailable' }
                sample_count = if ($resUsage -and $null -ne $resUsage.sample_count) { [int]$resUsage.sample_count } else { 0 }
                stage_timings = $stageRows
                test_durations = $testRows
            }
        } catch {}
    }
}

$payload = [ordered]@{
    schema = 1
    phase = $Phase
    collected_utc = [DateTimeOffset]::UtcNow.ToString('O')
    environment = $environment
    cache = $cacheDiag
    runtime_performance = $runtimePerf
    comparison_dimensions = [ordered]@{
        hardware = [ordered]@{
            cpu_model = $environment['cpu']['model']
            logical_processors = $environment['cpu']['logical_processors']
            physical_cores = $environment['cpu']['physical_cores']
            total_physical_mb = $environment['memory']['total_physical_mb']
            workspace_media_type = $environment['disks']['workspace']['media_type']
        }
        runner_image = [ordered]@{
            image_label = $environment['runner']['image_label']
            image_version = $environment['runner']['image_version']
            windows_build = $environment['runner']['windows_build']
        }
        toolchain = $environment['toolchain']
        cache = $cacheDiag
        parallelism_and_scope = [ordered]@{
            test_level = $environment['git_and_test']['test_level']
            ctest_parallel = $environment['git_and_test']['ctest_parallel']
            selected_test_count = $environment['git_and_test']['selected_test_count']
        }
        stage_durations_seconds = [ordered]@{
            wall_seconds = $runtimePerf['wall_seconds']
            stages = $runtimePerf['stage_timings']
        }
    }
    attribution_notes = @(
        'Cross-run duration differences must distinguish hardware differences (CPU/RAM/disk), cache hit and restored size differences, CTest parallelism or selected test scope differences, and unmeasured shared-host/virtualization variance.'
        'A different CPU model alone does not establish that CPU hardware caused the observed runtime difference.'
        'Fields marked unavailable could not be reliably queried in this environment and are never estimated.'
    )
}

$parentDir = Split-Path -Parent $OutputPath
if ($parentDir) { New-Item -ItemType Directory -Path $parentDir -Force | Out-Null }
$jsonText = $payload | ConvertTo-Json -Depth 12
[IO.File]::WriteAllText($OutputPath, $jsonText, [Text.UTF8Encoding]::new($false))

if (!$Quiet) {
    $inActions = $env:GITHUB_ACTIONS -eq 'true'
    if ($Phase -eq 'pre') {
        if ($inActions) { Write-Host '::group::Runner Environment Diagnostics' }
        foreach ($line in (Format-EnvironmentSummary $payload)) { Write-Host $line }
        Write-Host "Diagnostics JSON: $OutputPath"
        if ($inActions) { Write-Host '::endgroup::' }
    } else {
        if ($inActions) { Write-Host '::group::Runner Performance Summary' }
        Write-Host "=== Runner Performance Summary ($($environment['git_and_test']['test_level'])) ==="
        Write-Host ("Status=$($runtimePerf['status']) | Wall=$($runtimePerf['wall_seconds'])s | Parallel=$($runtimePerf['ctest_parallel']) | Selected=$($environment['git_and_test']['selected_test_count'])")
        Write-Host ("CPU Avg/Peak=$($runtimePerf['cpu_avg_percent'])%/$($runtimePerf['cpu_peak_percent'])% | RAM Peak=$($runtimePerf['ram_peak_used_mb'])MB ($($runtimePerf['ram_peak_percent'])%) | Samples=$($runtimePerf['sample_count'])")
        if ($runtimePerf['test_durations'].Count) {
            $topSlow = @($runtimePerf['test_durations'] | Select-Object -First 5 | ForEach-Object { "$($_.name)=$($_.duration_seconds)s" })
            Write-Host ("Slowest tests : $($topSlow -join ', ')")
        }
        Write-Host "Diagnostics JSON: $OutputPath"
        if ($inActions) { Write-Host '::endgroup::' }
    }
}
