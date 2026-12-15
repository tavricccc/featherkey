impl Engine {
    pub fn windows_shift_mode(&mut self, to_english: bool) -> Result<Output, EngineError> {
        if !to_english && self.windows_shift_ascii {
            self.windows_shift_ascii = false;
            return self.set_ascii(false);
        }
        if to_english && !self.english && !self.mixed_input && !self.zhuyin_only {
            self.windows_raw.clear();
            if self.ascii_on() {
                let out = self.set_ascii(true)?;
                // No active text means the host can type English directly.
                self.windows_shift_ascii = !out.preedit.is_empty();
                self.ascii = self.windows_shift_ascii;
                return Ok(out);
            }
            // CommitFinished from upstream #122, using the Windows reset path.
            self.clear_pend();
        }
        Ok(self.reset(ResetMode::Commit))
    }

    /// The digit of a run that is one buffered key still shown as an unfinished reading (Windows option, upstream shows the reading).
    fn lone_digit(&self) -> Option<char> {
        let run = self.drun.as_ref()?;
        (self.lone_digit_literal
            && run.emitted.is_empty()
            && run.m == 0
            && run.buf.len() == 1
            && run.buf[0].is_ascii_digit())
        .then(|| run.buf[0])
    }

    fn sync_run_shifted(&mut self) {
        let len = self.run.chars().count();
        if len == 0 {
            self.run_shifted.clear();
        } else if self.run_shifted.len() > len {
            self.run_shifted.truncate(len);
        } else if self.run_shifted.len() < len {
            self.run_shifted.resize(len, false);
        }
    }

    fn windows_keep_run_writing(&self) -> bool {
        !self.english
            && !(self.mixed_input && self.mixed_english_writing)
            && self.windows_shifted_boundaries
            && !self.run_rev
            && self
                .run
                .bytes()
                .zip(&self.run_shifted)
                .find(|(_, shifted)| **shifted)
                .is_some_and(|(letter, _)| letter.is_ascii_uppercase())
    }

    fn windows_run_tone(&mut self, c: char, tone: usize) -> Result<Output, EngineError> {
        let chars: Vec<char> = self.run.chars().collect();
        let explicit = self.shifted_run_reading(tone);
        if c == ' ' && explicit.is_none() {
            let commit = self.end_run()?;
            return Ok(self.view(true, commit));
        }
        let mut tail: Vec<(usize, char)> = Vec::new();
        let mut above = 3;
        for (i, ch) in chars.iter().enumerate().rev() {
            if self.run_shifted[i] {
                break;
            }
            match Layout::Standard.symbol_of(ch.to_ascii_lowercase()) {
                Some((col, sym)) if col < above && tail.len() < 3 => {
                    tail.push((col, sym));
                    above = col;
                }
                _ => break,
            }
        }
        let syl: String = tail
            .iter()
            .rev()
            .map(|&(_, sym)| sym)
            .chain(TONE_MARKS[tone].chars())
            .collect();
        let split = explicit.or_else(|| {
            (tail.len() >= 2 && !self.lex.entries(std::slice::from_ref(&syl)).is_empty())
                .then_some((chars.len() - tail.len(), syl))
        });
        if let Some((split_at, syl)) = split {
            let head: String = chars[..split_at].iter().collect();
            let raw_tail: String = chars[split_at..].iter().collect();
            let verbatim = std::mem::take(&mut self.run_ascii) || self.windows_keep_run_writing();
            self.run.clear();
            self.run_shifted.clear();
            self.run_rev = false;
            self.revert_point = None;
            self.split = true;
            let mut commit = if head.is_empty() {
                String::new()
            } else {
                let writing = if verbatim || (self.mixed_input && !self.mixed_english_writing) {
                    head.clone()
                } else {
                    self.english_writing(&head)
                };
                self.put_english(format!("{PUNCT_PREFIX}{head}"), writing, None)?
            };
            self.pred_dirty = true;
            commit.push_str(&self.insert_token(syl, None, None)?.commit);
            if self.mixed_input && raw_tail.chars().any(|ch| ch.is_ascii_uppercase()) {
                if let Some(index) = self.cursor.checked_sub(1).filter(|&i| i < self.syls.len()) {
                    self.typed_literals.insert(index, format!("{raw_tail}{c}"));
                }
            }
            return Ok(self.view(true, commit));
        }
        if self.mixed_input && chars.len() >= 2 {
            let unshifted_start = self
                .run_shifted
                .iter()
                .rposition(|&shifted| shifted)
                .map_or(0, |idx| idx + 1);
            let min_split = chars.len().saturating_sub(3).max(unshifted_start);
            let max_split = chars.len() - 2;
            for split_at in min_split..=max_split {
                let head: String = chars[..split_at].iter().collect();
                if split_at > 0
                    && split_at != unshifted_start
                    && !self.windows_english_word(&head.to_ascii_lowercase())
                {
                    continue;
                }
                let raw_tail: String = chars[split_at..].iter().collect();
                if let Some(reading) = self
                    .mixed_reading_order(&raw_tail, false)
                    .filter(|r| self.has_mixed_han_entry(r, tone))
                {
                    let full_syl = format!("{reading}{}", TONE_MARKS[tone]);
                    let verbatim =
                        std::mem::take(&mut self.run_ascii) || self.windows_keep_run_writing();
                    self.run.clear();
                    self.run_shifted.clear();
                    self.run_rev = false;
                    self.revert_point = None;
                    self.split = true;
                    let mut commit = if head.is_empty() {
                        String::new()
                    } else {
                        let writing =
                            if verbatim || (self.mixed_input && !self.mixed_english_writing) {
                                head.clone()
                            } else {
                                self.english_writing(&head)
                            };
                        self.put_english(format!("{PUNCT_PREFIX}{head}"), writing, None)?
                    };
                    self.pred_dirty = true;
                    commit.push_str(&self.insert_token(full_syl, None, None)?.commit);
                    if let Some(index) = self.cursor.checked_sub(1).filter(|&i| i < self.syls.len())
                    {
                        self.typed_literals.insert(index, format!("{raw_tail}{c}"));
                    }
                    return Ok(self.view(true, commit));
                }
            }
        }
        let was_max = self.run.len() == ENGLISH_RUN_MAX;
        let commit = self.run_push(c)?;
        if was_max {
            self.run_shifted.clear();
        }
        self.run_shifted.push(false);
        Ok(self.view(true, commit))
    }
}
