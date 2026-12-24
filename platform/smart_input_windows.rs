// Windows composition policy. Chinese candidates/scoring remain upstream.
pub const WINDOWS_KEEP_ROOT_PREDICTIONS: u32 = 1 << 31;

fn english_word(word: &str) -> bool {
    static WORDS: std::sync::OnceLock<Vec<&'static str>> = std::sync::OnceLock::new();
    WORDS
        .get_or_init(|| include_str!("english-words.txt").lines().collect())
        .binary_search(&word)
        .is_ok()
}

// These implementations share the pinned engine's private state.
include!("smart_input/official.rs");
include!("smart_input/url.rs");
include!("smart_input/readings.rs");
include!("smart_input/latin.rs");
include!("smart_input/shift.rs");
include!("smart_input/completion.rs");
include!("smart_input/mixed.rs");

#[cfg(test)]
mod windows_smart_tests {
    use super::*;
    include!("smart_input/test_mixing.rs");
    include!("smart_input/test_writing.rs");
    include!("smart_input/test_custom_writing.rs");
    include!("smart_input/test_completion.rs");
}

// The selection-learning overlay also patches the public key boundary here.
impl Engine {
    pub fn key(&mut self, key: Key) -> Result<Output, EngineError> {
        let mut key = key;
        let keep_predictions = key.modifiers == WINDOWS_KEEP_ROOT_PREDICTIONS
            && matches!(key.kind, KeyKind::Left | KeyKind::Right);
        key.modifiers &= !WINDOWS_KEEP_ROOT_PREDICTIONS;
        // Consume the context once at the public key boundary, including paths
        // handled entirely by Windows and keys replayed through key_original.
        if !std::mem::take(&mut self.left_fresh) && self.composition_empty()
            && self.mixed_raw.is_empty() && self.pending_literal.is_empty() {
            self.clear_left();
        }
        if self.windows_shift_ascii {
            let out = self.key_original(key)?;
            if out.preedit.is_empty() {
                self.windows_shift_ascii = false;
                self.ascii = false;
            }
            return Ok(out);
        }
        if let Some(ch) = self.url_character(key) {
            return self.insert_windows_literal(ch.encode_utf8(&mut [0; 4]));
        }
        // Literal tokens keep typed order and use the existing cursor, deletion and commit paths.
        // This precedes English/digit interpretation, including tone keys that otherwise start a digit run.
        if self.zhuyin_only && key.modifiers == 0 {
            match key.kind {
                KeyKind::Char => {
                    if let Some(symbol) = self.layout.symbol_of(key.ch).map(|(_, symbol)| symbol)
                        .or_else(|| self.layout.key_tone_mark(key.ch)) {
                        return self.insert_windows_literal(&symbol.to_string());
                    }
                }
                KeyKind::Space => return self.insert_windows_literal(" "),
                KeyKind::Up | KeyKind::Down => return self.handled(),
                _ => {}
            }
        }
        // Key scheme 1 drops an unfinished reading before a rule 2m symbol (K9). When Windows shows that reading as the
        // typed keys (mixed input: 1 shows as 1), the shown keys stay as text and the symbol follows them (K10).
        if self.key_scheme == 1 && self.cands.is_none() && self.drun.is_none() && self.run.is_empty()
            && self.syls.is_empty() && self.pend.iter().any(Option::is_some) {
            if let Some(c) = self.ms_punct_of(key.ch, key.modifiers, key.kind == KeyKind::Char) {
                let shown = self.view(true, String::new()).preedit;
                if shown != self.pending() {
                    self.clear_pend();
                    self.mixed_raw.clear();
                    self.insert_windows_literal(&shown)?;
                    return self.insert_punct(c);
                }
            }
        }
        // An open digit run (upstream digits.md A.3.4) sees every key first, as in upstream's dispatch.
        // The Windows punctuation, literal and mixed policies would otherwise keep its tail as an
        // unfinished reading (1 then Ctrl+\ showing ㄅ、 instead of 1、).
        if self.drun.is_some() {
            // Commit, candidate opening and cursor movement preserve the displayed digit.
            // Its Zhuyin symbol remains selectable in the opened candidate list.
            // A key scheme 1 symbol (rule 2m) keeps it too, where upstream drops the unfinished reading (K9).
            let navigation = matches!(key.kind, KeyKind::Enter | KeyKind::Down | KeyKind::Left | KeyKind::Right | KeyKind::Home | KeyKind::End)
                && key.modifiers == 0;
            let ms_symbol = self.key_scheme == 1 && self.cands.is_none()
                && self.ms_punct_of(key.ch, key.modifiers, key.kind == KeyKind::Char).is_some();
            if (navigation || ms_symbol) && self.lone_digit().is_some() {
                if let Some(run) = self.drun.as_mut() { run.m = 1; }
                self.clear_pend();
            }
            let before_syls = self.syls.len();
            let out = self.key_original(key)?;
            // A closed syllable from the digit buffer (including reordered keys such as 823 = 打)
            // keeps its raw keys selectable from both candidate anchors when mixed input is on.
            if self.mixed_input && self.drun.is_none() && self.syls.len() > before_syls {
                if let (Some(keys), Some(index)) = (
                    self.last_digits.clone(),
                    self.cursor.checked_sub(1).filter(|&i| i < self.syls.len()),
                ) {
                    self.typed_literals.entry(index).or_insert(keys);
                }
            }
            // A non-digit Zhuyin key can end the digit run with a whole unfinished
            // reading (2 then u = ㄉㄧ, or 8 then w = ㄊㄚ). Hand all its keys back, in typed order;
            // tracking only the next key loses the initial at the following tone.
            if self.drun.is_none() && self.windows_phonetic_pending()
                && self.cands.is_none() && !self.upstream_english_busy()
            {
                self.windows_raw = self.shadow_text();
                if self.mixed_input {
                    self.mixed_raw = self.windows_raw.clone();
                    self.mixed_shifted_end = 0;
                }
            }
            return Ok(self.view(out.handled, out.commit));
        }
        // Upstream's digit run replaces rule 22a. In the Windows interaction the switch asks for the mark, so it wins on
        // an empty composition; the Shanjie interaction keeps upstream's digit run.
        if self.tones_over_digits && self.standalone_tones && self.digits_active()
            && key.kind == KeyKind::Char && key.modifiers == 0
            && self.syls.is_empty() && self.cands.is_none() && self.pred_sel.is_none()
            && !self.windows_phonetic_pending() && self.run.is_empty()
            && !self.mixed_latin && self.mixed_raw.is_empty() && !self.upstream_english_busy()
        {
            if let Some(tone) = self.layout.tone_of(key.ch) {
                let mark = TONE_MARKS[tone];
                let out = self.insert_token(format!("{PUNCT_PREFIX}{mark}"), Some(mark.to_string()), None)?;
                if self.mixed_input { self.typed_literals.insert(0, key.ch.to_string()); }
                return Ok(self.mixed_view(out));
            }
        }
        if self.shadow_on() && self.run.is_empty() && key.kind==KeyKind::Char && key.modifiers==MOD_SHIFT && key.ch.is_ascii_alphabetic() {
            self.late = None;
            self.late_in = None;
            // Symbols the Windows policy kept behind an unfinished reading go in front of the run: upstream's
            // run replaces that reading, and the symbols were typed before the letter.
            let mut commit=String::new();
            if !self.pending_literal.is_empty() {
                let text=std::mem::take(&mut self.pending_literal);
                self.clear_pend();
                commit=self.insert_windows_literal(&text)?.commit;
            }
            let mut out=self.key_original(key)?;
            let run_len = self.run.chars().count();
            self.run_shifted.clear();
            if run_len > 0 {
                self.run_shifted.resize(run_len - 1, false);
                self.run_shifted.push(true);
            }
            out.commit=commit+&out.commit;
            return Ok(self.mixed_view(out));
        }
        // While an upstream English run or English window is on screen, upstream owns the key
        // (punctuation ends a run, Backspace takes a letter); otherwise the Windows punctuation and
        // literal policy runs first and upstream English only sees what it leaves.
        if self.english && self.upstream_english_busy() {
            self.sync_run_shifted();
            if key.kind==KeyKind::Char && (key.modifiers == 0 || key.modifiers == MOD_SHIFT) && key.ch.is_ascii_alphabetic() {
                let was_shifted = key.modifiers == MOD_SHIFT;
                let accept_letter = !self.run.is_empty();
                let was_max = !self.run.is_empty() && self.run.len() == ENGLISH_RUN_MAX;
                let actual=self.latin_character(key);
                let mut key=key;key.modifiers=if actual.is_ascii_uppercase(){MOD_SHIFT}else{0};
                let out = self.key_original(key)?;
                if accept_letter && !self.run.is_empty() {
                    if was_max {
                        self.run_shifted.clear();
                    }
                    self.run_shifted.push(was_shifted);
                }
                self.sync_run_shifted();
                return Ok(out);
            }
            let was_max = !self.run.is_empty() && self.run.len() == ENGLISH_RUN_MAX;
            let append_unshifted = !self.run.is_empty()
                && key.kind == KeyKind::Char
                && key.modifiers == 0
                && Layout::Standard.symbol_of(key.ch).is_some();
            let out = self.key_original(key)?;
            if append_unshifted && !self.run.is_empty() {
                if was_max {
                    self.run_shifted.clear();
                }
                self.run_shifted.push(false);
            }
            self.sync_run_shifted();
            return Ok(out);
        }
        if key.kind == KeyKind::Enter && key.modifiers == 0 {
            if let Some(out) = self.commit_through_cursor()? { return Ok(self.mixed_view(out)); }
        }
        // Scheme 1 gives an idle symbol to the app (K8) and commits one typed over an unfinished
        // reading (K9). With option bit 28 Windows keeps the symbol in the composition so Down can
        // open its candidates. Keep buffered mixed text on the normal path so it is inserted
        // before the symbol. With the option off, K8 and K9 follow upstream.
        if self.windows_idle_symbols && !self.ascii && self.key_scheme == 1
            && self.cands.is_none() && self.pred_sel.is_none()
            && self.syls.is_empty() && self.drun.is_none() && self.run.is_empty()
            && !self.mixed_latin
        {
            if let Some(mark) = self.ms_punct_of(key.ch, key.modifiers, key.kind == KeyKind::Char) {
                let out = self.insert_punct(mark)?;
                return Ok(self.mixed_view(out));
            }
        }
        if keep_predictions && self.pred_sel.is_none() && !self.pred.is_empty() {
            // The lookup row only moves the caret. Keep the predictions for the unchanged composition.
            let predictions = std::mem::take(&mut self.pred);
            let out = self.windows_key(key)?;
            self.pred = predictions;
            return Ok(self.mixed_view(self.view(out.handled, out.commit)));
        }
        let mut out = self.windows_key(key)?;
        if self.drun.is_some() {
            // The key upstream let through opened a digit run: the run owns these keys now.
            self.mixed_raw.clear();
            self.mixed_latin = false;
            self.mixed_explicit_english = false;
            self.mixed_shifted_end = 0;
            self.windows_raw.clear();
            // windows_key built its output while the raw key still overlapped the
            // new digit buffer. Rebuild after transferring ownership, exactly once.
            out = self.view(out.handled, out.commit);
        } else if self.mixed_latin && self.pred_sel.is_none() {
            // The run changed, or its row was left: show the completions of the letters now typed.
            self.recompute_pred();
            out = self.view(out.handled, out.commit);
        }
        Ok(self.mixed_view(out))
    }

