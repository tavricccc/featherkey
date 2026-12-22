#Requires -Version 7
param([Parameter(Mandatory)][string]$CorePath)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$file = Join-Path $CorePath 'src/engine.rs'
$content = (Get-Content $file -Raw).Replace("`r`n","`n")
function Replace-LearningContract([string]$old, [string]$new) {
    if ([regex]::Matches($script:content, [regex]::Escape($old)).Count -ne 1) { throw "Upstream selection-learning contract changed: $old" }
    $script:content = $script:content.Replace($old, $new)
}
Replace-LearningContract '    learner: Learner,' "    learner: Learner,`n    windows_selection_learning: bool,`n    windows_learning_prefix: Option<WindowsLearningPrefix>,`n    windows_partial_commit: bool,`n    windows_confirmed: ConfirmedWords,"
Replace-LearningContract '            learner: Learner::default(),' "            learner: Learner::default(),`n            windows_selection_learning: false,`n            windows_learning_prefix: None,`n            windows_partial_commit: false,`n            windows_confirmed: ConfirmedWords::default(),"
# `picked` marks a word the user chose in the window or the prediction row, by any key or the mouse.
Replace-LearningContract 'struct Fixed {' "#[derive(Clone)]`nstruct Fixed {`n    picked: bool,"
if ([regex]::Matches($content, [regex]::Escape('Fixed { start')).Count -ne 4) { throw 'Upstream Fixed constructors changed.' }
$content = $content.Replace('Fixed { start', 'Fixed { picked: false, start')
$multilineFixed = "self.fixed.push(Fixed {`n                start:"
if ([regex]::Matches($content, [regex]::Escape($multilineFixed)).Count -ne 2) { throw 'Upstream multiline Fixed constructors changed.' }
$content = $content.Replace($multilineFixed, "self.fixed.push(Fixed {`n                picked: false,`n                start:")
Replace-LearningContract '    fn choose(&mut self, idx: usize) -> Result<(), EngineError> {' '    fn choose_without_selection_learning(&mut self, idx: usize) -> Result<(), EngineError> {'
Replace-LearningContract '    fn apply_pred(&mut self, mut p: Pred, chain: bool) -> Result<Output, EngineError> {' '    fn apply_pred_without_selection_learning(&mut self, mut p: Pred, chain: bool) -> Result<Output, EngineError> {'
Replace-LearningContract '    fn learn_commit(&mut self, display: &str) {' '    fn learn_commit_original(&mut self, display: &str) {'
Replace-LearningContract '    fn persist(&mut self, touched: &[Record]) {' "    fn persist(&mut self, touched: &[Record]) {`n        if self.learner.windows_preview_active() { return; }"
Replace-LearningContract '    pub fn key(&mut self, key: Key) -> Result<Output, EngineError> {' "    pub fn key(&mut self, key: Key) -> Result<Output, EngineError> {`n        if self.restore_windows_selection() { self.refresh()?; }"
Replace-LearningContract '    pub fn insert_windows_literal(&mut self, text: &str) -> Result<Output, EngineError> {' "    pub fn insert_windows_literal(&mut self, text: &str) -> Result<Output, EngineError> {`n        if self.restore_windows_selection() { self.refresh()?; }"
Replace-LearningContract '    fn clear_all(&mut self) {' "    fn clear_all(&mut self) {`n        self.restore_windows_selection();`n        self.windows_learning_prefix = None;"
Replace-LearningContract '    pub fn set_learning(&mut self, on: bool) {' "    pub fn set_learning(&mut self, on: bool) {`n        if !on { self.restore_windows_selection(); self.windows_learning_prefix = None; }"
Replace-LearningContract '    pub fn learning_clear(&mut self) -> Result<(), StoreError> {' "    pub fn learning_clear(&mut self) -> Result<(), StoreError> {`n        self.restore_windows_selection();`n        self.windows_learning_prefix = None;"
Replace-LearningContract '        let commit = if mode == ResetMode::Commit { digits + &self.shown().0 } else { String::new() };' "        if mode == ResetMode::Commit && self.windows_selection_learning { self.learn_commit(&self.display.clone()); }`n        let commit = if mode == ResetMode::Commit { digits + &self.shown().0 } else { String::new() };"
# Keep the submitted head's reading, chosen text and context until the remaining tail is committed.
Replace-LearningContract "        let commit = self.take_commit();`n        self.advance_left_after_commit(&left, &left_full, left_cut, &commit);" "        let mut prefix = self.windows_learning_prefix.take();`n        let paused = self.paused;`n        if self.windows_selection_learning && self.learning && !paused {`n            if prefix.as_ref().is_some_and(|p| p.syls.len() + self.syls.len() > MAX_SYLLABLES) {`n                self.windows_learning_prefix = prefix.take();`n                self.learn_windows_composition(&self.display.clone(), false);`n                self.windows_learning_prefix = None;`n            } else {`n                prefix.get_or_insert_with(|| WindowsLearningPrefix { left: context_key(&left), ..Default::default() }).append(self, &self.display);`n            }`n        }`n        self.windows_partial_commit = true;`n        let commit = self.take_commit();`n        self.windows_partial_commit = false;`n        self.advance_left_after_commit(&left, &left_full, left_cut, &commit);"
Replace-LearningContract "        self.cursor = cursor;`n        if let Some(tail_path) = tail_path {`n            self.display = tail_path.iter().map(|p| p.word.as_str()).collect();`n            self.path = tail_path;`n            self.mixed_sync();`n        } else {`n            self.refresh()?;`n        }`n        Ok(commit)" "        self.cursor = cursor;`n        self.paused = paused;`n        self.windows_learning_prefix = prefix;`n        if let Some(tail_path) = tail_path {`n            self.display = tail_path.iter().map(|p| p.word.as_str()).collect();`n            self.path = tail_path;`n            self.mixed_sync();`n        } else {`n            self.refresh()?;`n        }`n        self.preview_windows_selection();`n        Ok(commit)"
# Confirmed words (platform/confirmed_words_windows.rs): their store follows the learning store.
Replace-LearningContract '        self.store = Some(store);' "        self.store = Some(store);`n        self.windows_confirmed.open(dir);"
Replace-LearningContract '        self.learner.clear();' "        self.learner.clear();`n        let confirmed = self.windows_confirmed.clear();"
Replace-LearningContract '        store.clear()?;' "        store.clear()?;`n        confirmed?;"
Replace-LearningContract "            f.pre = None;`n            f.displaced_new.clear();" "            f.picked = false;`n            f.pre = None;`n            f.displaced_new.clear();"
Replace-LearningContract "                f.pre = None;`n            }`n            // docs/spec/learning.md §9.1" "                f.picked = false;`n                f.pre = None;`n            }`n            // docs/spec/learning.md §9.1"
Replace-LearningContract '        self.learner.forget(reading, word);' "        self.learner.forget(reading, word);`n        self.windows_confirmed.forget(reading, word);"
Replace-LearningContract '        let pre = (self.learning && !suppress_multi).then(String::new);' @'
        // A confirmed word picked from the row is counted by its own store, not taught as a new word.
        let pre = (self.learning && !suppress_multi && !(self.windows_confirmed.has(&reading, &word) && !self.in_lexicon(&reading, &word))).then(String::new);
