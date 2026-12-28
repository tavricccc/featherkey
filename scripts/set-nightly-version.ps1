#Requires -Version 7
# Nightly builds only: stamps X.Y.Z-Nightly.N-<sha6> into the four version files and commits it
# in the throwaway Actions checkout, so release identity checks see one consistent, clean version.
# X.Y.Z is the next release (the beta's own version, or the minor after the stable one); N resets
# to 1 after each release version bump and increments per first-parent commit on main. Never run it
# in a working copy that is pushed.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
if ($env:GITHUB_ACTIONS -ne 'true') { throw 'Nightly versions are stamped only in GitHub Actions checkouts.' }
$isShallow = (& git -C $root rev-parse --is-shallow-repository).Trim()
if ($LASTEXITCODE -or $isShallow -eq 'true') { throw 'Full git history (fetch-depth: 0) is required to compute the nightly build number.' }
$headSha = (& git -C $root rev-parse --verify HEAD).Trim()
if ($LASTEXITCODE -or $headSha -notmatch '^[0-9a-f]{40}$') { throw 'Cannot identify the current commit SHA.' }
$shortSha = $headSha.Substring(0, 6).ToLowerInvariant()

$channelPath = Join-Path $root 'RELEASE-CHANNEL.json'
$channel = Get-Content -LiteralPath $channelPath -Raw | ConvertFrom-Json
$match = [regex]::Match($channel.version, '^(\d+)\.(\d+)\.(\d+)(?:-beta\.\d+)?$')
if (!$match.Success) { throw "Unexpected release version: $($channel.version)" }
$channelCommits = @(& git -C $root log --first-parent --format=%H -- RELEASE-CHANNEL.json)
if ($LASTEXITCODE -or !$channelCommits.Count) { throw 'Cannot find RELEASE-CHANNEL.json history.' }
$baseCommit = $null
foreach ($commit in $channelCommits) {
    $raw = (& git -C $root show "${commit}:RELEASE-CHANNEL.json" 2>$null) -join "`n"
    if ($LASTEXITCODE) { break }
    try { $ver = ($raw | ConvertFrom-Json).version } catch { break }
    if ($ver -cne $channel.version) { break }
    $baseCommit = $commit
}
if (!$baseCommit) { throw "Cannot find the commit that set version $($channel.version)." }
$sinceBase = [int](& git -C $root rev-list --first-parent --count "$baseCommit..HEAD").Trim()
if ($LASTEXITCODE) { throw 'Cannot count commits since the last release version.' }
$buildNumber = $sinceBase + 1
# Releases ship features as minor versions, so nightlies after a stable release build toward the next minor.
$minor, $patch = if ($channel.prerelease) { [int]$match.Groups[2].Value, [int]$match.Groups[3].Value } else { ([int]$match.Groups[2].Value + 1), 0 }
$version = "$($match.Groups[1].Value).$minor.$patch-Nightly.$buildNumber-$shortSha"

$series = $version.Split('-')[0]
$sections = @(& "$PSScriptRoot/nightly-notes.ps1" -BaseCommit $baseCommit -Series $series)
if (!$sections.Count -or !$sections[0].StartsWith("## $version`n")) { throw 'Missing nightly changes.' }
# Include every unpublished nightly since the last published nightly tag of this series, so cancelled runs are not lost.
$prevBuild = (& git -C $root tag -l "v$series-Nightly.*" |
    ForEach-Object { if ($_ -match '-Nightly\.(\d+)-') { [int]$Matches[1] } } |
    Where-Object { $_ -lt $buildNumber } |
    Measure-Object -Maximum).Maximum
$releaseNotes = if ($null -ne $prevBuild) {
    @($sections | Where-Object { $_ -match '^## [^-]+-Nightly\.(\d+)-' -and [int]$Matches[1] -gt $prevBuild })
} else {
    $sections
}
if (!$releaseNotes.Count) { $releaseNotes = @($sections[0]) }
($releaseNotes -join "`n`n") | Set-Content "$root/nightly-notes.md" -Encoding utf8NoBOM
$history = Get-Content "$root/Changelog.md" -Raw
$boundary = $history.IndexOf("## $($channel.version)（")
if ($boundary -lt 0) { throw 'Missing stable changelog boundary.' }
(($sections -join "`n`n") + "`n`n" + $history.Substring($boundary)) | Set-Content "$root/Changelog.md" -Encoding utf8NoBOM
& git -C $root add -- nightly-notes.md
if ($LASTEXITCODE) { throw 'Cannot stage nightly notes.' }

function Set-VersionText([string]$Path, [string]$Pattern, [string]$Replacement) {
    $full = Join-Path $root $Path
    $text = [IO.File]::ReadAllText($full)
    $updated = [regex]::Replace($text, $Pattern, $Replacement, [Text.RegularExpressions.RegexOptions]::Multiline)
    if ($updated -ceq $text) { throw "Version not found in $Path" }
    [IO.File]::WriteAllText($full, $updated, [Text.UTF8Encoding]::new($false))
}
Set-VersionText 'windows/Cargo.toml' '(?<=^\[package\][^\[]*?^version = ")[^"]+' $version
Set-VersionText 'windows/Cargo.lock' '(?<=name = "shanjie-windows"\r?\nversion = ")[^"]+' $version
Set-VersionText 'ui/Shanjie.UI.csproj' '(?<=<Version>)[^<]+(?=</Version>)' $version
$channel.version = $version
$channel.prerelease = $true
[IO.File]::WriteAllText($channelPath, (($channel | ConvertTo-Json) -replace "`r`n", "`n") + "`n", [Text.UTF8Encoding]::new($false))

Import-Module "$PSScriptRoot/release-support.psm1" -ErrorAction Stop
& git -C $root -c user.name=featherkey-nightly -c user.email=nightly@localhost commit --quiet -m "chore: nightly $version" -- Changelog.md nightly-notes.md windows/Cargo.toml windows/Cargo.lock ui/Shanjie.UI.csproj RELEASE-CHANNEL.json
if ($LASTEXITCODE) { throw 'Cannot commit the nightly version stamp.' }
$identity = Get-ReleaseIdentity $root
if ($identity.version -cne $version -or !$identity.clean) { throw 'The nightly version stamp is inconsistent.' }
if ($env:GITHUB_OUTPUT) { "version=$version" >> $env:GITHUB_OUTPUT }
$version
