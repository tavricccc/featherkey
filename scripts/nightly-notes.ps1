#Requires -Version 7
# Use first-parent order, exactly like the nightly version stamp. Old nightly tags are deleted.
param([Parameter(Mandatory)][string]$BaseCommit, [Parameter(Mandatory)][string]$Series)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
function Read-History([string[]]$Arguments) {
    $lines = & git -C $root @Arguments
    if ($LASTEXITCODE) { throw "Cannot read nightly history ($Arguments)" }
    $lines
}
$commits = @(Read-History @('rev-list','--first-parent',"$BaseCommit^..HEAD"))
$sections = foreach ($sha in $commits) {
    $number = $commits.Count - [array]::IndexOf($commits, $sha)
    $version = "$Series-Nightly.$number-$($sha.Substring(0,6))"
    $paths = Read-History @('diff','--name-only',"$sha^",$sha)
    if ($sha -ne $commits[0] -and !($paths -notmatch '^([^/]+\.md|docs/.*|\.github/(ISSUE_TEMPLATE/.*|pull_request_template\.md))$')) { continue }
    $changes = @(Read-History @('diff','-U0',"$sha^",$sha,'--','Changelog.md') |
        Where-Object { $_ -match '^\+- ' } | ForEach-Object { $_.Substring(1) })
    if (!$changes.Count -or $sha -eq $BaseCommit) {
        $message = @(Read-History @('show','-s','--format=%B',$sha) | Where-Object { $_.Trim() })
        $title = if ($message[0] -like 'Merge pull request*' -and $message.Count -gt 1) { $message[1] } else { $message[0] }
        $changes = @("- $title")
    }
    "## $version`n`n$($changes -join "`n")"
    if ($paths -contains 'scripts/nightly-notes.ps1' -and
        (Read-History @('diff','--diff-filter=A','--name-only',"$sha^",$sha,'--','scripts/nightly-notes.ps1'))) { break }
}
$sections
