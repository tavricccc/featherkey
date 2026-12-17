#Requires -Version 7
# Normal packaging creates a candidate. Only guarded promotion completes a local release.
[CmdletBinding(DefaultParameterSetName='Candidate')]
param(
    [Parameter(ParameterSetName='Candidate')][switch]$UseExistingBuild,
    [Parameter(ParameterSetName='Candidate')][switch]$SkipVerify,
    [Parameter(ParameterSetName='Candidate')][ValidatePattern('^[0-9a-f]{32}$')][string]$CandidateId=[guid]::NewGuid().ToString('N'),
    [Parameter(ParameterSetName='Candidate')][string]$SnapshotHash,
    [Parameter(ParameterSetName='Candidate')][string]$PackagingPermitPath,
    [Parameter(Mandatory,ParameterSetName='Promote')][switch]$Promote,
    [Parameter(Mandatory,ParameterSetName='CiArtifact')][switch]$ExportCiArtifact,
    [Parameter(Mandatory,ParameterSetName='Promote')][Parameter(Mandatory,ParameterSetName='CiArtifact')][string]$ReportPath
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
. "$PSScriptRoot/preserve-output.ps1"
Import-Module "$PSScriptRoot/release-support.psm1" -ErrorAction Stop
if($Promote -or $ExportCiArtifact){
    $null=Complete-ReleaseArtifact -ProjectRoot $root -ReportPath $ReportPath -CiArtifact:$ExportCiArtifact
    return
}
$candidateRoot=Join-Path $root "build/release-candidates/$CandidateId"
$snapshot=$null;$permit=$null
if($SnapshotHash -or $PackagingPermitPath){
    if(!$UseExistingBuild -or $SkipVerify){throw 'A RELEASE snapshot requires existing builds and full package integrity verification.'}
    $permit=Assert-ReleasePackagingPermit $root $PackagingPermitPath $CandidateId $SnapshotHash
    $snapshot=$permit.snapshot
}
Push-Location $root
try {
    if (!$UseExistingBuild) {
        & "$PSScriptRoot/build.ps1"
    }
    $output = Join-Path $candidateRoot 'package'
    $runtimeRoot=if($snapshot){$snapshot.runtime_root}else{Join-Path $root 'dist'}
    if(!(Test-Path -LiteralPath "$runtimeRoot/tools/featherkey-word-helper.exe")){throw 'Missing per-user add-word helper; refusing an incomplete package.'}
    Preserve-Output $output
    if($snapshot){
        Copy-ReleaseFiles $snapshot.runtime_root $output
        Assert-ReleasePackageCopy $snapshot $output
    }else{
        & "$PSScriptRoot/prepare-licenses.ps1"
        Copy-ReleasePackageInputs $root $runtimeRoot $output
    }
    $hashes = Get-ChildItem $output -File -Recurse | Where-Object Name -ne 'SHA256SUMS.txt' | ForEach-Object {
        $relative = [System.IO.Path]::GetRelativePath($output,$_.FullName)
        "$( (Get-FileHash $_.FullName -Algorithm SHA256).Hash.ToLowerInvariant() )  $relative"
    }
    Set-Content "$output/SHA256SUMS.txt" $hashes -Encoding utf8NoBOM
    if (!$SkipVerify) {
        & "$output/tools/featherkey-manager.exe" verify-package $output
        if ($LASTEXITCODE) { throw 'Native package verification failed.' }
    }
    # The online package is the same verified package without the built-in model files MODEL-SOURCES.json lists;
    # setup downloads them, or reuses the current install's. Its checksums are the full package's lines for the files it keeps.
    $online = Join-Path $candidateRoot 'package-online'
    Preserve-Output $online
    $models = @(Get-OnlineOmittedModels $output)
    $kept = @(Get-Content "$output/SHA256SUMS.txt" | Where-Object { $models -notcontains ($_ -split '  ',2)[1].Replace('\','/') })
    Get-ChildItem $output -File -Recurse | Where-Object Name -ne 'SHA256SUMS.txt' | ForEach-Object {
        $relative = [IO.Path]::GetRelativePath($output,$_.FullName)
        if ($models -notcontains $relative.Replace('\','/')) { Copy-ReleaseFiles $_.FullName (Join-Path $online $relative) }
    }
    Set-Content "$online/SHA256SUMS.txt" $kept -Encoding utf8NoBOM
    if (!$SkipVerify) {
        & "$online/tools/featherkey-manager.exe" verify-package $online
        if ($LASTEXITCODE) { throw 'Native online package verification failed.' }
    }
    # The distributed forms are single-file installers: the setup stub carrying the online package, and an offline one carrying the full package.
    $setup = Join-Path $candidateRoot 'Featherkey-Windows-Setup.exe'
    $offline = Join-Path $candidateRoot 'Featherkey-Windows-Setup-Offline.exe'
    Preserve-Output $setup
    Preserve-Output $offline
    $packagingRoot=if($snapshot){Join-Path $snapshot.root 'packaging'}else{Join-Path $root 'dist/setup'}
    if($snapshot){Assert-ReleasePackageCopy $snapshot $output;Assert-OnlinePackage $output $online}
    & "$packagingRoot/shanjie-pack.exe" "$packagingRoot/安裝輕羽輸入法.exe" $online $setup
    if ($LASTEXITCODE) { throw 'Single-file installer packing failed.' }
    & "$packagingRoot/shanjie-pack.exe" "$packagingRoot/安裝輕羽輸入法.exe" $output $offline
    if ($LASTEXITCODE) { throw 'Offline installer packing failed.' }
    if($snapshot){
        $null=Get-ReleaseSnapshot $root $snapshot.id $snapshot.sha256 -VerifyFiles
        Assert-ReleasePackageCopy $snapshot $output
        Assert-OnlinePackage $output $online
        $null=Assert-ReleasePackagingPermit $root $PackagingPermitPath $CandidateId $SnapshotHash
    }
    $installerHash=(Get-FileHash -LiteralPath $setup).Hash.ToLowerInvariant()
    Set-Content "$setup.sha256" "$installerHash  Featherkey-Windows-Setup.exe" -Encoding utf8NoBOM
    $offlineHash=(Get-FileHash -LiteralPath $offline).Hash.ToLowerInvariant()
    Set-Content "$offline.sha256" "$offlineHash  Featherkey-Windows-Setup-Offline.exe" -Encoding utf8NoBOM
    $candidate=[ordered]@{schema=2;id=$CandidateId;snapshot_id=$snapshot.id;snapshot_sha256=$snapshot.sha256;packaging_permit_sha256=$permit.sha256;source=(Get-ReleaseIdentity $root);integrity_verified=(!$SkipVerify);installer_sha256=$installerHash;offline_installer_sha256=$offlineHash;created_utc=[DateTimeOffset]::UtcNow.ToString('O')}
    [IO.File]::WriteAllText((Join-Path $candidateRoot 'candidate.json'),($candidate|ConvertTo-Json -Depth 5),[Text.UTF8Encoding]::new($false))
    Write-Host "Candidate only: $setup and $offline. Complete local release with scripts/release.ps1."
} finally { Pop-Location }
