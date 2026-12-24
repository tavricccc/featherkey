impl Engine {
    fn mixed_key(&mut self, key: Key) -> Result<Output, EngineError> {
        if self.mixed_latin {
            if key.modifiers & !MOD_SHIFT != 0 {
                return self.passthrough(String::new());
            }
            if let Some(out) = self.mixed_completion_key(key)? {
                return Ok(out);
            }
            self.clear_pred();
            if key.kind == KeyKind::Char
                && key.modifiers == 0
                && key.ch.is_ascii_digit()
                && self
                    .mixed_raw
                    .as_bytes()
                    .first()
                    .is_some_and(u8::is_ascii_digit)
                && self.mixed_raw.contains('.')
                && self
                    .mixed_raw
                    .bytes()
                    .all(|ch| ch.is_ascii_digit() || ch == b'.')
            {
                // A closing tone may complete real Zhuyin (2.3 = ㄉㄡˇ).
                // Otherwise retain the decimal, including a leading tone key in 3.14.
                if let Some(reading) = self
                    .layout
                    .tone_of(key.ch)
                    .filter(|_| !self.mixed_explicit_english)
                    .and_then(|tone| {
                        self.mixed_reading_order(&self.mixed_raw, false)
                            .filter(|reading| {
                                let syllable = format!("{reading}{}", TONE_MARKS[tone]);
                                self.lex
                                    .entries(&[syllable])
                                    .iter()
                                    .any(|(word, _)| !windows_reading_text(word))
                            })
                    })
                {
                    let mut typed = std::mem::take(&mut self.mixed_raw);
                    typed.push(key.ch);
                    self.mixed_latin = false;
                    let out = self.replay_mixed_reading(&reading, key)?;
                    if let Some(index) = self.cursor.checked_sub(1).filter(|&i| i < self.syls.len())
                    {
                        self.typed_literals.insert(index, typed);
                    }
                    return Ok(out);
                }
                self.mixed_raw.push(key.ch);
                return self.handled();
            }
            if key.kind == KeyKind::Char
                && key.modifiers == 0
                && !key.ch.is_ascii_alphabetic()
                && !self.mixed_explicit_english
                && (2..=3).contains(&self.mixed_raw.len())
            {
                let (body, ending) = self.mixed_raw.split_at(self.mixed_raw.len() - 1);
                let tone_key = ending.as_bytes()[0] as char;
                if let Some(reading) = self
                    .layout
                    .tone_of(tone_key)
                    .and_then(|tone| self.windows_early_reading(body, tone, key.ch))
                {
                    let mut typed = std::mem::take(&mut self.mixed_raw);
                    typed.push(key.ch);
                    self.mixed_latin = false;
                    let out = self.replay_mixed_reading(&reading, Key::ch(tone_key, 0))?;
                    if let Some(index) = self.cursor.checked_sub(1).filter(|&i| i < self.syls.len())
                    {
                        self.typed_literals.insert(index, typed);
                    }
                    return Ok(out);
                }
            }
            if key.kind == KeyKind::Char && key.ch.is_ascii_alphabetic() {
                self.mixed_raw.push(self.latin_character(key));
                if key.modifiers == MOD_SHIFT {
                    self.mixed_explicit_english = true;
                    self.mixed_shifted_end = self.mixed_raw.len();
                }
                return self.handled();
            }
            if key.kind == KeyKind::Char
                && key.modifiers == 0
                && self.layout.symbol_of(key.ch).is_some()
            {
                let next = format!("{}{}", self.mixed_raw, key.ch);
                // Zhuyin also uses digits and punctuation (e.g. 5j/ = ㄓㄨㄥ, u0r = ㄐㄧㄢ).
                // Retain a possible whole or trailing reading until its tone arrives.
                if (0..next.len())
                    .any(|split| self.mixed_reading_order(&next[split..], false).is_some())
                {
                    self.mixed_raw = next;
                    return self.handled();
                }
            }
            match key.kind {
                KeyKind::Backspace => {
                    self.mixed_raw.pop();
                    self.mixed_shifted_end = self.mixed_shifted_end.min(self.mixed_raw.len());
                    if self.mixed_raw.is_empty() {
                        self.mixed_latin = false;
                        self.mixed_explicit_english = false;
                    }
                    return self.handled();
                }
                KeyKind::Esc => {
                    self.mixed_raw.clear();
                    self.mixed_latin = false;
                    self.mixed_explicit_english = false;
                    self.mixed_shifted_end = 0;
                    return self.handled();
                }
                KeyKind::Down | KeyKind::Tab => {
                    let raw = std::mem::take(&mut self.mixed_raw);
                    self.mixed_latin = false;
                    self.mixed_explicit_english = false;
                    self.mixed_shifted_end = 0;
                    for ch in raw.chars() {
                        self.key_original(Key::ch(ch.to_ascii_lowercase(), 0))?;
                    }
                    return self.key_original(Key::new(KeyKind::Down));
                }
                _ => return self.finish_latin(key),
            }
        }
        if self.mixed_input
            && key.kind == KeyKind::Char
            && key.modifiers == MOD_SHIFT
            && key.ch.is_ascii_alphabetic()
            && (self.pending().is_empty() || !self.mixed_raw.is_empty())
            && self.cands.is_none()
        {
            self.mixed_raw.push(self.latin_character(key));
            self.mixed_latin = true;
            self.mixed_explicit_english = true;
            self.mixed_shifted_end = self.mixed_raw.len();
            self.clear_pend();
            self.clear_pred();
            return self.handled();
        }
        if self.mixed_input && !self.mixed_raw.is_empty() && key.modifiers == 0 {
            match key.kind {
                KeyKind::Enter => {
                    let raw = std::mem::take(&mut self.mixed_raw);
                    self.mixed_shifted_end = 0;
                    let prefix = self.mixed_text(&raw)?.commit;
                    let mut out = self.key_original(key)?;
                    out.commit = prefix + &out.commit;
                    return Ok(out);
                }
                KeyKind::Backspace => {
                    self.mixed_raw.pop();
                    self.mixed_shifted_end = self.mixed_shifted_end.min(self.mixed_raw.len());
                    self.clear_pend();
                    self.clear_pred();
                    for ch in self.mixed_raw.clone().chars() {
                        self.key_original(Key::ch(ch.to_ascii_lowercase(), 0))?;
                    }
                    return self.handled();
                }
                KeyKind::Down | KeyKind::Tab => {
                    if key.kind == KeyKind::Down {
                        if let Some(keycap) = self.lone_mixed_number_key() {
                            // The key stays in the composition. Down is what opens its digit,
                            // Zhuyin or tone, and Shift symbol.
                            self.mixed_raw.clear();
                            self.mixed_shifted_end = 0;
                            self.clear_pend();
                            self.clear_pred();
                            self.insert_windows_literal(&keycap.to_string())?;
                            return self.key_original(Key::new(KeyKind::Down));
                        }
                    }
                    self.mixed_raw.clear();
                    self.mixed_shifted_end = 0;
                    return self.key_original(key);
                }
                KeyKind::Left | KeyKind::Right | KeyKind::Home | KeyKind::End
                    if self.mixed_raw.bytes().all(|ch| ch.is_ascii_digit()) =>
                {
                    // The view shows raw digits over an unfinished reading. Make those
                    // digits editable before handing navigation back to the core.
                    let prefix = self.insert_windows_literal("")?.commit;
                    let mut out = self.key_original(key)?;
                    out.commit = prefix + &out.commit;
                    return Ok(out);
                }
                _ => {}
            }
        }
        let tracking = self.mixed_input
            && self.cands.is_none()
            && self.pred_sel.is_none()
            && key.kind == KeyKind::Char
            && key.modifiers == 0
            && self.layout.symbol_of(key.ch).is_some();
        if tracking {
            if self.pend.iter().all(Option::is_none) {
                self.mixed_raw.clear();
                self.mixed_shifted_end = 0;
            }
            self.mixed_raw.push(self.latin_character(key));
            if self.mixed_reading(&self.mixed_raw).is_none() {
                self.clear_pend();
                self.clear_pred();
                self.mixed_latin = true;
                return self.handled();
            }
        } else if key.kind == KeyKind::Backspace {
            self.mixed_raw.pop();
            self.mixed_shifted_end = self.mixed_shifted_end.min(self.mixed_raw.len());
        } else {
            let previous = std::mem::take(&mut self.mixed_raw);
            self.mixed_shifted_end = 0;
            // Incomplete readings such as 1 (ㄅ) and r (ㄐ) cannot take a tone.
            // Keep the entire literal run and digit instead of losing the tone key.
            if !previous.is_empty()
                && key.kind == KeyKind::Char
                && key.modifiers == 0
                && key.ch.is_ascii_digit()
            {
                if let Some(tone) = self.layout.tone_of(key.ch) {
                    let complete =
                        self.mixed_reading_order(&previous, false)
                            .is_some_and(|mut reading| {
                                reading.push_str(TONE_MARKS[tone]);
                                !self.lex.entries(&[reading.clone()]).is_empty()
                                    || (!previous.bytes().all(|c| c.is_ascii_digit())
                                        && (self.tone3_accepts(&reading).is_some()
                                            || self.one_sym_accepts(&reading, tone)))
                            });
                    if !complete {
                        self.clear_pend();
                        self.clear_pred();
                        self.mixed_raw = previous;
                        self.mixed_raw.push(key.ch);
                        self.mixed_latin = true;
                        return self.handled();
                    }
                }
            }
            let out = self.key_original(key)?;
            if !previous.is_empty()
                && !self.pending().is_empty()
                && (key.kind == KeyKind::Space
                    || (key.kind == KeyKind::Char && self.layout.tone_of(key.ch).is_some()))
            {
                self.mixed_raw = previous;
                return Ok(self.view(out.handled, out.commit));
            }
            return Ok(out);
        }
        let prev_guard = self.english_reversal_guard;
        if tracking {
            self.english_reversal_guard = true;
        }
        let res = self.key_original(key);
        self.english_reversal_guard = prev_guard;
        res
    }
}