'@.TrimEnd()
Replace-LearningContract '        let (m, end) = (reading.len(), self.cursor);' @'
        let (m, end) = (reading.len(), self.cursor);
        let picked = self.learning && m >= NEWWORD_MIN && reading[..] == self.syls[start..end];
'@.TrimEnd()
Replace-LearningContract 'self.fixed.push(Fixed { picked: false, start, end: start + m, word, pre, key,' 'self.fixed.push(Fixed { picked, start, end: start + m, word, pre, key,'
Replace-LearningContract '        self.fixed.push(Fixed { picked: false, start, end, word, pre, key, pick_keys, zh,' @'
        let picked = self.learning && (idx >= c.rows.len() || end - start >= NEWWORD_MIN) && !c.alt.contains_key(&idx);
        self.fixed.push(Fixed { picked, start, end, word, pre, key, pick_keys, zh,
'@.TrimEnd()
Replace-LearningContract '            let (syls, learner, lex, colloq) = (&self.syls, self.learning_read.then_some(&self.learner), &self.lex, self.tone3);' "            let (syls, learner, lex, colloq) = (&self.syls, self.learning_read.then_some(&self.learner), &self.lex, self.tone3);`n            let confirmed = &self.windows_confirmed;"
Replace-LearningContract '                    || lex.has_with(r, &f.word, colloq)' "                    || lex.has_with(r, &f.word, colloq)`n                    || confirmed.has(r, &f.word)"
# Confirmed words over the typed readings take part in the decode as fixed words; the user's picks stay in self.fixed.
Replace-LearningContract @'
        let mut lp_fixed = Vec::with_capacity(self.fixed.len());
        let mut delta_fixed = Vec::with_capacity(self.fixed.len());
        for f in &self.fixed {
'@.TrimEnd() @'
        let mut preferred = self.confirmed_composition_defaults();
        let fixed = if preferred.is_empty() {
            &self.fixed
        } else {
            preferred.extend(self.fixed.iter().cloned());
            preferred.sort_by_key(|f| f.start);
            &preferred
        };
        let mut lp_fixed = Vec::with_capacity(fixed.len());
        let mut delta_fixed = Vec::with_capacity(fixed.len());
        for f in fixed {
'@.TrimEnd()
Replace-LearningContract "            } else {`n                // A fixed new word scores S(w) of its record" "            } else if self.windows_confirmed.has(r, &f.word) {`n                (NEWWORD_SHADOW, 0.0)`n            } else {`n                // A fixed new word scores S(w) of its record"
Replace-LearningContract @'
        for gap in 0..=self.fixed.len() {
            let from = if gap == 0 { 0 } else { self.fixed[gap - 1].end };
            let right = self.fixed.get(gap);
'@.TrimEnd() @'
        for gap in 0..=fixed.len() {
            let from = if gap == 0 { 0 } else { fixed[gap - 1].end };
            let right = fixed.get(gap);
'@.TrimEnd()
Replace-LearningContract 'let prev = match gap.checked_sub(1).map(|g| &self.fixed[g]) {' 'let prev = match gap.checked_sub(1).map(|g| &fixed[g]) {'
# The candidate window lists confirmed words with the lexicon's of the same length; the reading's choice comes first.
Replace-LearningContract '        for l in (1..=self.lex.max_len.max(NEWWORD_MAX).min(max_cap)).rev() {' "        let special_items = list.len() - rows.len();`n        let confirmed_on = self.windows_confirmed_on();`n        let mut preferred = None;`n        for l in (1..=self.lex.max_len.max(NEWWORD_MAX).min(max_cap)).rev() {"
Replace-LearningContract "        }`n        self.variant_move_for(&mut list, &mut rows, anchor_start);`n        // Fuzzy input" @'
            for word in self.windows_confirmed.candidates(key).filter(|_| confirmed_on && key.len() == l) {
                if preferred.is_none() { preferred = Some(word.to_string()); }
                if seen.insert(word.to_string()) { list.push((word.to_string(), l)); }
            }
        }
        self.variant_move_for(&mut list, &mut rows, anchor_start);
        let first = rows.len() + special_items;
        // The previous first item moves to second and stays ahead of promoted characters.
        let mut kept = 0;
        if let Some(word) = preferred {
            if let Some(index) = list[first..].iter().position(|item| item.0 == word) {
                list[first..=first + index].rotate_right(1);
                kept = usize::from(index > 0);
            }
        }
        self.promote_learned_characters(self.cand_span(anchor_start, 1).0, first + kept, &mut list);
        // Fuzzy input
'@.TrimEnd()
# The row after a picked prediction already leads with learned next words; the word just picked must not return to it.
Replace-LearningContract "                order_pred_by_model(&mut row, m);`n            }`n            row" "                order_pred_by_model(&mut row, m);`n            }`n            self.prefer_learned_prediction(&r.plan, &mut row, today);`n            row.truncate(PREDICT_MAX);`n            row"
$content += "`n" + (Get-Content "$root/platform/selection_learning_windows.rs" -Raw)
$content += "`n" + (Get-Content "$root/platform/confirmed_words_windows.rs" -Raw)
Set-Content $file $content -Encoding utf8NoBOM

# The journal hooks cover the upstream mutation sites, with exact counts so upgrades require review.
$learnFile = Join-Path $CorePath 'src/learn.rs'
$learnContent = (Get-Content $learnFile -Raw).Replace("`r`n","`n")
function Replace-JournalContract([string]$old, [string]$new, [int]$count = 1) {
    if ([regex]::Matches($script:learnContent, [regex]::Escape($old)).Count -ne $count) { throw "Upstream selection journal contract changed: $old" }
    $script:learnContent = $script:learnContent.Replace($old, $new)
}
Replace-JournalContract '    new_count: usize,' "    new_count: usize,`n    windows_undo: Option<Vec<WindowsLearningUndo>>,"
Replace-JournalContract "            new_count: 0,`n            gen: 0,`n        };" "            new_count: 0,`n            gen: 0,`n            windows_undo: None,`n        };"
Replace-JournalContract 'let r = &mut self.records[i];' "self.windows_remember(i);`n        let r = &mut self.records[i];" 3
Replace-JournalContract '                self.records.push(r.clone());' "                if let Some(undo) = &mut self.windows_undo { undo.push(WindowsLearningUndo::Appended); }`n                self.records.push(r.clone());"
Replace-JournalContract '            let last = self.records.len() - 1;' "            if let Some(undo) = &mut self.windows_undo { undo.push(WindowsLearningUndo::Removed(i, self.records[i].clone())); }`n            let last = self.records.len() - 1;"
Replace-JournalContract '        self.records.clear();' "        self.windows_undo = None;`n        self.records.clear();"
$learnContent += "`n" + (Get-Content "$root/platform/selection_journal_windows.rs" -Raw)
Set-Content $learnFile $learnContent -Encoding utf8NoBOM
