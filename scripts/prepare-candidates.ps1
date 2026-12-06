#Requires -Version 7
param([Parameter(Mandatory)][string]$CorePath)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$engine = Join-Path $CorePath 'src/engine.rs'
$content = (Get-Content $engine -Raw).Replace("`r`n","`n")
function Replace-Contract([string]$old, [string]$replacement, [int]$count = 1) {
    $old = $old.Replace("`r`n","`n")
    $replacement = $replacement.Replace("`r`n","`n")
    if ([regex]::Matches($script:content,[regex]::Escape($old)).Count -ne $count) {
        throw "Upstream candidate anchor contract changed: $old"
    }
    $script:content = $script:content.Replace($old,$replacement)
}
# Windows adds items to the list upstream opened (platform/input_windows.rs `decorate_windows_candidates`), and a
# Windows mark keeps its alternatives under key scheme 1 (`windows_mark_alternatives`).
Replace-Contract '    fn open_candidates_with_anchor(&mut self, rows: Vec<Pred>, anchor_start: Option<usize>, max_l_cap: Option<usize>) {' "    fn open_candidates_with_anchor(&mut self, rows: Vec<Pred>, anchor_start: Option<usize>, max_l_cap: Option<usize>) {`n        let scheme = self.key_scheme;`n        if self.windows_mark_alternatives(anchor_start) { self.key_scheme = 0; }`n        self.open_candidates_upstream(rows, anchor_start, max_l_cap);`n        if self.key_scheme != scheme {`n            self.key_scheme = scheme;`n            if let Some(c) = self.cands.as_mut() { c.ms = true; }`n        }`n        self.decorate_windows_candidates();`n    }`n`n    fn open_candidates_upstream(&mut self, rows: Vec<Pred>, anchor_start: Option<usize>, max_l_cap: Option<usize>) {"
$content += "`n" + (Get-Content "$root/platform/input_windows.rs" -Raw)
Set-Content $engine $content -Encoding utf8NoBOM
Add-Content (Join-Path $CorePath 'src/ffi.rs') ("`n" + (Get-Content "$root/platform/input_windows_ffi.rs" -Raw))
