// English completions for raw-key mixing. Keys that can still be Zhuyin keep the reading hint and the Chinese
// row; completions only follow a run that raw-key mixing already shows as English.
impl Engine {
    /// The row under an open raw English run. Upstream's index supplies the words, most frequent first.
    fn mixed_completion_row(&mut self) -> Vec<Pred> {
        let typed = self.mixed_raw.clone();
        let letters = (1..=ENGLISH_RUN_MAX).contains(&typed.len())
            && typed.bytes().all(|ch| ch.is_ascii_alphabetic());
        // Like upstream's rows, this one exists only at the end: choosing an item moves the cursor there.
        if !letters
            || !self.predict_on
            || self.zhuyin_only
            || self.ascii
            || self.cands.is_some()
            || self.cursor != self.syls.len()
        {
            return Vec::new();
        }
        // Lower case asks for words alone; upper case would add upstream's words of letters and Han characters.
        let lower = typed.to_ascii_lowercase();
        let mut row = self.run_row_for(&lower, &typed, self.cursor);
        let upper = typed.len() >= 2 && typed.bytes().take(2).all(|ch| ch.is_ascii_uppercase());
        for item in &mut row {
            let rest = item.word[typed.len()..].to_ascii_lowercase();
            let word = if upper {
                format!("{typed}{}", rest.to_ascii_uppercase())
            } else {
                format!("{typed}{rest}")
            };
            item.word = self.mixed_english_writing(&word);
        }
        row
    }

    /// Keys of the completion row; `None` leaves the key to the run itself, after leaving an entered row.
    fn mixed_completion_key(&mut self, key: Key) -> Result<Option<Output>, EngineError> {
        if self.pred.is_empty() {
            return Ok(None);
        }
        if self.pred_sel.is_none() {
            if key.kind == KeyKind::Tab && key.modifiers == 0 {
                self.pred_sel = Some(0);
                return self.handled().map(Some);
            }
            return Ok(None);
        }
        let row_key = match key.kind {
            KeyKind::Left | KeyKind::Right | KeyKind::Tab | KeyKind::Esc | KeyKind::Enter => true,
            KeyKind::Up | KeyKind::Down => self.cand_vertical,
            KeyKind::Char | KeyKind::Keypad => key.modifiers == 0 && ('1'..='9').contains(&key.ch),
            _ => false,
        };
        if row_key {
            return self.key_original(key).map(Some);
        }
        self.pred_sel = None;
        Ok(None)
    }

    /// The chosen word replaces the typed letters and stays open. Counting it as Shift-typed English keeps a tone
    /// key or Space from reading its last letters as Zhuyin.
    fn choose_mixed_completion(&mut self, word: String) -> Result<Output, EngineError> {
        self.clear_pred();
        self.mixed_shifted_end = word.len();
        self.mixed_explicit_english = true;
        self.mixed_raw = word;
        self.handled()
    }
}
