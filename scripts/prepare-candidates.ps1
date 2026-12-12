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
# Add the Windows default table only when the caller enables Windows input options.
Replace-Contract '    punct: HashMap<char, Vec<String>>,' "    punct: HashMap<char, Vec<String>>,`n    windows_punct_enabled: bool,`n    windows_idle_symbols: bool,"
Replace-Contract '            punct: default_punct(),' "            punct: default_punct(),`n            windows_punct_enabled: false,`n            windows_idle_symbols: false,"
# Add reading and original-key items to the lexicon window opened by upstream.
Replace-Contract '    fn open_candidates_with_anchor(&mut self, rows: Vec<Pred>, anchor_start: Option<usize>, max_l_cap: Option<usize>) {' "    fn open_candidates_with_anchor(&mut self, rows: Vec<Pred>, anchor_start: Option<usize>, max_l_cap: Option<usize>) {`n        self.open_candidates_upstream(rows, anchor_start, max_l_cap);`n        self.decorate_windows_candidates();`n    }`n`n    fn open_candidates_upstream(&mut self, rows: Vec<Pred>, anchor_start: Option<usize>, max_l_cap: Option<usize>) {"
# The Windows key scheme highlights the character at the caret in the candidate row, so the active word follows it.
Replace-Contract '                let target = if self.cursor == 0 { 0 } else { (self.cursor - 1).min(self.syls.len() - 1) };' '                let target = if self.key_scheme == 1 && self.cursor < self.syls.len() { self.cursor } else if self.cursor == 0 { 0 } else { (self.cursor - 1).min(self.syls.len() - 1) };'
$content += "`n" + (Get-Content "$root/platform/input_windows.rs" -Raw)
Set-Content $engine $content -Encoding utf8NoBOM
Add-Content (Join-Path $CorePath 'src/ffi.rs') ("`n" + (Get-Content "$root/platform/input_windows_ffi.rs" -Raw))
