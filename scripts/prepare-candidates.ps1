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
Replace-Contract '    punct: HashMap<char, Vec<String>>,' "    punct: HashMap<char, Vec<String>>,`n    windows_punct_enabled: bool,`n    windows_idle_symbols: bool,`n    windows_full_punct_mask: u32,`n    windows_chinese_punct: bool,"
Replace-Contract '            punct: default_punct(),' "            punct: default_punct(),`n            windows_punct_enabled: false,`n            windows_idle_symbols: false,`n            windows_full_punct_mask: 0,`n            windows_chinese_punct: false,"
# Use the original symbol keys and rules, changing only the width of the matched literal.
$oldWindowsSymbol = @'
    /// Key scheme 1 rule 2m: all 21 Shift+<symbol> keys and 5 plain non-Zhuyin/non-tone symbol keys (`[ ] \ ' =`) produce half-width ASCII.
    /// Plain backtick (`` ` ``) is handled by rule 2b (leader key) instead.
    pub(super) fn ms_punct_of(&self, ch: char, m: u32, is_char: bool) -> Option<char> {
        if !is_char {
            return None;
        }
        if m == MOD_SHIFT {
            HALF_PUNCT_SHIFT.iter().find(|e| e.keycap == ch).map(|e| e.ascii)
        } else if m == 0 && ch != '`' && !self.is_zhuyin_or_tone(ch) {
            HALF_PUNCT_PLAIN.iter().find(|e| e.keycap == ch).map(|e| e.ascii)
        } else {
            None
        }
    }
'@
$windowsSymbol = @'
    /// Key scheme 1 rule 2m: symbol keys default to ASCII. The Windows mask can widen them in Chinese mode.
    /// Plain backtick (`` ` ``) is handled by rule 2b (leader key) instead.
    pub(super) fn ms_punct_of(&self, ch: char, m: u32, is_char: bool) -> Option<char> {
        if !is_char || self.windows_chinese_punct {
            return None;
        }
        let entry = if m == MOD_SHIFT {
            HALF_PUNCT_SHIFT.iter().find(|e| e.keycap == ch)
        } else if m == 0 && ch != '`' && !self.is_zhuyin_or_tone(ch) {
            HALF_PUNCT_PLAIN.iter().find(|e| e.keycap == ch)
        } else {
            None
        }?;
        if !self.ascii && self.windows_full_punct_mask & (1 << entry.bit) != 0 {
            char::from_u32(entry.ascii as u32 + 0xfee0)
        } else {
            Some(entry.ascii)
        }
    }
