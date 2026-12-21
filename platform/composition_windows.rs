// Windows literal input and candidate actions. The upstream decoder stays unchanged.
#[derive(Clone)]
struct WindowsLiteralCandidate {
    text: String,
    start: usize,
    end: usize,
}

fn windows_reading_text(text: &str) -> bool {
    !text.is_empty() && text.chars().all(|c| ('ㄅ'..='ㄯ').contains(&c) || "ˊˇˋ˙".contains(c))
}

#[cfg(test)]
mod windows_composition_tests {
    use super::*;
    fn engine(mixed: bool, symbols: bool) -> Engine {
        let lex = Lexicon::parse("ㄅ ㄅ -0.5\nㄋㄧˇ 你 -0.1\nㄏㄠˇ 好 -0.1\nㄋㄧˇ-ㄏㄠˇ 你好 -0.1\nㄨㄛˇ 我 -0.1\nㄨㄛ 窩 -0.1\nㄨˇ 五 -0.1\nㄋㄧˋ 逆 -0.1\nㄎㄢˋ 看 -0.1\n").unwrap();
        let mut e = Engine::with_lexicon(Arc::new(lex), Layout::Standard);
        e.set_mixed_input(mixed);
        e.set_windows_input_options(if symbols { 0 } else { 1 << 20 });
        e
    }
    fn type_keys(e: &mut Engine, keys: &str) -> Output {
        let mut out = e.view(true,String::new());
        for ch in keys.chars() {
            out = e.key(if ch == ' ' { Key::new(KeyKind::Space) } else { Key::ch(ch,0) }).unwrap();
        }
        out
    }
    #[test]
    fn raw_decimals_preserve_digits_with_one_symbol_fuzz_and_standalone_tones() {
        for fuzzy in [0, 32] {
            for standalone in [false, true] {
                let lex = Lexicon::parse("ㄏㄡˋ 後 -1\nㄅㄧˇ 比 -1\nㄨㄛˇ 我 -1\nㄒㄧㄤˇ 想 -1\nㄑㄩˋ 去 -1\n").unwrap();
                let mut e = Engine::with_lexicon(Arc::new(lex), Layout::Standard);
                e.set_mixed_input(true);
                e.set_windows_input_options((1 << 20) | (1 << 23) | (1 << 24) | u32::from(standalone));
                e.set_fuzzy(fuzzy).unwrap();
                for number in ["3.14", "0.5", "13.14", "34.6", "6.7", "7.3"] {
                    let out = type_keys(&mut e, number);
                    assert_eq!(out.preedit, number, "fuzzy={fuzzy} standalone={standalone}");
                    assert!(out.commit.is_empty());
                    assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit, number);
                    assert!(e.key(Key::new(KeyKind::Enter)).unwrap().commit.is_empty());
                }
                for (digit, mark) in [('3', "ˇ"), ('4', "ˋ"), ('6', "ˊ"), ('7', "˙")] {
                    let out = e.key(Key::ch(digit, 0)).unwrap();
                    let expected = if standalone { mark.to_string() } else { digit.to_string() };
                    assert_eq!(out.preedit, expected);
                    assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit, expected);
                }
            }
        }
    }
    #[test]
    fn shifted_english_stays_before_later_literals_and_spaces() {
        for (mixed, english) in [(false, true), (true, false)] {
            for prefix in ["", "你"] {
                for mark in ["+", "＋", "%", "［", "，", " "] {
                    let mut e = engine(mixed, false);
                    e.set_upstream_english(english, true, true, true).unwrap();
                    if !prefix.is_empty() {
                        for ch in "ㄋㄧˇ".chars() {
                            let key = Layout::Standard.key_of_symbol(ch).or_else(|| Layout::Standard.key_of_tone(ch)).unwrap();
                            e.key(Key::ch(key, 0)).unwrap();
                        }
                    }
                    for ch in "ABC".chars() { e.key(Key::ch(ch, MOD_SHIFT)).unwrap(); }
                    assert_eq!(e.view(true, String::new()).preedit, format!("{prefix}ABC"));
                    let out = if mark == " " { e.insert_literal_space() } else { e.insert_windows_literal(mark) }.unwrap();
                    assert_eq!(out.preedit, format!("{prefix}ABC{mark}"), "mixed={mixed} english={english} mark={mark}");
                    assert!(out.commit.is_empty());
                    assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit, out.preedit);
                    assert!(e.reset(ResetMode::Commit).commit.is_empty());
                }
            }
        }
    }
    #[test]
    fn windows_punctuation_contract_across_mixed_modes() {
        for mixed in [false,true] {
            for key in [Key::ch(',',MOD_SHIFT)] {
                let mut e=engine(mixed,true); e.set_windows_input_options(((1<<20)-1) | 1<<22);
                let keys:String="ㄋㄧ".chars().map(|s|Layout::Standard.key_of_symbol(s).unwrap()).collect();
                type_keys(&mut e,&keys);
                let out=e.key(key).unwrap();
                assert!(out.handled && out.commit.is_empty() && e.windows_phonetic_pending(),"mixed={} key={} modifiers={} preedit={}",mixed,key.ch,key.modifiers,out.preedit);
                let before=e.key(Key::new(KeyKind::Backspace)).unwrap();
                assert!(before.commit.is_empty() && e.windows_phonetic_pending());
                let out=type_keys(&mut e,&Layout::Standard.key_of_tone('ˇ').unwrap().to_string());
                assert_eq!(out.preedit,"你");
                e.reset(ResetMode::Discard);
            }
        }
    }
    #[test]
    fn literal_digits_are_handled_without_committing() {
        for mixed in [false,true] {
            for keys in ["3", "4"] {
                let mut e = engine(mixed,true);
                let out = type_keys(&mut e,keys);
                assert!(out.handled && out.commit.is_empty(),"{mixed} {keys}");
                assert_eq!(out.preedit,keys.replace("su3","你"));
                assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit,out.preedit);
            }
        }
    }
    #[test]
    fn punctuation_drops_an_unfinished_reading_unless_kept() {
        for mixed in [false,true] {
            let mut e = engine(mixed,true);
            type_keys(&mut e,"su3cl");
            let out = e.key(Key::ch(',',MOD_SHIFT)).unwrap();
            assert!(out.commit.is_empty() && !e.windows_phonetic_pending(),"{mixed}");
            assert_eq!(out.preedit,"你，","{mixed}: as upstream, the pending ㄏ is gone");
        }
        for mixed in [false,true] {
            let mut e = engine(mixed,true);
            e.set_windows_input_options(1 << 22);
            type_keys(&mut e,"su");
            let out = e.key(Key::ch(',',MOD_SHIFT)).unwrap();
            assert!(out.commit.is_empty() && e.windows_phonetic_pending(),"{mixed}");
            assert_eq!(type_keys(&mut e,"3").preedit,"你，","{mixed}");
        }
    }
    #[test]
    fn space_symbols_off_restores_keys_but_preserves_first_tone() {
        for mixed in [false,true] {
            let mut e = engine(mixed,false);
            let out = type_keys(&mut e,"1 ");
            assert_eq!(out.preedit,"1 ");
            assert!(out.commit.is_empty() && !e.windows_phonetic_pending());
            assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit,"1 ");
            assert_eq!(type_keys(&mut e,"ji ").preedit,"窩");
            e.reset(ResetMode::Discard);
            assert_eq!(type_keys(&mut e,"su31 ").preedit,"你1 ");
        }
        let mut e = engine(false,true);
        assert_eq!(type_keys(&mut e,"1 ").preedit,"ㄅ");
        let mut e = engine(false,false);
        assert_eq!(type_keys(&mut e,"q1 ").preedit,"1 ");
    }
    #[test]
    fn full_reordered_syllable_wins_and_original_is_selectable() {
        for keys in ["ji3","ij3"] {
            let mut e = engine(true,true);
            assert_eq!(type_keys(&mut e,keys).preedit,"我");
            let out = e.key(Key::new(KeyKind::Down)).unwrap();
            let index = out.candidates.iter().position(|s| s == keys).unwrap();
            let out = e.pick(index).unwrap().unwrap();
            assert_eq!(out.preedit,keys);
            assert!(out.commit.is_empty() && !e.windows_phonetic_pending());
        }
        let mut e = engine(true,true);
        assert_eq!(type_keys(&mut e,"us4").preedit,"逆");
        assert!(e.key(Key::new(KeyKind::Down)).unwrap().candidates.contains(&"us4".into()));
        e.reset(ResetMode::Discard);
        assert_eq!(type_keys(&mut e,"callsu3").preedit,"call你");
    }
    #[test]
    fn reading_candidate_replaces_only_its_word_and_is_not_a_pending_reading() {
        let mut e = engine(false,false);
        type_keys(&mut e,"su3cl3");
        let out = e.key(Key::new(KeyKind::Down)).unwrap();
        let last = out.candidates.len()-1;
        assert_eq!(out.candidates[last],"ㄋㄧˇㄏㄠˇ");
        assert_eq!(out.selected,Some(0));
        let out = e.pick(last).unwrap().unwrap();
        assert_eq!(out.preedit,"ㄋㄧˇㄏㄠˇ");
        assert!(out.commit.is_empty() && !e.windows_phonetic_pending());
        assert!(e.fixed.iter().all(|f| f.pre.is_none()));
        assert_eq!(type_keys(&mut e," ").preedit,"ㄋㄧˇㄏㄠˇ"); // Native space operation supplies literal space.
        let out = e.insert_literal_space().unwrap();
        assert_eq!(out.preedit,"ㄋㄧˇㄏㄠˇ ");
    }
    #[test]
    fn reading_only_item_for_supplementary_plane_word() {
        let lex = Lexicon::parse("ㄐㄧˊ 𠮷 -0.1\n").unwrap();
        let mut e = Engine::with_lexicon(Arc::new(lex),Layout::Standard);
        e.set_windows_input_options(1 << 20);
        type_keys(&mut e,"ru6");
        let out = e.key(Key::new(KeyKind::Down)).unwrap();
        assert_eq!(out.candidates,vec!["𠮷","ㄐㄧˊ"],"the typed reading is the last item");
        assert_eq!(out.selected,Some(0));
        assert_eq!(e.pick(1).unwrap().unwrap().preedit,"ㄐㄧˊ");
        let mut e = Engine::with_lexicon(Arc::new(Lexicon::parse("ㄐㄧˊ 𠮷 -0.1\nㄐㄧˊ 吉 -0.2\n").unwrap()),Layout::Standard);
        e.set_windows_input_options(1 << 29);
        type_keys(&mut e,"ru6");
        let out = e.key(Key::new(KeyKind::Down)).unwrap();
        assert_eq!(out.candidates.last().map(String::as_str),Some("ㄐㄧˊ"),"the reading item without the Space option");
        assert_eq!(out.selected,Some(0));
        let mut e = Engine::with_lexicon(Arc::new(Lexicon::parse("ㄐㄧˊ 𠮷 -0.1\n").unwrap()),Layout::Standard);
        e.set_windows_input_options(0);
        type_keys(&mut e,"ru6");
        assert_eq!(e.key(Key::new(KeyKind::Down)).unwrap().candidates,vec!["𠮷"],"no reading item when off");
    }
    #[test]
    fn reordered_syllable_at_composition_limit_keeps_the_commit() {
        let mut e = engine(true,true);
        e.set_windows_input_options(1 << 30);
        e.set_key_scheme(1).unwrap();
        for _ in 0..MAX_SYLLABLES-1 { type_keys(&mut e,"su3"); }
        let out = type_keys(&mut e,"ij3");
        assert_eq!(out.commit,"你","the limit sends only the leading word");
        assert_eq!(out.preedit,"你".repeat(MAX_SYLLABLES-2)+"我");
    }
    #[test]
    fn composition_limit_sends_a_fixed_word_whole_and_keeps_the_cursor_on_its_text() {
        let mut e = engine(false,true);
        e.set_windows_input_options(1 << 30);
        e.set_key_scheme(1).unwrap();
        type_keys(&mut e,"su3cl3");
        // Scheme 1 opens the list from the caret: from the start it offers the whole word.
        e.key(Key::new(KeyKind::Home)).unwrap();
        e.key(Key::new(KeyKind::Down)).unwrap();
        e.pick(0).unwrap().unwrap(); // 你好 fixed at the front
        for _ in 2..MAX_SYLLABLES-1 { type_keys(&mut e,"ji3"); }
        e.key(Key::new(KeyKind::Left)).unwrap();
        let out = type_keys(&mut e,"j3");
        assert_eq!(out.commit,"你好","a fixed word goes whole");
        assert_eq!(e.syls.len(),MAX_SYLLABLES-2);
        assert_eq!(e.cursor,MAX_SYLLABLES-3,"the cursor stays after the inserted syllable");
        assert!(out.preedit.starts_with("我") && out.preedit.ends_with("五我"));
        let out = e.key(Key::new(KeyKind::Enter)).unwrap();
        assert_eq!(out.commit.chars().count(),MAX_SYLLABLES-2);
    }
    #[test]
    fn enter_commits_only_through_the_cursor_when_enabled() {
        let mut e = engine(false,true);
        e.set_windows_input_options(1 << 21);
        for _ in 0..5 { type_keys(&mut e,"su3"); }
        e.key(Key::new(KeyKind::Left)).unwrap();
        e.key(Key::new(KeyKind::Left)).unwrap();
        let out = e.key(Key::new(KeyKind::Enter)).unwrap();
        assert_eq!(out.commit,"你你你");
        assert_eq!(out.preedit,"你你");
        assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit,"你你");
        // Off: the whole line goes.
        let mut e = engine(false,true);
        for _ in 0..5 { type_keys(&mut e,"su3"); }
        e.key(Key::new(KeyKind::Left)).unwrap();
        assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit,"你你你你你");
    }
    #[test]
    fn enter_to_cursor_preserves_reranked_path_and_advances_left_context() {
        let mut e = engine(false, true);
        e.set_windows_input_options(1 << 21);
        for _ in 0..4 { type_keys(&mut e, "su3"); }
        // Simulate a reranked path whose words differ from the raw unigram/n-gram display.
        e.path = ["擬", "你", "你", "逆"]
            .into_iter()
            .map(|w| PathWord { word: w.into(), lp: -0.1, sinit: false, is_punct: false, delta: 0.0, syllables: 1, mixed: false })
            .collect();
        e.display = "擬你你逆".into();
        e.left = "前文".into();
        e.key(Key::new(KeyKind::Left)).unwrap();
        e.key(Key::new(KeyKind::Left)).unwrap();
        let out = e.key(Key::new(KeyKind::Enter)).unwrap();
        assert_eq!(out.commit, "擬你", "head keeps reranked text instead of re-decoding");
        assert_eq!(out.preedit, "你逆", "tail keeps reranked text instead of reverting to n-gram");
        assert_eq!(e.left, "擬你", "left context advances via context_key");
        assert!(e.recur.len() > 0, "recurrence set keeps pairs from committed head");
        assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit, "你逆");
    }
    #[test]
    fn enter_to_cursor_mid_word_falls_back_to_refresh_and_updates_left_context() {
        let mut e = engine(false, true);
        e.set_windows_input_options(1 << 21);
        type_keys(&mut e, "su3cl3ji3");
        // Single multi-syllable PathWord spanning 0..2, cut at cursor = 1.
        e.path = vec![
            PathWord { word: "你好".into(), lp: -0.1, sinit: false, is_punct: false, delta: 0.0, syllables: 2, mixed: false },
            PathWord { word: "我".into(), lp: -0.1, sinit: false, is_punct: false, delta: 0.0, syllables: 1, mixed: false },
        ];
        e.display = "你好我".into();
        e.key(Key::new(KeyKind::Left)).unwrap();
        e.key(Key::new(KeyKind::Left)).unwrap();
        let out = e.key(Key::new(KeyKind::Enter)).unwrap();
        assert_eq!(out.commit, "你");
        assert_eq!(out.preedit, "好我");
        assert_eq!(e.left, "你");
    }
    #[test]
    fn reading_candidate_near_composition_limit_keeps_surrounding_text() {
        let mut e = engine(false,false);
        for _ in 0..MAX_SYLLABLES-1 { type_keys(&mut e,"su3"); }
        let last = e.key(Key::new(KeyKind::Down)).unwrap().candidates.len()-1;
        let out = e.pick(last).unwrap().unwrap();
        assert_eq!(out.preedit,"你".repeat(MAX_SYLLABLES-2)+"ㄋㄧˇ");
        assert!(out.commit.is_empty());
        assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit,out.preedit);
    }
    #[test]
    fn scheme_one_down_keeps_picks_on_the_items_shown_after_moving_the_shown_word_first() {
        let lex = Arc::new(Lexicon::parse("ㄒㄧㄥˊ 型 -0.1\nㄒㄧㄥˊ 行 -0.2\nㄒㄧㄥˊ 形 -0.3\nㄋㄚˋ 那 -0.1\n").unwrap());
        // 形 is picked over the first item, then Down from the start puts it first.
        let open = || {
            let mut e = Engine::with_lexicon(lex.clone(), Layout::Standard);
            e.set_mixed_input(true);
            e.set_key_scheme(1).unwrap();
            type_keys(&mut e,"vu/6");
            let shown = e.key(Key::new(KeyKind::Down)).unwrap().candidates;
            e.pick(shown.iter().position(|w| w == "形").unwrap()).unwrap().unwrap();
            type_keys(&mut e,"s84");
            e.key(Key::new(KeyKind::Home)).unwrap();
            let shown = e.key(Key::new(KeyKind::Down)).unwrap().candidates;
            (e,shown)
        };
        let (_,shown) = open();
        assert_eq!(shown.first().map(String::as_str),Some("形"));
        assert!(shown.iter().any(|w| w == "vu/6"),"the typed keys stay selectable: {shown:?}");
        for (index,word) in shown.iter().enumerate() {
            let (mut e,_) = open();
            assert_eq!(e.pick(index).unwrap().unwrap().preedit,format!("{word}那"),"item {index} of {shown:?}");
        }
    }
}

