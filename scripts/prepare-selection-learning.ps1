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
Replace-LearningContract '    learner: Learner,' "    learner: Learner,`n    windows_selection_learning: bool,`n    windows_learning_prefix: Option<WindowsLearningPrefix>,`n    windows_partial_commit: bool,`n    windows_enter: WindowsEnter,"
Replace-LearningContract '            learner: Learner::default(),' "            learner: Learner::default(),`n            windows_selection_learning: false,`n            windows_learning_prefix: None,`n            windows_partial_commit: false,`n            windows_enter: WindowsEnter::None,"
Replace-LearningContract 'struct Fixed {' "#[derive(Clone)]`nstruct Fixed {`n    entered: bool,"
$fixedValue = 'Fixed { start'
if ([regex]::Matches($content, [regex]::Escape($fixedValue)).Count -ne 4) { throw 'Upstream Fixed constructors changed.' }
$content = $content.Replace($fixedValue, 'Fixed { entered: false, start')
Replace-LearningContract 'struct PathWord {' "#[derive(Clone)]`nstruct PathWord {"
Replace-LearningContract '    fn choose(&mut self, idx: usize) -> Result<(), EngineError> {' '    fn choose_without_selection_learning(&mut self, idx: usize) -> Result<(), EngineError> {'
Replace-LearningContract '    fn apply_pred(&mut self, mut p: Pred) -> Result<Output, EngineError> {' '    fn apply_pred_without_selection_learning(&mut self, mut p: Pred) -> Result<Output, EngineError> {'
Replace-LearningContract '        all.truncate(PREDICT_MAX);' "        self.prefer_learned_prediction(&r.plan, &mut all, today);`n        all.truncate(PREDICT_MAX);"
Replace-LearningContract '        let pre = self.learning.then(String::new);' @'
        let confirmed_only = self.learner.has_confirmed_candidate(&reading, &word)
            && !self.in_lexicon(&reading, &word);
        let pre = (self.learning && !confirmed_only).then(String::new);