    pub fn key_with_latin(&mut self, key: Key, display: Option<char>) -> Result<Output, EngineError> {
        self.mixed_display_char = display.filter(|ch| ch.is_ascii_alphabetic());
        let result = self.key(key);
        self.mixed_display_char = None;
        result
    }

    fn latin_character(&self, key: Key) -> char {
        self.mixed_display_char.unwrap_or_else(|| {
            if key.modifiers == MOD_SHIFT { key.ch.to_ascii_uppercase() } else { key.ch }
        })
    }

    fn mixed_view(&self, mut out: Output) -> Output {
        if self.mixed_latin && self.mixed_raw.bytes().any(|ch| ch.is_ascii_alphabetic()) {
            out.english_run_utf16_len = self.mixed_raw.encode_utf16().count() as u32;
            out.english_run_utf16_start = out.cursor_utf16 - out.english_run_utf16_len;
            // Upstream's `active_span` ran before this run was known; without a window the run is the active part.
            if self.cands.is_none() {
                out.active_span_utf16_start = out.english_run_utf16_start;
                out.active_span_utf16_len = out.english_run_utf16_len;
            }
        }
        if self.is_mixed_hint() {
            out.candidates = vec![self.pending(), self.mixed_raw.clone()];
            out.selected = None;
            out.columns = 0;
            out.first = 0;
            out.total = 1;
        }
        out
    }

}