impl Engine {
    /// Enter with the cursor inside a settled composition sends only the text before the cursor
    /// (after a candidate pick the cursor sits at the end of the picked word); the rest stays
    /// composing with the cursor at its start. `None` means the ordinary whole-line Enter applies.
    fn commit_through_cursor(&mut self) -> Result<Option<Output>, EngineError> {
        let total = self.syls.len();
        if !self.enter_to_cursor || self.cands.is_some() || self.pred_sel.is_some() || !self.run.is_empty()
            || self.windows_phonetic_pending() || !self.pending_literal.is_empty()
            || self.mixed_latin || !self.mixed_raw.is_empty()
            || self.cursor == 0 || self.cursor >= total { return Ok(None); }
        let mut n = self.cursor;
        // A fixed word is never split: the cut moves to its end.
        if let Some(f) = self.fixed.iter().find(|f| f.start < n && n < f.end) { n = f.end; }
        if n >= total { return Ok(None); }
        let commit = self.commit_front(n)?;
        Ok(Some(self.view(true, commit)))
    }

    fn split_path_at(path: &[PathWord], n: usize) -> Option<(Vec<PathWord>, Vec<PathWord>)> {
        let mut taken = 0usize;
        for (idx, pw) in path.iter().enumerate() {
            if taken == n {
                return Some((path[..idx].to_vec(), path[idx..].to_vec()));
            }
            taken += pw.syllables;
            if taken > n {
                return None;
            }
        }
        None
    }

