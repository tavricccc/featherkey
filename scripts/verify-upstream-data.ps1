#Requires -Version 7
# Everything the pinned upstream ships (lexicon files, word packs, models) must ship here. Word packs are all on by default here.
# A new or changed upstream item fails this check until it is wired in; nothing is silently left out or switched off.
# Static checks always run; -Dist also compares the built dist/data and dist model folder with upstream (run after a build).
param([switch]$Dist,[string]$RuntimeRoot)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
if(!$RuntimeRoot){$RuntimeRoot=Join-Path $root 'dist'}
$upstream = Join-Path $root 'upstream/shanjie/data'
$failures = [Collections.Generic.List[string]]::new()
function Fail([string]$message) { $failures.Add($message) }

# --- Models: keep every pinned model; separately updated releases record their pinned checksum. ---
$sources = Get-Content (Join-Path $root 'MODEL-SOURCES.json') -Raw | ConvertFrom-Json
$assets = @{}
foreach ($asset in $sources.builtin.assets) { $assets[$asset.filename] = ($asset.pinned_sha256 ?? $asset.sha256).ToLowerInvariant() }
$expected = @{}
foreach ($row in Get-Content (Join-Path $upstream 'models.tsv') | Where-Object { $_.Trim() }) {
    $columns = $row -split "`t"
    $expected[$columns[0]] = $columns[1].ToLowerInvariant()
}
foreach ($file in Get-ChildItem $upstream -Filter '*.sha256' -File) {
    $name = $file.Name -replace '\.sha256$', ''
    $expected[$name] = ((Get-Content $file.FullName -Raw).Trim() -split '\s+')[0].ToLowerInvariant()
}
foreach ($name in $expected.Keys | Sort-Object) {
    if (!$assets.ContainsKey($name)) { Fail "Upstream model $name is missing from MODEL-SOURCES.json (builtin)."; continue }
    if ($assets[$name] -ne $expected[$name]) { Fail "Model $name differs from upstream: MODEL-SOURCES.json $($assets[$name]), upstream $($expected[$name])." }
}

