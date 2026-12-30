#Requires -Version 7
param([Parameter(Mandatory)][string]$CorePath)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$engine = Join-Path $CorePath 'src/engine.rs'
$content = (Get-Content $engine -Raw).Replace("`r`n","`n")
function Replace-KeyContract([string]$old,[string]$replacement) {
    if ([regex]::Matches($script:content,[regex]::Escape($old)).Count -ne 1) { throw "Upstream key contract changed: $old" }
    $script:content = $script:content.Replace($old,$replacement)
}
Replace-KeyContract "    pub(crate) layout: Layout,`n    syls: Vec<String>,`n    cursor: usize," "    pub(crate) layout: Layout,`n    syls: Vec<String>,`n    cursor: usize,`n    standalone_tones: bool,"
Replace-KeyContract "            cursor: 0,`n" "            cursor: 0,`n            standalone_tones: true,`n"
Replace-KeyContract 'if let (KeyKind::Char, Some(t)) = (k.kind, tone) {' 'if let (KeyKind::Char, Some(t), true) = (k.kind, tone, self.standalone_tones) {'
$content += "`n" + (Get-Content "$root/platform/key_options_windows.rs" -Raw)
Set-Content $engine $content -Encoding utf8NoBOM
Add-Content "$CorePath/src/ffi.rs" ("`n" + (Get-Content "$root/platform/key_options_windows_ffi.rs" -Raw))