    fn advance_left_after_commit(&mut self, left: &str, left_full: &str, left_cut: bool, commit: &str) {
        let combined_left = format!("{left}{commit}");
        let ck = context_key(&combined_left);
        self.left = if ck == SENTINEL { String::new() } else { ck };
        if let Some(l) = self.tinylm.as_ref().and_then(|m| m.left_len()) {
            let base = if left_full.is_empty() {
                combined_left
            } else {
                format!("{left_full}{commit}")
            };
            self.left_cut = left_cut || base.chars().nth(l).is_some();
            self.left_full = last_chars(&base, l);
            self.recur = RecurGrams::from_text(&base);
        } else {
            let base = format!("{left_full}{commit}");
            self.left_full = english_tail(&base).map_or_else(String::new, |(_, kept)| kept);
            self.left_cut = false;
            self.recur = RecurGrams::from_text(&combined_left);
        }
        self.recur_gen = self.recur_gen.wrapping_add(1);
    }

    /// Sends the first `n` units (never inside a fixed word) and keeps the rest composing, the cursor
    /// moving with its text. The whole composition is still learned as one when it is finally sent.
    fn commit_front(&mut self, n: usize) -> Result<String, EngineError> {
        let cursor = self.cursor.saturating_sub(n);
        let left = self.left.clone();
        let left_full = self.left_full.clone();
        let left_cut = self.left_cut;
        let split_path = Self::split_path_at(&self.path, n);
        let rest_syls = self.syls.split_off(n);
        let (head, tail): (Vec<_>, Vec<_>) = std::mem::take(&mut self.fixed).into_iter().partition(|f| f.end <= n);
        self.fixed = head;
        let rest_fixed: Vec<Fixed> = tail.into_iter().map(|mut f| { f.start -= n; f.end -= n; f.key = None; f }).collect();
        let (keep, moved): (Vec<_>, Vec<_>) = std::mem::take(&mut self.typed_literals).into_iter().partition(|(i,_)| *i < n);
        self.typed_literals = keep.into_iter().collect();
        let rest_literals: HashMap<usize,String> = moved.into_iter().map(|(i,text)| (i - n, text)).collect();
        self.cursor = n;
        let tail_path = if let Some((head_path, tail_path)) = split_path {
            self.display = head_path.iter().map(|p| p.word.as_str()).collect();
            self.path = head_path;
            Some(tail_path)
        } else {
            self.refresh()?;
            None
        };
        let commit = self.take_commit();
        self.advance_left_after_commit(&left, &left_full, left_cut, &commit);
        self.syls = rest_syls;
        self.fixed = rest_fixed;
        self.typed_literals = rest_literals;
        self.cursor = cursor;
        if let Some(tail_path) = tail_path {
            self.display = tail_path.iter().map(|p| p.word.as_str()).collect();
            self.path = tail_path;
            self.mixed_sync();
        } else {
            self.refresh()?;
        }
        Ok(commit)
    }

