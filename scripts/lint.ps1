#Requires -Version 7
param([string]$Base, [switch]$StaticOnly)
$ErrorActionPreference = 'Stop'
Push-Location (Split-Path $PSScriptRoot -Parent)
try {
    if (!$Base) {
        $Base = git merge-base HEAD origin/main
        if ($LASTEXITCODE) { throw 'Cannot resolve the branch base. Supply -Base <commit>.' }
    }
    $paths = git -c core.quotepath=false ls-files --cached --others --exclude-standard -- '*.ps1' '*.psm1'
    if ($LASTEXITCODE) { throw 'Cannot enumerate PowerShell sources.' }
    foreach ($path in $paths) {
        if (!(Test-Path -LiteralPath $path -PathType Leaf)) { continue }
        $tokens = $null
        $errors = $null
        $null = [System.Management.Automation.Language.Parser]::ParseFile(
            (Resolve-Path -LiteralPath $path).Path, [ref]$tokens, [ref]$errors)
        if ($errors) { throw "${path}: $($errors.Message -join '; ')" }
    }
    $options = @(if ($StaticOnly) { '--static-only' })
    python scripts/lint.py --base $Base @options
    if ($LASTEXITCODE) { throw 'Source quality checks failed.' }
} finally {
    Pop-Location
}
