#Requires -Version 7
# The runtime data besides the models, the same files upstream's build-app.sh puts in the app.
param([string]$Output = 'dist/data', [string]$Licenses = "$Output/LICENSES")
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
Import-Module "$PSScriptRoot/test-support.psm1" -ErrorAction Stop
. "$PSScriptRoot/preserve-output.ps1"
. "$PSScriptRoot/export-upstream.ps1"
$null = Initialize-TestTimings -ProjectRoot $root -Name 'prepare-data'
$upstream = Join-Path $root 'upstream/shanjie'
$pin = (Get-Content -LiteralPath "$root/UPSTREAM.json" -Raw | ConvertFrom-Json).commit
$data = Join-Path $root $Output
$licenseDir = Join-Path $root $Licenses
$attribution = Join-Path $root "$Output/models/builtin/colloquial-attribution.tsv"
if (!(Test-Path -LiteralPath $attribution)) { throw 'Run prepare-models.ps1 before prepare-data.ps1.' }

$lexiconNames = @(Get-ChildItem -LiteralPath "$upstream/data/lexicon" -File | ForEach-Object Name)
$compiledLexiconName = 'lexicon-core.sjlx'
$compiledIndexName = 'predidx-core.sjpi'
$compiledEnglishName = 'english-auto.sjea'
$builtin = (Get-Content -LiteralPath "$root/MODEL-SOURCES.json" -Raw | ConvertFrom-Json).builtin
$bigram = $builtin.assets | Where-Object role -eq 'bigram'
$modelFolder = Join-Path $data $builtin.folder
$modelPath = Join-Path $modelFolder $bigram.filename
$expectedRootNames=@($lexiconNames)+@($compiledLexiconName,$compiledEnglishName)
$existingRootNames=if(Test-Path -LiteralPath $data){@(Get-ChildItem -LiteralPath $data -File | ForEach-Object Name)}else{@()}
$outputPaths = @("$Output/packs",$Licenses,"$Output/$($builtin.folder)/$compiledIndexName") + @($expectedRootNames | ForEach-Object { "$Output/$_" }) + @($existingRootNames | ForEach-Object { "$Output/$_" })
$inputPaths = @(
    'UPSTREAM.json','MODEL-SOURCES.json','scripts/prepare-data.ps1','scripts/export-upstream.ps1',
    'data/packs','LICENSES',
    'upstream/shanjie/scripts/cc-by-sa-4.0-attribution.txt.in','upstream/shanjie/scripts/bundled-data.txt',
    'build/core/src/lexbin.rs','build/core/src/lib.rs','build/core/src/engine.rs',
    'build/core/src/eval.rs','build/core/src/tone3.rs','build/core/src/map_lexicon.rs',
    'build/core/src/mmap.rs','build/core/Cargo.toml',
    'build/core/src/predidx.rs','build/core/src/predict.rs','build/core/src/lm.rs',
    'build/core/src/map_predidx.rs','build/core/src/english_auto.rs','build/core/src/map_english.rs',"$Output/$($builtin.folder)/$($bigram.filename)"
) + $upstreamLexiconBackports
$attributionHash = (Get-FileHash -LiteralPath $attribution -Algorithm SHA256).Hash.ToLowerInvariant()
$inputKey = Get-ContentFingerprint -Root $root -Paths $inputPaths -Values @($pin,$Output,$Licenses,$attributionHash)
$outputManifest = Join-Path $root 'build/data-output-cache.json'
$stage = Start-TestStage -Name 'Prepare runtime data and licenses' -Category 'data.prepare'
try {
    if (Test-ContentCache -Root $root -ManifestPath $outputManifest -Key $inputKey -Paths $outputPaths) {
        Complete-TestStage -Stage $stage -Status 'passed' -Details @{ cache='hit'; upstream_commit=$pin; files=$outputPaths.Count }
        Write-Host "Runtime-data cache hit: upstream $pin, output hashes verified."
        return
    }

    $exportRoot = Join-Path $root "build/upstream-data/$pin"
    $exportPaths = @('data/lexicon','data/packs','LICENSES','scripts/cc-by-sa-4.0-attribution.txt.in')
    $exportKey = Get-ContentFingerprint -Root $root -Paths (@('UPSTREAM.json','scripts/export-upstream.ps1') + $upstreamLexiconBackports) -Values (@($pin) + $exportPaths)
    $exportManifest = Join-Path $exportRoot '.source-cache.json'
    if (!(Test-ContentCache -Root $exportRoot -ManifestPath $exportManifest -Key $exportKey -Paths $exportPaths)) {
        if (Test-Path -LiteralPath $exportRoot) { Preserve-Output $exportRoot }
        New-Item -ItemType Directory -Path $exportRoot -Force | Out-Null
        Invoke-Timed -Name 'Export runtime data from pinned upstream' -Category 'data.export' -Details @{ cache='miss'; upstream_commit=$pin } -Action {
            Export-Upstream $exportRoot $exportPaths -WithLexiconBackport
        }
        Save-ContentCache -Root $exportRoot -ManifestPath $exportManifest -Key $exportKey -Paths $exportPaths
    } else { Write-Host "Upstream runtime-data export cache hit: $pin, contents verified." }

    Invoke-Timed -Name 'Copy runtime data and licenses' -Category 'data.copy' -Details @{upstream_commit=$pin;files=$outputPaths.Count} -Action {
        # Rebuilt when inputs change so notices for data no longer shipped never remain behind.
        Preserve-Output $licenseDir
        New-Item -ItemType Directory -Path "$data/packs",$licenseDir -Force | Out-Null
        foreach($stale in $existingRootNames | Where-Object { $_ -notin $expectedRootNames }) { Preserve-Output (Join-Path $data $stale) }
        # Existing mapped Engines also hold the five source files open for
        # reading. A cache miss must not rewrite an unchanged source.
        foreach ($source in Get-ChildItem -LiteralPath "$exportRoot/data/lexicon" -File) {
            $destination = Join-Path $data $source.Name
            $current = Get-Item -LiteralPath $destination -Force -ErrorAction SilentlyContinue
            if (!$current -or $current.Length -ne $source.Length -or
                (Get-FileHash -LiteralPath $current.FullName).Hash -ne (Get-FileHash -LiteralPath $source.FullName).Hash) {
                Copy-Item -LiteralPath $source.FullName -Destination $destination -Force
            }
        }
        foreach ($pack in @('acg','it','meme','beauty')) {
            Copy-Item "$exportRoot/data/packs/$pack-add.tsv","$exportRoot/data/packs/$pack-sources.tsv","$exportRoot/data/packs/$pack.json" "$data/packs" -Force
        }
        foreach ($pack in @('quotes','acgmeme')) {
            Copy-Item "$exportRoot/data/packs/$pack-add.tsv","$exportRoot/data/packs/$pack.json" "$data/packs" -Force
        }
        foreach ($pack in 'acg','quotes') {
            [IO.File]::AppendAllText("$data/packs/$pack-add.tsv", [IO.File]::ReadAllText("$root/data/packs/$pack-add.tsv"))
        }
        Copy-Item "$root/LICENSES/spongebob-quotes.md" $licenseDir -Force
        # Off until chosen, but always shipped as upstream's app bundles them, with boost and protect tables.
        foreach ($pack in @('medical','legal','astro')) {
            Copy-Item "$exportRoot/data/packs/$pack-add.tsv","$exportRoot/data/packs/$pack-boost.tsv","$exportRoot/data/packs/$pack-protect.tsv","$exportRoot/data/packs/$pack-sources.tsv","$exportRoot/data/packs/$pack.json" "$data/packs" -Force
        }
        # The English list of Windows mixed input is compiled into the core; its notices live in this repo since upstream 0.6.1 dropped the list.
        Copy-Item "$upstream/LICENSE","$exportRoot/LICENSES/*","$root/LICENSES/windows-models.md","$root/LICENSES/mode-icons.md","$root/LICENSES/english-words-attribution.txt","$root/LICENSES/SCOWL.txt","$root/LICENSES/SymSpell-MIT.txt" $licenseDir -Force
        Copy-Item "$root/LICENSES/chinese-output-data.md","$root/LICENSES/OpenCC-LICENSE.txt","$root/LICENSES/ChiaKey-LICENSE.txt" $licenseDir -Force
        Copy-Item "$root/LICENSES/character-roots-data.md","$root/LICENSES/unicode-emoji-data.md" $licenseDir -Force
        # Upstream attribution template (scripts/attribution.sh): expand @name-suggestion-index-BSD-3-Clause.txt@.
        $template = [IO.File]::ReadAllText("$exportRoot/scripts/cc-by-sa-4.0-attribution.txt.in").Replace("`r`n","`n")
        $nsi = [IO.File]::ReadAllText("$exportRoot/LICENSES/name-suggestion-index-BSD-3-Clause.txt").Replace("`r`n","`n").TrimEnd("`n")
        $marker = '@name-suggestion-index-BSD-3-Clause.txt@'
        if ([regex]::Matches($template, "(?m)^$([regex]::Escape($marker))$").Count -ne 1) {
            throw 'Upstream notice changed: cc-by-sa-4.0-attribution.txt.in marker'
        }
        $noticeText = [regex]::Replace($template, "(?m)^$([regex]::Escape($marker))$", { $nsi })
        [IO.File]::WriteAllText((Join-Path $licenseDir 'CC-BY-SA-4.0-attribution.txt'), $noticeText, [Text.UTF8Encoding]::new($false))
        # The per-source attribution of 常談 ships beside the licenses, as upstream's app does.
        Copy-Item -LiteralPath $attribution -Destination $licenseDir -Force
    }

    # Build the lexicon first, then its matching index. Publish each new file without
    # truncating an existing read-only runtime mapping.
    $images = @(
        @{Name=$compiledLexiconName; Folder=$data; Tool='map-lexicon'; Arguments=@($data); Category='data.lexicon-binary'}
        @{Name=$compiledIndexName; Folder=$modelFolder; Tool='map-predidx'; Arguments=@($data,$modelPath); Category='data.prediction-index'}
        @{Name=$compiledEnglishName; Folder=$data; Tool='map-english'; Arguments=@($data); Category='data.english-image'}
    )
    foreach ($image in $images) {
        Invoke-Timed -Name "Compile and publish $($image.Name)" -Category $image.Category -Details @{upstream_commit=$pin} -Action {
            $destination = Join-Path $image.Folder $image.Name
            $temporary = Join-Path $image.Folder ".$($image.Name)-$([guid]::NewGuid().ToString('N')).stage"
            $arguments = @($image.Arguments) + $temporary
            try {
                $cargoTarget = Join-Path $root 'build/core/target'
                & cargo run --release --quiet --manifest-path "$root/build/core/Cargo.toml" --target-dir $cargoTarget --bin $image.Tool -- @arguments
                if ($LASTEXITCODE) { throw "$($image.Name) compilation failed." }
                $item = Get-Item -LiteralPath $destination -Force -ErrorAction SilentlyContinue
                if (!$item) {
                    [IO.File]::Move($temporary, $destination)
                } elseif ($item.PSIsContainer -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
                    throw "Refusing to replace a linked or non-file output: $destination"
                } elseif ((Get-FileHash -LiteralPath $destination).Hash -ne (Get-FileHash -LiteralPath $temporary).Hash) {
                    $archive = Join-Path $image.Folder '.deleted_files'
                    $null = New-Item -ItemType Directory -Path $archive -Force
                    $backup = Join-Path $archive "$($image.Name)-$([guid]::NewGuid().ToString('N')).previous"
                    [IO.File]::Replace($temporary, $destination, $backup)
                }
            } finally {
                Preserve-Output $temporary
            }
        }
    }
    Save-ContentCache -Root $root -ManifestPath $outputManifest -Key $inputKey -Paths $outputPaths
    Complete-TestStage -Stage $stage -Status 'passed' -Details @{ cache='miss'; upstream_commit=$pin; files=$outputPaths.Count }
} catch {
    Complete-TestStage -Stage $stage -Status 'failed' -Details @{ cache='miss'; upstream_commit=$pin } -ErrorMessage $_.Exception.Message
    throw
}