    pub fn windows_phonetic_pending(&self) -> bool {
        self.pend.iter().any(Option::is_some) || !self.pend_prev.is_empty()
    }

    pub fn insert_windows_literal(&mut self, text: &str) -> Result<Output, EngineError> {
        // A literal action makes the previous digit tokens final, as an
        // upstream punctuation key does before dispatching.
        self.late = None;
        self.late_in = None;
        self.last_short = None;
        self.last_auto = None;
        // The direct Windows insertion entry bypasses key_original's digit boundary.
        // Materialize earlier digits and Shift-English before the later literal.
        let mut commit = if self.drun.is_some() { self.digit_flush()?.0 } else { String::new() };
        if !self.run.is_empty() { commit.push_str(&self.end_run()?); }
        self.cands = None;
        self.clear_pred();
        // Raw-key mixing displays a digit-only unfinished reading as literal digits.
        // A later symbol must preserve those displayed digits, even before a decimal/run exists.
        if self.mixed_input && !self.mixed_raw.is_empty()
            && self.mixed_raw.bytes().all(|c| c.is_ascii_digit()) {
            self.clear_pend();
            self.mixed_latin = true;
        }
        if self.windows_phonetic_pending() && !self.mixed_latin {
            if self.punctuation_keeps_reading {
                // Symbols typed during a reading follow it until that reading is completed.
                self.pending_literal.push_str(text);
                return Ok(self.view(true, commit));
            }
            // Upstream: the unfinished reading is dropped and the mark goes in.
            self.clear_pend();
            self.mixed_raw.clear();
            self.windows_raw.clear();
        }
        let raw = std::mem::take(&mut self.mixed_raw);
        let raw = if self.mixed_input { self.mixed_english_writing(&raw) } else { raw };
        self.mixed_latin = false;
        self.mixed_explicit_english = false;
        for ch in raw.chars().chain(text.chars()) {
            let out = self.insert_token(format!("{PUNCT_PREFIX}{ch}"), Some(ch.to_string()), None)?;
            commit.push_str(&out.commit);
        }
        self.windows_raw.clear();
        Ok(self.view(true, commit))
    }