# --- Word packs: every upstream pack is shipped by prepare-data.ps1, has a profile switch, and is on by default. ---
# Upstream leaves quotes, medical, legal, astro and acgmeme off; here every pack is on (docs/MICROSOFT-IME-DIFFS.md), and a new one starts on too.
$packs = @{ acg = @('acg_pack', '1'); it = @('it_pack', '1'); quotes = @('quote_pack', '1'); meme = @('meme_pack', '1'); beauty = @('beauty_pack', '1'); medical = @('medical_pack', '1'); legal = @('legal_pack', '1'); astro = @('astro_pack', '1'); acgmeme = @('acgmeme_pack', '1') }
$upstreamPacks = Get-ChildItem (Join-Path $upstream 'packs') -Filter '*.json' -File | ForEach-Object { $_.BaseName }
foreach ($id in $upstreamPacks) { if (!$packs.ContainsKey($id)) { Fail "Upstream pack '$id' is new: ship it in prepare-data.ps1, add its switch to the profiles and shared/src/profile.rs, and list it here, on by default." } }
foreach ($id in $packs.Keys) { if ($id -notin $upstreamPacks) { Fail "Pack '$id' is no longer in upstream; remove it here, in the profiles and in prepare-data.ps1." } }
$prepareData = Get-Content (Join-Path $root 'scripts/prepare-data.ps1') -Raw
$profileRust = Get-Content (Join-Path $root 'shared/src/profile.rs') -Raw
foreach ($id in $upstreamPacks | Where-Object { $packs.ContainsKey($_) }) {
    $key, $default = $packs[$id]
    # The id as a quoted list item or a pack file name, so the same word in a comment does not count.
    if ($prepareData -notmatch "'$id'|/$id-add\.tsv") { Fail "prepare-data.ps1 does not ship the '$id' pack." }
    if ($profileRust -notmatch "`"$key`"") { Fail "shared/src/profile.rs has no '$key'." }
    foreach ($profile in 'windows', 'upstream') {
        $line = Get-Content (Join-Path $root "profiles/$profile.ini") | Where-Object { $_ -match "^$key=" }
        if (!$line) { Fail "profiles/$profile.ini has no $key." }
        elseif ($line -ne "$key=$default") { Fail "profiles/$profile.ini sets $line; the default here is $key=$default." }
    }
}

# --- Lexicon: prepare-data.ps1 copies the whole upstream lexicon folder, not a picked list. ---
if ($prepareData -notmatch 'Get-ChildItem -LiteralPath "\$exportRoot/data/lexicon" -File') {
    Fail 'prepare-data.ps1 must enumerate every file of upstream data/lexicon.'
}

function Test-CompiledLexicon([string]$Data) {
    # SJLX0001 v2 has a fixed 720-byte header (HASH_AT=688). The producer and the Windows
    # loader also validate section layout and lexicon invariants in Core.
    $imagePath = Join-Path $Data 'lexicon-core.sjlx'
    if (!(Test-Path -LiteralPath $imagePath -PathType Leaf)) {
        Fail 'dist/data is missing lexicon-core.sjlx.'
        return
    }
    $file = Get-Item -LiteralPath $imagePath -Force
    if (($file.Attributes -band [IO.FileAttributes]::ReparsePoint) -or $file.Length -lt 720 -or $file.Length -gt 64MB) {
        Fail 'dist/data/lexicon-core.sjlx is linked or has an invalid size.'
        return
    }
    $image = [IO.File]::ReadAllBytes($imagePath)
    if ([Text.Encoding]::ASCII.GetString($image, 0, 8) -cne 'SJLX0001' -or
        [BitConverter]::ToUInt32($image, 8) -ne 2) {
        Fail 'dist/data/lexicon-core.sjlx has an invalid format or version.'
        return
    }
    $recordedHash = [Convert]::ToHexString($image, 688, 32)
    [Array]::Clear($image, 688, 32)
    if ([Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($image)) -cne $recordedHash) {
        Fail 'dist/data/lexicon-core.sjlx has an invalid content SHA-256.'
    }
    $sourceAt = 80
    foreach ($name in 'bopomola-data.txt','overlay-add.tsv','sandhi-add.tsv','names-add.tsv','variant-order.tsv','digits.tsv') {
        $source = Join-Path $Data $name
        if (!(Test-Path -LiteralPath $source -PathType Leaf) -or
            (Get-Item -LiteralPath $source).Length -ne [BitConverter]::ToUInt64($image, $sourceAt) -or
            (Get-FileHash -LiteralPath $source).Hash -cne [Convert]::ToHexString($image, $sourceAt + 8, 32)) {
            Fail "dist/data/lexicon-core.sjlx does not match $name."
        }
        $sourceAt += 40
    }
}

function Test-CompiledPredictionIndex([string]$Data) {
    # Release artifacts pair a validated SJPI v5 image (HEADER_LEN=616, HASH_AT=584) with the same shipped model
    # and lexicon. Core validates the full index structure and cap when mapping.
    $path = Join-Path $Data "$($sources.builtin.folder)/predidx-core.sjpi"
    $file = Get-Item -LiteralPath $path -Force -ErrorAction SilentlyContinue
    if (!$file -or $file.PSIsContainer -or ($file.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
        $file.Length -lt 616 -or $file.Length -gt 192MB) {
        Fail 'The built-in predidx-core.sjpi is missing, linked or has an invalid size.'
        return
    }
    $image = [IO.File]::ReadAllBytes($path)
    if ([Text.Encoding]::ASCII.GetString($image, 0, 8) -cne 'SJPI0001' -or
        [BitConverter]::ToUInt32($image, 8) -ne 5) {
        Fail 'The built-in predidx-core.sjpi has an invalid format or version.'
        return
    }
    $hash = [Convert]::ToHexString($image, 584, 32)
    [Array]::Clear($image, 584, 32)
    if ([Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($image)) -cne $hash) {
        Fail 'The built-in predidx-core.sjpi has an invalid content SHA-256.'
    }
    $model = $sources.builtin.assets | Where-Object role -eq 'bigram'
    $pair = [Convert]::ToHexString($image, 120, 32)
    if ($pair -ne $model.sha256) {
        Fail 'The built-in predidx-core.sjpi does not match the source bigram SHA-256.'
    }
    $lexPath = Join-Path $Data 'lexicon-core.sjlx'
    if ((Get-Item -LiteralPath $lexPath -ErrorAction SilentlyContinue).Length -ge 720) {
        $lexHash = [byte[]]::new(32)
        $lex = [IO.File]::OpenRead($lexPath)
        try {
            $lex.Position = 688
            $lex.ReadExactly($lexHash)
        } finally {
            $lex.Dispose()
        }
        if ([Convert]::ToHexString($image, 88, 32) -cne [Convert]::ToHexString($lexHash)) {
            Fail 'The built-in predidx-core.sjpi does not match lexicon-core.sjlx.'
        }
    }
}

# --- Built output (after a build): compare every upstream file with its source. ---
if ($Dist) {
    function Same-AsUpstream([string]$built, [string]$path) {
        $source = git -C (Join-Path $root 'upstream/shanjie') rev-parse "HEAD:data/$path"
        $source -ceq (git hash-object --no-filters $built)
    }
    $data = Join-Path $RuntimeRoot 'data'
    Test-CompiledLexicon $data
    Test-CompiledPredictionIndex $data
    $lexiconNames = @(Get-ChildItem (Join-Path $upstream 'lexicon') -File | ForEach-Object Name)
    foreach ($name in $lexiconNames) {
        $file = [pscustomobject]@{ Name=$name }
        $built = Join-Path $data $file.Name
        if (!(Test-Path $built)) { Fail "dist/data is missing lexicon file $($file.Name)."; continue }
        if (!(Same-AsUpstream $built "lexicon/$($file.Name)")) { Fail "dist/data/$($file.Name) differs from upstream." }
    }
    foreach ($id in $upstreamPacks) {
        foreach ($name in "$id-add.tsv", "$id.json") {
            $built = Join-Path $data "packs/$name"
            if (!(Test-Path $built)) { Fail "dist/data/packs is missing $name."; continue }
            if ($name -in 'acg-add.tsv','quotes-add.tsv') {
                $source = Join-Path $upstream "packs/$name"
                $expectedPack = [IO.File]::ReadAllText($source) + [IO.File]::ReadAllText("$root/data/packs/$name")
                if (!(Same-AsUpstream $source "packs/$name") -or ![string]::Equals([IO.File]::ReadAllText($built), $expectedPack, [StringComparison]::Ordinal)) {
                    Fail "dist/data/packs/$name differs from upstream plus the Windows additions."
                }
                continue
            }
            if (!(Same-AsUpstream $built "packs/$name")) { Fail "dist/data/packs/$name differs from upstream." }
        }
    }
    if (!(Test-Path (Join-Path $data 'english-auto.sjea') -PathType Leaf)) { Fail 'dist/data is missing english-auto.sjea.' }
    foreach ($name in $assets.Keys) {
        $built = Join-Path $data "models/builtin/$name"
        if (!(Test-Path $built)) { Fail "dist/data/models/builtin is missing $name." }
    }
}

if ($failures.Count) { $failures | ForEach-Object { Write-Host "FAIL $_" }; throw "Upstream data coverage: $($failures.Count) problem(s)." }
Write-Host "Upstream data coverage ok: $($expected.Count) models, $($upstreamPacks.Count) packs$(if ($Dist) { ', built output compared' })."
