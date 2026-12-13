impl Engine {
    fn finish_latin(&mut self, key: Key) -> Result<Output, EngineError> {
        let raw = std::mem::take(&mut self.mixed_raw);
        let explicit_english = std::mem::take(&mut self.mixed_explicit_english);
        let shifted_end = std::mem::take(&mut self.mixed_shifted_end).min(raw.len());
        self.mixed_latin = false;
        if key.kind == KeyKind::Enter && key.modifiers == 0 && !explicit_english {
            if let [body, ending, last] = raw.as_bytes() {
                let tone_key = *ending as char;
                if let Some(reading) = self.layout.tone_of(tone_key).and_then(|tone| {
                    self.windows_early_reading(&(*body as char).to_string(), tone, *last as char)
                }) {
                    let prefix = self
                        .replay_mixed_reading(&reading, Key::ch(tone_key, 0))?
                        .commit;
                    let mut out = self.key_original(key)?;
                    out.commit.insert_str(0, &prefix);
                    return Ok(out);
                }
            }
        }
        // Once a run is literal digits, later tone-number keys remain digits.
        if !raw.is_empty()
            && raw.bytes().all(|c| c.is_ascii_digit())
            && key.kind == KeyKind::Char
            && key.modifiers == 0
            && key.ch.is_ascii_digit()
        {
            self.mixed_raw = raw;
            self.mixed_raw.push(key.ch);
            self.mixed_latin = true;
            self.mixed_explicit_english = explicit_english;
            self.mixed_shifted_end = shifted_end;
            return self.handled();
        }
        // Keep every literal prefix, including names absent from the English
        // list. Only the valid trailing syllable is allowed to become Chinese.
        let tone = if key.kind == KeyKind::Space {
            Some(0)
        } else if key.kind == KeyKind::Char && key.modifiers == 0 {
            self.layout.tone_of(key.ch)
        } else {
            None
        };
        if let Some(tone) = tone
            .filter(|_| shifted_end > 0 && !self.windows_english_word(&raw.to_ascii_lowercase()))
        {
            let (head, tail) = raw.split_at(shifted_end);
            if let Some(reading) = self.shifted_reading(tail, tone, true) {
                let prefix = self.mixed_text(head)?.commit;
                let mut out = self.replay_mixed_reading(&reading, key)?;
                let ending = if key.kind == KeyKind::Space {
                    ' '
                } else {
                    key.ch
                };
                if let Some(index) = self.cursor.checked_sub(1).filter(|&i| i < self.syls.len()) {
                    self.typed_literals.insert(index, format!("{tail}{ending}"));
                }
                out.commit.insert_str(0, &prefix);
                return Ok(out);
            }
        }
        if let Some(tone) = tone.filter(|_| key.kind != KeyKind::Space || !explicit_english) {
            if shifted_end == 0 {
                if let Some(reading) = self.corrected_mixed_keys(&raw, tone) {
                    let out = self.replay_mixed_reading(&reading, key)?;
                    let ending = if key.kind == KeyKind::Space {
                        ' '
                    } else {
                        key.ch
                    };
                    if let Some(index) = self.cursor.checked_sub(1).filter(|&i| i < self.syls.len())
                    {
                        self.typed_literals.insert(index, format!("{raw}{ending}"));
                    }
                    return Ok(out);
                }
                // A tone (including first-tone Space on an unshifted run) confirms a complete
                // reordered syllable before checking English-word literals or suffix splits.
                if let Some(reading) = self
                    .mixed_reading_order(&raw, false)
                    .filter(|r| self.has_mixed_han_entry(r, tone))
                {
                    let out = self.replay_mixed_reading(&reading, key)?;
                    let ending = if key.kind == KeyKind::Space {
                        ' '
                    } else {
                        key.ch
                    };
                    if let Some(index) = self.cursor.checked_sub(1).filter(|&i| i < self.syls.len())
                    {
                        self.typed_literals.insert(index, format!("{raw}{ending}"));
                    }
                    return Ok(out);
                }
            }
            if (key.kind != KeyKind::Space || !self.windows_english_word(&raw.to_ascii_lowercase()))
                && !raw.bytes().all(|c| c.is_ascii_digit() || c == b'.')
            {
                // Hard boundary: after an incomplete literal+tone fragment (e.g. w4 + u0r3) or an
                // explicit Shift-typed English prefix (e.g. Shift+"gemini" + CL3 under Caps Lock),
                // the trailing unshifted keys form an isolated syllable without consuming the prefix.
                let non_phonetic_end = raw
                    .char_indices()
                    .rfind(|(_, ch)| self.layout.symbol_of(ch.to_ascii_lowercase()).is_none())
                    .map_or(0, |(idx, ch)| idx + ch.len_utf8());
                let boundary = non_phonetic_end.max(shifted_end);
                if boundary > 0 && boundary < raw.len() {
                    let (word, tail) = raw.split_at(boundary);
                    let tail_chars = tail.chars().count();
                    let min_tail = if boundary == shifted_end && non_phonetic_end < shifted_end {
                        2
                    } else {
                        1
                    };
                    if (min_tail..=3).contains(&tail_chars)
                        && !(key.kind == KeyKind::Space && explicit_english)
                        && !tail.bytes().all(|c| c.is_ascii_digit())
                    {
                        if let Some(reading) = self
                            .mixed_reading_order(tail, false)
                            .filter(|r| self.has_mixed_han_entry(r, tone))
                        {
                            let prefix = self.mixed_text(word)?.commit;
                            let mut out = self.replay_mixed_reading(&reading, key)?;
                            let ending = if key.kind == KeyKind::Space {
                                ' '
                            } else {
                                key.ch
                            };
                            if let Some(index) =
                                self.cursor.checked_sub(1).filter(|&i| i < self.syls.len())
                            {
                                self.typed_literals.insert(index, format!("{tail}{ending}"));
                            }
                            out.commit = prefix + &out.commit;
                            return Ok(out);
                        }
                    }
                }
                let start_split = raw.len().saturating_sub(3).max(shifted_end).max(1);
                for split in start_split..raw.len() {
                    let (word, tail) = raw.split_at(split);
                    if shifted_end > 0 && split == shifted_end && tail.chars().count() < 2 {
                        continue;
                    }
                    if key.kind == KeyKind::Space
                        && (explicit_english
                            || (!self.windows_english_word(&word.to_ascii_lowercase())
                                && tail.chars().all(|ch| ch.is_ascii_alphabetic())))
                    {
                        continue;
                    }
                    if let Some(reading) = self
                        .mixed_reading(tail)
                        .filter(|r| self.has_mixed_han_entry(r, tone))
                    {
                        let prefix = self.mixed_text(word)?.commit;
                        let mut out = self.replay_mixed_reading(&reading, key)?;
                        let ending = if key.kind == KeyKind::Space {
                            ' '
                        } else {
                            key.ch
                        };
                        if let Some(index) =
                            self.cursor.checked_sub(1).filter(|&i| i < self.syls.len())
                        {
                            self.typed_literals.insert(index, format!("{tail}{ending}"));
                        }
                        out.commit = prefix + &out.commit;
                        return Ok(out);
                    }
                }
                if key.kind != KeyKind::Space {
                    for split in (start_split..raw.len()).rev() {
                        let (word, tail) = raw.split_at(split);
                        if tail.chars().count() < 2
                            || !self.windows_english_word(&word.to_ascii_lowercase())
                        {
                            continue;
                        }
                        if let Some(reading) = self
                            .mixed_reading_order(tail, false)
                            .filter(|r| self.has_mixed_han_entry(r, tone))
                        {
                            let prefix = self.mixed_text(word)?.commit;
                            let mut out = self.replay_mixed_reading(&reading, key)?;
                            if let Some(index) =
                                self.cursor.checked_sub(1).filter(|&i| i < self.syls.len())
                            {
                                self.typed_literals
                                    .insert(index, format!("{tail}{}", key.ch));
                            }
                            out.commit = prefix + &out.commit;
                            return Ok(out);
                        }
                    }
                }
            }
        }
        if key.kind == KeyKind::Char && key.modifiers == 0 && key.ch.is_ascii_digit() {
            self.mixed_raw = raw;
            self.mixed_raw.push(key.ch);
            self.mixed_latin = true;
            self.mixed_explicit_english = explicit_english;
            self.mixed_shifted_end = shifted_end;
            return self.handled();
        }
        let mut out = self.mixed_text(&raw)?;
        if key.kind == KeyKind::Space
            || (key.kind == KeyKind::Char && key.modifiers == 0 && key.ch.is_ascii_punctuation())
        {
            let prefix = out.commit;
            out = self.mixed_text(&if key.kind == KeyKind::Space {
                " ".into()
            } else {
                key.ch.to_string()
            })?;
            out.commit = prefix + &out.commit;
        } else {
            let prefix = out.commit;
            out = self.key_original(key)?;
            out.commit = prefix + &out.commit;
        }
        Ok(out)
    }
}
