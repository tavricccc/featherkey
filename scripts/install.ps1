#Requires -Version 7
#Requires -RunAsAdministrator
$ErrorActionPreference = 'Stop'
& (Join-Path $PSScriptRoot '../tools/featherkey-manager.exe') install
if ($LASTEXITCODE) { throw '輕羽注音安裝未完成。' }