    fn windows_key(&mut self, key: Key) -> Result<Output, EngineError> {
        let plain = key.modifiers == 0;
        // A dot after raw digits confirms a decimal, including a tone-number
        // key that was still displayed as its standalone mark. Preserve that
        // key's provenance instead of treating the following .14 as Zhuyin.
        let extends_tone = key.ch.is_ascii_digit() && self.cursor > 0
            && self.typed_literals.get(&(self.cursor - 1)).is_some_and(|raw| {
                raw.len() == 1 && self.layout.key_tone_mark(raw.as_bytes()[0] as char)
                    .is_some_and(|mark| self.syls[self.cursor - 1] == format!("{PUNCT_PREFIX}{mark}"))
            });
        if self.mixed_input && plain && key.kind == KeyKind::Char && (key.ch == '.' || extends_tone)
            && self.cands.is_none() && self.pred_sel.is_none() && !self.mixed_explicit_english
            && self.mixed_raw.bytes().all(|ch| ch.is_ascii_digit())
            && (!self.windows_phonetic_pending() || !self.mixed_raw.is_empty())
        {
            let mut digits = self.mixed_raw.clone();
            let mut start = self.cursor;
            while start > 0 && self.is_punct(start - 1) {
                let index = start - 1;
                let literal = self.syls[index].strip_prefix(PUNCT_PREFIX).unwrap();
                let raw = self.typed_literals.get(&index).map_or(literal, String::as_str);
                if raw.is_empty() || !raw.bytes().all(|ch| ch.is_ascii_digit()) { break; }
                digits.insert_str(0, raw);
                start -= 1;
            }
            if !digits.is_empty() {
                for index in (start..self.cursor).rev() { self.remove_syllable(index)?; }
                self.cursor = start;
                self.clear_pend();
                self.clear_pred();
                digits.push(key.ch);
                self.mixed_raw = digits;
                self.mixed_latin = true;
                self.mixed_shifted_end = 0;
                self.windows_raw.clear();
                return self.handled();
            }
        }
        if plain && key.kind == KeyKind::Backspace && !self.pending_literal.is_empty() {
            self.pending_literal.pop();
            return self.handled();
        }
        if plain && key.kind == KeyKind::Esc {
            self.pending_literal.clear();
        }
        // Punctuation keys are upstream's (rules 2, 1m and 2m); raw-key mixing keeps digits and tone keys as literals.
        if plain && key.kind == KeyKind::Char && self.layout.symbol_of(key.ch).is_none()
            && ((self.mixed_input && self.cands.is_none() && self.pred_sel.is_none()
                    && key.ch.is_ascii_digit() && self.layout.tone_of(key.ch).is_none())
                || (self.cands.is_none() && !self.windows_phonetic_pending()
                    && self.layout.tone_of(key.ch).is_some()
                    && (!self.standalone_tones || (self.mixed_input && !self.syls.is_empty()))
                    && !self.mixed_latin)) {
            return self.insert_windows_literal(&key.ch.to_string());
        }
        let was_latin = self.mixed_latin;
        let original = if self.mixed_input { self.mixed_raw.clone() } else { self.windows_raw.clone() };
        if plain && key.kind == KeyKind::Space && !self.space_inputs_zhuyin && !self.abbr
            && self.windows_phonetic_pending() && !was_latin && self.pend_prev.is_empty()
            && !self.lex.entries(&[self.pending()]).iter().any(|(word,_)| !windows_reading_text(word)) {
            self.clear_pend();
            self.mixed_raw.clear();
            let suffix = std::mem::take(&mut self.pending_literal);
            let original = if self.mixed_input { self.mixed_english_writing(&original) } else { original };
            return self.insert_windows_literal(&(original + &suffix + " "));
        }
        if !self.mixed_input && self.cands.is_none() && self.pred_sel.is_none() && plain {
            if key.kind == KeyKind::Char && self.layout.symbol_of(key.ch).is_some() {
                if !self.windows_phonetic_pending() { self.windows_raw.clear(); }
                if !self.abbr_composer() {
                    let column = self.layout.symbol_of(key.ch).unwrap().0;
                    self.windows_raw = self.windows_raw.chars()
                        .filter(|&ch| !self.layout.symbol_of(ch).is_some_and(|(col,_)| col == column)).collect();
                }
                self.windows_raw.push(key.ch);
            } else if key.kind == KeyKind::Backspace {
                if let Some(column) = (0..3).rev().find(|&i| self.pend[i].is_some()) {
                    let position = self.windows_raw.char_indices().rev()
                        .find(|(_,ch)| self.layout.symbol_of(*ch).is_some_and(|(col,_)| col == column))
                        .map(|(index,_)| index);
                    if let Some(index) = position { self.windows_raw.remove(index); }
                }
            }
        }
        let before = self.syls.len();
        let mut out = self.mixed_key(key)?;
        if self.mixed_input && plain && key.kind == KeyKind::Char && key.ch.is_ascii_digit()
            && self.syls.len() > before
        {
            if let Some(tone) = self.layout.tone_of(key.ch) {
                let index = self.cursor - 1;
                if self.syls[index] == format!("{PUNCT_PREFIX}{}", TONE_MARKS[tone]) {
                    self.typed_literals.insert(index, key.ch.to_string());
                }
            }
        }
        if !self.windows_phonetic_pending() {
            if self.mixed_input && !was_latin && !original.is_empty() && self.syls.len() > before
                && (key.kind == KeyKind::Space || (plain && self.layout.tone_of(key.ch).is_some())) {
                let ending = if key.kind == KeyKind::Space { ' ' } else { key.ch };
                self.typed_literals.insert(self.cursor - 1, format!("{original}{ending}"));
            }
            self.windows_raw.clear();
            let suffix = std::mem::take(&mut self.pending_literal);
            if !suffix.is_empty() {
                let commit = out.commit;
                out = self.insert_windows_literal(&suffix)?;
                out.commit = commit + &out.commit;
            }
        }
        Ok(out)
    }

    fn choose_windows_literal(&mut self, index: usize) -> Result<bool, EngineError> {
        let candidate = self.cands.as_ref().and_then(|c| c.literals.get(&index)).cloned();
        let Some(candidate) = candidate else { return Ok(false) };
        self.cands = None;
        self.clear_pred();
        self.clear_pend();
        self.mixed_raw.clear();
        self.mixed_latin = false;
        self.mixed_explicit_english = false;
        for index in (candidate.start..candidate.end).rev() { self.remove_syllable(index)?; }
        self.cursor = candidate.start;
        // One literal word replaces its original span. Expanding it into several
        // cells could reach MAX_SYLLABLES and silently discard an automatic commit.
        self.insert_token(format!("{PUNCT_PREFIX}{}",candidate.text),Some(candidate.text),None)?;
        Ok(true)
    }

}
