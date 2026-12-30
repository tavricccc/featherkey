#Requires -Version 7
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
Import-Module "$PSScriptRoot/test-support.psm1" -ErrorAction Stop
. "$PSScriptRoot/preserve-output.ps1"
. "$PSScriptRoot/export-upstream.ps1"
$upstream = Join-Path $root 'upstream/shanjie'
$pin = Get-Content (Join-Path $root 'UPSTREAM.json') -Raw | ConvertFrom-Json
$actual = git -C $upstream rev-parse HEAD
if ($actual -ne $pin.commit) { throw 'Upstream pin changed; review UPSTREAM.json before building.' }
if (git -C $upstream status --porcelain) { throw 'Upstream checkout must be clean.' }
$output = Join-Path $root 'build/core'
New-Item -ItemType Directory -Path $output -Force | Out-Null
$null = Initialize-TestTimings -ProjectRoot $root -Name 'prepare-core'
$null = & "$PSScriptRoot/prepare-english.ps1"
$english = Join-Path $root 'build/english-words.txt'
$englishHash = (Get-FileHash -LiteralPath $english -Algorithm SHA256).Hash.ToLowerInvariant()
$preparationScripts = @(Get-ChildItem -LiteralPath $PSScriptRoot -Filter 'prepare-*.ps1' -File | ForEach-Object { [IO.Path]::GetRelativePath($root,$_.FullName) })
$cacheInputs = @('UPSTREAM.json','MODEL-SOURCES.json','platform','scripts/export-upstream.ps1') + $preparationScripts
$cacheValues = @($pin.commit,$englishHash)
$key = Get-ContentFingerprint -Root $root -Paths $cacheInputs -Values $cacheValues
$cacheManifest = Join-Path $output '.prepare-cache.json'
$cachePaths = @('src','include','Cargo.toml')
$cacheCheck = Start-TestStage -Name 'Validate prepared core cache' -Category 'core.cache'
try {
    $cacheHit = Test-ContentCache -Root $output -ManifestPath $cacheManifest -Key $key -Paths $cachePaths
    Complete-TestStage -Stage $cacheCheck -Details @{cache=if($cacheHit){'hit'}else{'miss'};upstream_commit=$pin.commit}
} catch {
    Complete-TestStage -Stage $cacheCheck -Status 'failed' -Details @{cache='miss';upstream_commit=$pin.commit} -ErrorMessage $_.Exception.Message
    throw
}
if ($cacheHit) {
    Write-Host "Prepared core cache hit: upstream $($pin.commit), source tree verified."
    return
}