'@
Replace-Contract $oldWindowsSymbol $windowsSymbol
$idleWindowsSymbol = @'
                self.clear_left();
                if self.fw() {
                    return Ok(self.view(true, out_c.to_string()));
                }
                return self.passthrough(String::new());
            }
        } else {
'@
$idleWindowsSymbolCommit = @'
                self.clear_left();
                // App passthrough would type the key's ASCII value instead of this configured symbol.
                if self.fw() || !out_c.is_ascii() {
                    return Ok(self.view(true, out_c.to_string()));
                }
                return self.passthrough(String::new());
            }
        } else {
'@
Replace-Contract $idleWindowsSymbol $idleWindowsSymbolCommit
# Allow key scheme 1 to use Apple / McBopomofo punctuation rules when enabled by Windows settings.
Replace-Contract '        self.backtick_key == 2 || (ms && self.backtick_key == 0)' '        self.backtick_key == 2 || (ms && !self.windows_chinese_punct && self.backtick_key == 0)'
Replace-Contract '        if !self.ascii && is_char && m == 0 && k.ch == ''`'' && (ms || self.leader_key_on(ms)) {' '        if !self.ascii && is_char && m == 0 && k.ch == ''`'' && ((ms && !self.windows_chinese_punct) || self.leader_key_on(ms)) {'
Replace-Contract '        let rule_2 = !ms || (self.cands.is_none() && is_char && (self.shift_types_full(k.ch, m) || (m == 0 && k.ch == ''`'' && !self.ascii)));' '        let rule_2 = !ms || self.windows_chinese_punct || (self.cands.is_none() && is_char && (self.shift_types_full(k.ch, m) || (m == 0 && k.ch == ''`'' && !self.ascii)));'
# Add reading and original-key items to the lexicon window opened by upstream.
Replace-Contract '    fn open_candidates_with_anchor(&mut self, rows: Vec<Pred>, anchor_start: Option<usize>, max_l_cap: Option<usize>) {' "    fn open_candidates_with_anchor(&mut self, rows: Vec<Pred>, anchor_start: Option<usize>, max_l_cap: Option<usize>) {`n        self.open_candidates_upstream(rows, anchor_start, max_l_cap);`n        self.decorate_windows_candidates();`n    }`n`n    fn open_candidates_upstream(&mut self, rows: Vec<Pred>, anchor_start: Option<usize>, max_l_cap: Option<usize>) {"
# The Windows key scheme highlights the character at the caret in the candidate row, so the active word follows it.
Replace-Contract '                let target = if self.cursor == 0 { 0 } else { (self.cursor - 1).min(self.syls.len() - 1) };' '                let target = if self.windows_punct_enabled && self.key_scheme == 1 && self.cursor < self.syls.len() { self.cursor } else if self.cursor == 0 { 0 } else { (self.cursor - 1).min(self.syls.len() - 1) };'
# Key scheme 0 vertical lists with vertical_expand enabled page by whole pages and expand into 3 columns on Left/Right.
$oldVerticalPage = @'
            } else {
                let last_first = total.saturating_sub(PAGE_SIZE);
                if delta == 1 && c.first < last_first {
                    c.first = (c.first + PAGE_SIZE).min(last_first);
                    c.sel = c.sel.max(c.first);
                } else if delta == -1 && c.first > 0 {
                    c.first = c.first.saturating_sub(PAGE_SIZE);
                    c.sel = c.first;
                }
            }
'@
$newVerticalPage = @'
            } else if c.win_expand {
                if delta == 1 {
                    if c.first + PAGE_SIZE < total {
                        c.first += PAGE_SIZE;
                        c.sel = c.first;
                    }
                } else if c.first >= PAGE_SIZE {
                    c.first -= PAGE_SIZE;
                    c.sel = c.first;
                }
            } else {
                let last_first = total.saturating_sub(PAGE_SIZE);
                if delta == 1 && c.first < last_first {
                    c.first = (c.first + PAGE_SIZE).min(last_first);
                    c.sel = c.sel.max(c.first);
                } else if delta == -1 && c.first > 0 {
                    c.first = c.first.saturating_sub(PAGE_SIZE);
                    c.sel = c.first;
                }
            }
'@
Replace-Contract $oldVerticalPage $newVerticalPage
$oldScheme0Vertical = @'
        if self.cands.as_ref().is_some_and(|c| c.ms && c.vertical) {
            return self.candidate_key_ms(k);
        }
'@
$newScheme0Vertical = @'
        if self.cands.as_ref().is_some_and(|c| c.ms && c.vertical) {
            return self.candidate_key_ms(k);
        }
        if self.cands.as_ref().is_some_and(|c| !c.ms && c.vertical && c.win_expand) {
            return self.candidate_key_vertical_expand(k);
        }
'@
Replace-Contract $oldScheme0Vertical $newScheme0Vertical
$content += "`n" + (Get-Content "$root/platform/input_windows.rs" -Raw)
$content += "`n" + (Get-Content "$root/platform/vertical_expand_windows.rs" -Raw)
Set-Content $engine $content -Encoding utf8NoBOM
Add-Content (Join-Path $CorePath 'src/ffi.rs') ("`n" + (Get-Content "$root/platform/input_windows_ffi.rs" -Raw))
