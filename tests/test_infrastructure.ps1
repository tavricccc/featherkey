#Requires -Version 7
param([string]$ResultRoot)
$ErrorActionPreference='Stop'
$root=Split-Path $PSScriptRoot -Parent
Import-Module "$root/scripts/test-support.psm1" -ErrorAction Stop
Import-Module "$root/scripts/release-support.psm1" -ErrorAction Stop
if(!$ResultRoot){$ResultRoot=Join-Path $root ('build/test-infrastructure-'+[guid]::NewGuid().ToString('N'))}
$null=New-Item -ItemType Directory -Path $ResultRoot -Force
function Assert-Check([bool]$Condition,[string]$Name){if(!$Condition){throw "FAIL $Name"}}
# This existing Windows-only infrastructure test also exercises migration from
# the original CTest payload junction without traversing or modifying its target.
$toolSource=Join-Path $ResultRoot 'tools-source'
$toolCopy=Join-Path $ResultRoot 'tools-migration'
$null=New-Item -ItemType Directory -Path $toolSource -Force
[IO.File]::WriteAllText("$toolSource/core.exe",'private copy fixture')
$null=New-Item -ItemType Junction -Path $toolCopy -Target $toolSource
Copy-TestTools $toolSource $toolCopy
Assert-Check (!((Get-Item $toolCopy).Attributes -band [IO.FileAttributes]::ReparsePoint)) 'Former tools junction becomes a real private directory'
Assert-Check ((Get-Content "$toolSource/core.exe" -Raw) -eq 'private copy fixture') 'Tools migration leaves the junction target intact'
$unexpected=Join-Path $ResultRoot 'unexpected-tools-link'
$null=New-Item -ItemType Junction -Path $unexpected -Target $toolSource
$rejected=$false
try{Copy-TestTools $toolCopy $unexpected}catch{$rejected=$true}
Assert-Check $rejected 'An unexpected tools junction is refused'
Invoke-Timed -Name 'Release transaction self-tests (in-memory API)' -Category 'test.release-transactions' -Action {
    & python "$root/scripts/test_release.py"
    if($LASTEXITCODE){throw 'Release transaction self-tests failed.'}
    & python "$root/scripts/test_release_evidence.py"
    if($LASTEXITCODE){throw 'Release evidence self-tests failed.'}
    & python "$root/scripts/test_diagnostic_progress.py"
    if($LASTEXITCODE){throw 'Diagnostic progress self-tests failed.'}
}
# The synthetic Cargo-layout .cmd files must stay below cmd.exe's path limit
# even when this checkout is itself nested inside an integration worktree.
& "$root/tests/release_guard.ps1" -ResultRoot (Join-Path $ResultRoot 'rg')
# Windows fixture plumbing: the real TSF payload must use sealed bytes and data,
# while its private executable path continues to isolate the core IPC identity.
$guardSource=Join-Path $ResultRoot 'rg/source'
$sealed=Get-ChildItem "$guardSource/build/release-snapshots" -Directory|Select-Object -First 1
$snapshot=Get-ReleaseSnapshot $guardSource $sealed.Name (Get-FileHash "$($sealed.FullName)/snapshot.json").Hash.ToLowerInvariant()
$privatePayload=Join-Path $root ('build/cmake/release-guard-payload-'+[guid]::NewGuid().ToString('N'))
& "$root/scripts/prepare-test-payload.ps1" -Architecture x86 -RuntimeRoot $snapshot.runtime_root -PayloadRoot $privatePayload
Assert-ReleaseRuntimeFixture $snapshot $privatePayload x86
$privateDll=Join-Path $privatePayload 'x86/Featherkey.dll'
(Get-Item -LiteralPath $privateDll).IsReadOnly=$false
[IO.File]::AppendAllText($privateDll,'different tested DLL')
$rejected=$false
try{Assert-ReleaseRuntimeFixture $snapshot $privatePayload x86}catch{$rejected=$true}
Assert-Check $rejected 'A private runtime copy differing from the sealed package DLL is rejected'
Copy-ReleaseFiles "$($snapshot.runtime_root)/x86/Featherkey.dll" $privateDll
Move-Item -LiteralPath "$privatePayload/data" -Destination "$privatePayload/sealed-data-link"
$null=New-Item -ItemType Junction -Path "$privatePayload/data" -Target "$guardSource/dist/data"
$rejected=$false
try{Assert-ReleaseRuntimeFixture $snapshot $privatePayload x86}catch{$rejected=$true}
Assert-Check $rejected 'Live dist data cannot replace the frozen runtime data junction'
'PASS tools isolation, release transactions and release guard'