$stage = Start-TestStage -Name 'Generate Windows core overlay' -Category 'core.prepare'
$previousParent=$env:SHANJIE_TEST_PARENT_STAGE_ID
$env:SHANJIE_TEST_PARENT_STAGE_ID=$stage.Id
try {
foreach ($relative in $cachePaths) {
    $old = Join-Path $output $relative
    if (Test-Path -LiteralPath $old) { Preserve-Output $old }
}
New-Item -ItemType Directory -Path $output -Force | Out-Null
$source = Join-Path $output 'upstream'
if (Test-Path -LiteralPath $source) { Preserve-Output $source }
Export-Upstream $source @('core/src','core/include') -WithCoreBackport
Copy-Item (Join-Path $source 'core/src') $output -Recurse -Force
Copy-Item (Join-Path $source 'core/include') $output -Recurse -Force
# Keep upstream's compiled-in official spellings in the standalone source cache.
Copy-Item "$upstream/data/english-extra.txt","$upstream/data/lexicon/names-english.txt" "$output/src" -Force
$engineFile = Join-Path $output 'src/engine.rs'
$engineSource = [IO.File]::ReadAllText($engineFile).Replace('include_str!("../../data/english-extra.txt")','include_str!("english-extra.txt")').Replace('include_str!("../../data/lexicon/names-english.txt")','include_str!("names-english.txt")')
[IO.File]::WriteAllText($engineFile,$engineSource,[Text.UTF8Encoding]::new($false))
# Upstream's measurement examples are not exported; their manifest entries go with them.
$manifest = [regex]::Replace((Get-Content (Join-Path $upstream 'core/Cargo.toml') -Raw).Replace("`r`n","`n"),'(?ms)^\[\[example\]\]\n(?:[^\[\n][^\n]*\n?)*','')
Set-Content (Join-Path $output 'Cargo.toml') ($manifest.TrimEnd() + "`n`n[workspace]`n") -Encoding utf8NoBOM -NoNewline
$lib = Join-Path $output 'src/lib.rs'
$content = Get-Content $lib -Raw
Copy-Item (Join-Path $root 'platform/lexicon_windows.rs') (Join-Path $output 'src/lexicon_windows.rs') -Force
$content += "`ninclude!(`"lexicon_windows.rs`");`n"
Set-Content $lib $content -Encoding utf8NoBOM
& "$PSScriptRoot/prepare-lm.ps1" -CorePath $output
& "$PSScriptRoot/prepare-candidates.ps1" -CorePath $output
& "$PSScriptRoot/prepare-keys.ps1" -CorePath $output
& "$PSScriptRoot/prepare-smart-input.ps1" -CorePath $output
& "$PSScriptRoot/prepare-selection-learning.ps1" -CorePath $output
& "$PSScriptRoot/prepare-resident.ps1" -CorePath $output
& "$PSScriptRoot/prepare-learning-access.ps1" -CorePath $output
# Register Windows overlay fields with upstream's exhaustive layout-switch check.
$layoutSwitch = Join-Path $output 'src/engine/layout_switch.rs'
$layoutSource = (Get-Content $layoutSwitch -Raw).Replace("`r`n","`n")
$macroSig = '    (kept: $($kept:ident)*; cleared: $($cleared:ident)*; switched: $($switched:ident)*;) => {'
$macroBody = '                $($switched: _,)*'
$keptAnchor = '        table_thread full_width_keys;'
$switchedAnchor = '        space_english reverted split auto_point auto_event noop eaten depth d_shown d_emitted;'
$resetAnchor = '        self.d_emitted = 0;'
foreach ($anchor in @($macroSig,$macroBody,$keptAnchor,$switchedAnchor,$resetAnchor)) {
    if ([regex]::Matches($layoutSource,[regex]::Escape($anchor)).Count -ne 1) { throw "Upstream layout_switch contract changed: $anchor" }
}
$layoutSource = $layoutSource.
    Replace($macroSig, '    (kept: $($kept:ident)*; cleared: $($cleared:ident)*; switched: $($switched:ident)*; windows_reset: $($wreset:ident)*;) => {').
    Replace($macroBody, '                $($switched: _,)*' + "`n" + '                $($wreset: _,)*').
    Replace($keptAnchor, "        table_thread full_width_keys`n        windows_personal_lexicon windows_resident windows_punct_enabled windows_idle_symbols windows_full_punct_mask windows_chinese_punct standalone_tones`n        mixed_input mixed_tolerance mixed_english_writing custom_writings enter_to_cursor punctuation_keeps_reading lone_digit_literal`n        tones_over_digits space_inputs_zhuyin windows_reading_item zhuyin_only windows_shifted_boundaries`n        windows_selection_learning windows_confirmed;").
    Replace($switchedAnchor, "$switchedAnchor`n    windows_reset:`n        windows_raw pending_literal typed_literals mixed_raw mixed_latin mixed_explicit_english mixed_shifted_end run_shifted windows_learning_prefix`n        windows_shift_ascii mixed_display_char windows_partial_commit;").
    Replace($resetAnchor, "        self.d_emitted = 0;`n        self.windows_shift_ascii = false;`n        self.mixed_display_char = None;`n        self.windows_partial_commit = false;")
Set-Content $layoutSwitch $layoutSource -Encoding utf8NoBOM
Save-ContentCache -Root $output -ManifestPath $cacheManifest -Key $key -Paths $cachePaths
    Complete-TestStage -Stage $stage -Status 'passed' -Details @{ cache='miss'; upstream_commit=$pin.commit }
} catch {
    Complete-TestStage -Stage $stage -Status 'failed' -ErrorMessage $_.Exception.Message -Details @{ cache='miss'; upstream_commit=$pin.commit }
    throw
} finally {
    $env:SHANJIE_TEST_PARENT_STAGE_ID=$previousParent
}