'@.TrimEnd()
$scanGate = 'r.context != NEWWORD && !r.context.starts_with(EN_PREFIX)'
if ([regex]::Matches($content, [regex]::Escape($scanGate)).Count -ne 2) { throw 'Upstream prediction scan gate changed.' }
$content = $content.Replace($scanGate,'r.context != NEWWORD && r.context != crate::learn::ENTER_WORD && !r.context.starts_with(EN_PREFIX)')
Replace-LearningContract '    fn learn_commit(&mut self, display: &str) {' '    fn learn_commit_original(&mut self, display: &str, confirm_words: bool) {'
$earlyReturn = '        if !(new_on && self.learner.has_new_words()) && self.fixed.iter().all(|f| f.pre.is_none() && f.displaced_new.is_empty() && f.mixed.picked == 0) {'
Replace-LearningContract $earlyReturn $earlyReturn.Replace('new_on && self.learner.has_new_words()', 'new_on && (self.learner.has_new_words() || (confirm_words && self.fixed.iter().any(|f| f.entered)))')
Replace-LearningContract '    fn persist(&mut self, touched: &[Record]) {' "    fn persist(&mut self, touched: &[Record]) {`n        if self.learner.windows_preview_active() { return; }"
Replace-LearningContract '    pub fn key(&mut self, key: Key) -> Result<Output, EngineError> {' "    fn key_with_selection_learning(&mut self, key: Key) -> Result<Output, EngineError> {`n        if self.restore_windows_selection() { self.refresh()?; }"
Replace-LearningContract '    pub fn insert_windows_literal(&mut self, text: &str) -> Result<Output, EngineError> {' "    pub fn insert_windows_literal(&mut self, text: &str) -> Result<Output, EngineError> {`n        if self.restore_windows_selection() { self.refresh()?; }"
Replace-LearningContract '    fn clear_all(&mut self) {' "    fn clear_all(&mut self) {`n        self.restore_windows_selection();`n        self.windows_learning_prefix = None;"
Replace-LearningContract '    pub fn set_learning(&mut self, on: bool) {' "    pub fn set_learning(&mut self, on: bool) {`n        if !on { self.restore_windows_selection(); self.windows_learning_prefix = None; }"
Replace-LearningContract '    pub fn learning_clear(&mut self) -> Result<(), StoreError> {' "    pub fn learning_clear(&mut self) -> Result<(), StoreError> {`n        self.restore_windows_selection();`n        self.windows_learning_prefix = None;"
Replace-LearningContract '        let commit = if mode == ResetMode::Commit { digits + &self.shown().0 } else { String::new() };' "        if mode == ResetMode::Commit && self.windows_selection_learning { self.learn_commit(&self.display.clone()); }`n        let commit = if mode == ResetMode::Commit { digits + &self.shown().0 } else { String::new() };"
# Keep the submitted head's reading, chosen text and context until the remaining tail is committed.
Replace-LearningContract "        self.refresh()?;`n        let commit = self.take_commit();`n        self.left = left + &commit;" "        self.refresh()?;`n        let mut prefix = self.windows_learning_prefix.take();`n        let paused = self.paused;`n        if self.windows_selection_learning && self.learning && !paused {`n            if prefix.as_ref().is_some_and(|p| p.syls.len() + self.syls.len() > MAX_SYLLABLES) {`n                self.windows_learning_prefix = prefix.take();`n                self.learn_windows_composition(&self.display.clone(), false);`n                self.windows_learning_prefix = None;`n            } else {`n                prefix.get_or_insert_with(|| WindowsLearningPrefix { left: context_key(&left), ..Default::default() }).append(self, &self.display);`n            }`n        }`n        self.windows_partial_commit = true;`n        let commit = self.take_commit();`n        self.windows_partial_commit = false;`n        self.left = left + &commit;"
Replace-LearningContract "        self.cursor = cursor;`n        self.refresh()?;`n        Ok(commit)" "        self.cursor = cursor;`n        self.paused = paused;`n        self.windows_learning_prefix = prefix;`n        self.refresh()?;`n        self.preview_windows_selection();`n        Ok(commit)"
Replace-LearningContract '        self.fixed.push(Fixed { entered: false, start, end, word, pre, key, pick_keys, zh,' @'
        let entered = self.windows_enter == WindowsEnter::Pick && self.learning
            && (idx >= c.rows.len() || end - start >= NEWWORD_MIN) && !c.alt.contains_key(&idx);
        self.fixed.push(Fixed { entered, start, end, word, pre, key, pick_keys, zh,
'@.TrimEnd()
Replace-LearningContract '        let (m, end) = (reading.len(), self.cursor);' @'
        let (m, end) = (reading.len(), self.cursor);
        let entered = self.windows_enter == WindowsEnter::Pick && self.learning
            && m >= NEWWORD_MIN && reading == self.syls[start..end];
'@.TrimEnd()
Replace-LearningContract '        self.fixed.push(Fixed { entered: false, start, end: start + m, word, pre, key,' '        self.fixed.push(Fixed { entered, start, end: start + m, word, pre, key,'
Replace-LearningContract '                    || learner.new_word_day(r, &f.word).is_some()' "                    || learner.new_word_day(r, &f.word).is_some()`n                    || learner.has_confirmed_candidate(r, &f.word)"
$scoreFixed = @'
        let mut lp_fixed = Vec::with_capacity(self.fixed.len());
        let mut delta_fixed = Vec::with_capacity(self.fixed.len());
        for f in &self.fixed {
'@.TrimEnd()
Replace-LearningContract $scoreFixed @'
        // Exact recalled choices participate in this decode. The user's actual picks stay in self.fixed.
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
$decodeGaps = @'
        for gap in 0..=self.fixed.len() {
            let from = if gap == 0 { 0 } else { self.fixed[gap - 1].end };
            let right = self.fixed.get(gap);
'@.TrimEnd()
Replace-LearningContract $decodeGaps @'
        for gap in 0..=fixed.len() {
            let from = if gap == 0 { 0 } else { fixed[gap - 1].end };
            let right = fixed.get(gap);
'@.TrimEnd()
Replace-LearningContract 'let prev = match gap.checked_sub(1).map(|g| &self.fixed[g]) {' 'let prev = match gap.checked_sub(1).map(|g| &fixed[g]) {'
$fixedScore = '                // A fixed new word scores S(w) of its record, below ACTIVE too (docs/spec/learning.md §8.4).'
Replace-LearningContract "`n            } else {`n$fixedScore" "`n            } else if self.learner.has_confirmed_candidate(r, &f.word) {`n                (NEWWORD_SHADOW, 0.0)`n            } else {`n$fixedScore"
$windowTail = "        }`n        self.variant_move(&mut list, &mut rows, false);`n        // Fuzzy input"
Replace-LearningContract '        for l in (1..=self.lex.max_len.max(NEWWORD_MAX).min(self.avail())).rev() {' "        let special_items = list.len() - rows.len();`n        let mut preferred = None;`n        for l in (1..=self.lex.max_len.max(NEWWORD_MAX).min(self.avail())).rev() {"
Replace-LearningContract $windowTail (@'
            for word in self.learner.confirmed_candidates(key) {
                if preferred.is_none() { preferred = Some(word.to_string()); }
                if seen.insert(word.to_string()) {
                    list.push((word.to_string(), l));
                }
            }
        }
        self.variant_move(&mut list, &mut rows, false);
        let first = rows.len() + special_items;
        if let Some(word) = preferred {
            if let Some(index) = list[first..].iter().position(|item| item.0 == word) {
                list[first..=first + index].rotate_right(1);
            }
        }
        self.promote_learned_characters(a.saturating_sub(1), first, &mut list);
        // Fuzzy input
'@.TrimEnd())
$forget = "                f.pre = None;`n            }`n        }`n        self.learner.forget(reading, word);"
Replace-LearningContract $forget ("                f.entered = false;`n" + $forget)
Replace-LearningContract "            f.pre = None;`n            f.displaced_new.clear();" "            f.entered = false;`n            f.pre = None;`n            f.displaced_new.clear();"
Replace-LearningContract "                f.pre = None;`n                f.displaced_new.clear();" "                f.entered = false;`n                f.pre = None;`n                f.displaced_new.clear();"
$counts = @'
            for (reading, word) in &uses {
                touched.extend(self.learner.use_new(reading, word, today));
            }
'@.TrimEnd()
Replace-LearningContract $counts ($counts + "`n" + @'
            if new_on && confirm_words {
                self.confirm_enter_words(display, &mut touched, today);
            }
'@.TrimEnd())
$content += "`n" + (Get-Content "$root/platform/selection_learning_windows.rs" -Raw)
Set-Content $file $content -Encoding utf8NoBOM

# The journal hooks cover the upstream mutation sites, with exact counts so upgrades require review.
$learnFile = Join-Path $CorePath 'src/learn.rs'
$learnContent = (Get-Content $learnFile -Raw).Replace("`r`n","`n")
function Replace-JournalContract([string]$old, [string]$new, [int]$count = 1) {
    if ([regex]::Matches($script:learnContent, [regex]::Escape($old)).Count -ne $count) { throw "Upstream selection journal contract changed: $old" }
    $script:learnContent = $script:learnContent.Replace($old, $new)
}
Replace-JournalContract '    new_count: usize,' "    new_count: usize,`n    windows_undo: Option<Vec<WindowsLearningUndo>>,"
Replace-JournalContract 'Learner { records, index: Default::default(), new_count: 0 }' 'Learner { records, index: Default::default(), new_count: 0, windows_undo: None }'
Replace-JournalContract 'let r = &mut self.records[i];' "self.windows_remember(i);`n        let r = &mut self.records[i];" 3
Replace-JournalContract '                self.records.push(r.clone());' "                if let Some(undo) = &mut self.windows_undo { undo.push(WindowsLearningUndo::Appended); }`n                self.records.push(r.clone());"
Replace-JournalContract '            let last = self.records.len() - 1;' "            if let Some(undo) = &mut self.windows_undo { undo.push(WindowsLearningUndo::Removed(i, self.records[i].clone())); }`n            let last = self.records.len() - 1;"
Replace-JournalContract '        self.records.clear();' "        self.windows_undo = None;`n        self.records.clear();"
Replace-JournalContract '.map(|ix| ix.iter().map(|&i| self.records[i].word.as_str()).collect())' '.map(|ix| ix.iter().map(|&i| &self.records[i]).filter(|r| r.context != ENTER_WORD).map(|r| r.word.as_str()).collect())'
$prune = '        let (mut new, mut old): (Vec<usize>, Vec<usize>) = live.into_iter().partition(|&i| self.records[i].context == NEWWORD);'
Replace-JournalContract $prune (@'
        let (mut confirmed, live): (Vec<_>, Vec<_>) = live.into_iter().partition(|&i| self.records[i].context == ENTER_WORD);
        drop.extend_from_slice(over_cap(&mut confirmed, NEWWORD_CAP, &w));
'@.TrimEnd() + "`n" + $prune)
$learnContent += "`n" + (Get-Content "$root/platform/selection_journal_windows.rs" -Raw)
Set-Content $learnFile $learnContent -Encoding utf8NoBOM
