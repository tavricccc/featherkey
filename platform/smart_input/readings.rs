impl Engine {
    pub fn insert_literal_space(&mut self) -> Result<Output, EngineError> {
        self.last_short = None;
        self.last_auto = None;
        let mut flushed = if self.drun.is_some() {
            self.digit_flush()?.0
        } else {
            String::new()
        };
        if !self.run.is_empty() {
            flushed.push_str(&self.end_run()?);
        }
        let raw = std::mem::take(&mut self.mixed_raw);
        self.mixed_latin = false;
        self.mixed_explicit_english = false;
        self.mixed_shifted_end = 0;
        let prefix = self.mixed_text(&raw)?.commit;
        let mut out = self.mixed_text(" ")?;
        out.commit = flushed + &prefix + &out.commit;
        Ok(out)
    }
    pub fn is_mixed_pending(&self) -> bool {
        self.drun.is_some()
            || self.mixed_latin
            || !self.mixed_raw.is_empty()
            || (self.windows_shifted_boundaries && self.shifted_run_reading(0).is_some())
    }
    pub fn set_mixed_input(&mut self, mixed: bool) {
        self.mixed_input = mixed && !self.abbr;
    }
    pub fn set_mixed_tolerance(&mut self, enabled: bool) {
        self.mixed_tolerance = enabled;
    }
    pub fn set_mixed_english_writing(&mut self, enabled: bool) {
        self.mixed_english_writing = enabled;
    }

    fn mixed_english_writing(&self, raw: &str) -> String {
        if self.mixed_input && self.mixed_english_writing && !self.ascii {
            self.english_writing(raw)
        } else {
            raw.to_string()
        }
    }

    fn windows_english_word(&self, lower: &str) -> bool {
        english_word(lower)
            || ((self.english || (self.mixed_input && self.mixed_english_writing))
                && self.official_writing(lower).is_some())
    }

    fn has_mixed_han_entry(&self, reading: &str, tone: usize) -> bool {
        let mut syllable = reading.to_string();
        syllable.push_str(TONE_MARKS[tone]);
        let has_han = |s: &str| {
            self.lex
                .entries(&[s.to_string()])
                .iter()
                .any(|(word, _)| !windows_reading_text(word))
        };
        has_han(&syllable)
            || self
                .tone3_accepts(&syllable)
                .is_some_and(|third| has_han(&third))
            || self.one_sym_accepts(&syllable, tone)
    }

    fn shifted_reading(&self, tail: &str, tone: usize, reorder: bool) -> Option<String> {
        if !(1..=3).contains(&tail.len())
            || tail.len() == 1 && tail.as_bytes()[0].is_ascii_uppercase()
        {
            return None;
        }
        let reading = self.mixed_reading_order(tail, !reorder)?;
        if tail.bytes().all(|ch| ch.is_ascii_digit()) && !(tone != 0 && reading == "ㄓ") {
            return None;
        }
        self.has_mixed_han_entry(&reading, tone).then_some(reading)
    }

    fn shifted_run_reading(&self, tone: usize) -> Option<(usize, String)> {
        let start = self
            .run_shifted
            .iter()
            .take(self.run.len())
            .rposition(|&shifted| shifted)?
            + 1;
        let reading = self.shifted_reading(
            &self.run[start..],
            tone,
            self.english_reversal_guard || self.mixed_input,
        )?;
        (!self.windows_english_word(&self.run.to_ascii_lowercase()))
            .then(|| (start, format!("{reading}{}", TONE_MARKS[tone])))
    }

    fn windows_early_reading(&self, body: &str, tone: usize, last: char) -> Option<String> {
        let (column, _) = self.layout.symbol_of(last)?;
        if column == 2
            && last.is_ascii_alphabetic()
            && body.bytes().all(|ch| ch.is_ascii_alphabetic())
        {
            return None;
        }
        let before = self.mixed_reading_order(body, false)?;
        if self.has_mixed_han_entry(&before, tone) {
            return None;
        }
        let reading = self.mixed_reading_order(&format!("{body}{last}"), false)?;
        self.has_mixed_han_entry(&reading, tone).then_some(reading)
    }

    fn replay_mixed_reading(&mut self, reading: &str, key: Key) -> Result<Output, EngineError> {
        self.drun = None;
        self.clear_pend();
        self.clear_pred();
        self.cands = None;
        for (i, symbol) in reading.chars().enumerate() {
            let ch = self
                .layout
                .key_of_symbol(symbol)
                .expect("reading symbol belongs to active layout");
            let (col, sym) = self
                .layout
                .symbol_of(ch)
                .expect("layout key maps back to symbol");
            if i == 0 {
                self.start_syllable(ch, col, sym);
            } else {
                self.shadow_push(ch, col);
                self.pend[col] = Some(sym);
                self.pred_dirty = true;
            }
        }
        self.key_original(key)
    }

    // Conservative first stage: one adjacent repeated key, a complete syllable,
    // an explicit tone, and one unambiguous dictionary reading. Never touch host text.
    fn corrected_mixed_keys(&self, raw: &str, tone: usize) -> Option<String> {
        if !self.mixed_tolerance
            || !(2..=4).contains(&raw.len())
            || !raw.is_ascii()
            || raw.chars().any(|c| c.is_ascii_uppercase())
            || self.windows_english_word(raw)
        {
            return None;
        }
        let mut choices = std::collections::BTreeSet::new();
        for index in 1..raw.len() {
            if raw.as_bytes()[index] != raw.as_bytes()[index - 1] {
                continue;
            }
            let keys = format!("{}{}", &raw[..index], &raw[index + 1..]);
            if let Some(reading) = self.mixed_reading_order(&keys, false) {
                if self.has_mixed_han_entry(&reading, tone) {
                    choices.insert(reading);
                }
            }
        }
        if choices.len() == 1 {
            choices.into_iter().next()
        } else {
            None
        }
    }
    /// Upstream English (zhen-revert/zhen-reapply), the other mixing mode beside raw-key mixing (the profile turns on
    /// one of them): the three revert triggers and the reversal guard are upstream's switches.
    pub fn set_upstream_english(
        &mut self,
        on: bool,
        overwrite: bool,
        key_order: bool,
        guard: bool,
    ) -> Result<(), EngineError> {
        // Upstream's English composer supports Standard and Double Pinyin; Eten keeps Windows mixed input.
        let on = on && matches!(self.layout, Layout::Standard | Layout::Flypy);
        self.set_english(on)?;
        self.set_english_overwrite(overwrite)?;
        self.set_english_key_order(key_order)?;
        self.set_english_reversal_guard(guard)?;
        Ok(())
    }
    fn upstream_english_busy(&self) -> bool {
        // Double Pinyin keeps its Shift+letter run in `flypy.en_run`.
        !self.run.is_empty()
            || !self.flypy.en_run.is_empty()
            || self
                .cands
                .as_ref()
                .is_some_and(|c| c.short.is_some() || c.zh.is_some())
    }
    /// One number-row key still shown as itself. Down turns it into a candidate list; the key alone does not.
    /// A letter key keeps upstream's Down, which turns it into Zhuyin.
    fn lone_mixed_number_key(&self) -> Option<char> {
        if !self.mixed_input || self.mixed_latin || self.mixed_raw.chars().count() != 1 {
            return None;
        }
        let key = self.mixed_raw.chars().next()?;
        (key.is_ascii_digit()
            && (self.layout.symbol_of(key).is_some() || self.layout.key_tone_mark(key).is_some()))
        .then_some(key)
    }
    pub fn is_mixed_hint(&self) -> bool {
        self.mixed_input && !self.mixed_latin && !self.mixed_raw.is_empty() && !self.pending().is_empty()
            // Keep raw-key hints until a confirmed prediction can extend a completed syllable.
            && !self.pred.first().is_some_and(|p| p.start < self.syls.len()
                && self.windows_confirmed.has(&p.reading, &p.word))
    }
    pub(crate) fn mixed_order_active(&self) -> bool {
        self.mixed_input
            || (self.windows_shifted_boundaries && self.english && self.english_reversal_guard)
    }

    // Each column (initial, medial, final) appears at most once. A run starting with an
    // English letter must also follow initial -> medial -> final, so an English word does
    // not win over typed text; one starting with a digit or symbol (e.g. 0d4 = ㄎㄢˋ) is not
    // English and may be typed in any order. An explicit tone also confirms
    // full reordered alphabetic syllables in finish_latin.
    fn mixed_reading(&self, raw: &str) -> Option<String> {
        let ordered = raw.chars().next().is_some_and(|c| c.is_ascii_alphabetic());
        self.mixed_reading_order(raw, ordered)
    }

    fn mixed_reading_order(&self, raw: &str, ordered: bool) -> Option<String> {
        let mut last = None;
        let mut columns: [Option<char>; 3] = [None; 3];
        for ch in raw.chars() {
            let (column, symbol) = self.layout.symbol_of(ch.to_ascii_lowercase())?;
            if columns[column].is_some()
                || ordered && last.is_some_and(|previous| previous >= column)
            {
                return None;
            }
            last = Some(column);
            columns[column] = Some(symbol);
        }
        let reading: String = columns.iter().flatten().collect();
        (!reading.is_empty()).then_some(reading)
    }

    fn mixed_text(&mut self, text: &str) -> Result<Output, EngineError> {
        let written = self.mixed_english_writing(text);
        self.clear_pend();
        self.clear_pred();
        self.cands = None;
        let mut out = self.handled()?;
        let mut committed = String::new();
        for ch in written.chars() {
            out = self.insert_token(format!("{PUNCT_PREFIX}{ch}"), Some(ch.to_string()), None)?;
            committed.push_str(&out.commit);
        }
        out.commit = committed;
        Ok(out)
    }
}
