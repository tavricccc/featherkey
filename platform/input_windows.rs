// Appended to the pinned engine.rs in the Windows build; no changes to its scorer.
// Keep the pinned core's defaults and add the Windows symbol families on top.
fn windows_default_punct() -> HashMap<char, Vec<String>> {
    let upstream = default_punct();
    let mut table = upstream.clone();
    for (marks, alternatives) in [
        ("-－", &["→", "←", "…", "⋯", "－－", "——", "──"][..]),
        ("/／", &["↗", "↙"]),
        ("\\＼", &["↖", "↘"]),
        ("*＊", &["※", "★", "☆"]),
        ("。", &["……", "⋯⋯", "·", "‧", "﹒", "…", "・", "•"]),
        ("、", &["——", "‘", "’", "‚", "↖", "↘", "—", "＇", "'"]),
        ("～", &["——", "—"]),
    ] {
        for mark in marks.chars() {
            table.entry(mark).or_default().extend(alternatives.iter().map(|&s| s.to_owned()));
        }
    }
    // Keep the earlier Windows families in order. Add related symbols from the user's
    // symbol keyboard and the pinned McBopomofo _punctuation_list (MIT).
    for (family, additional) in [
        ("［「『【《〈〔〖（｛[({", "︵︻︷︹﹁﹃﹙﹛﹝｢⟨⟦⌈⌊"),
        ("］」』】》〉〕〗）｝])}", "︶︼︸︺﹂﹄﹚﹜﹞｣⟩⟧⌉⌋"),
        ("，,、", "､﹐﹑︐︑"),
        ("。．.⋯…", "‥｡﹒︒"),
        ("；：;:", "︰﹔﹕︓︔"),
        ("／＼/\\、÷", "∕⁄∖﹨╱╲⊘"),
        ("‘’＇'", "‚‛′"),
        ("“”＂\"", "„‟″"),
        ("！!", "﹗¡‼"),
        ("？?", "﹖¿⁇⁈⁉"),
        ("％%‰", "‱°℃℉′″㎜㎝㎞㎡㎥㎎㎏㏄㏕㏎ℓ㎖㎗㎘"),
        ("＋+±", "﹢∓⊕"),
        ("－-—–―─→←", "−‐‑‒﹣⁻━═"),
        ("＊*×", "∗✱⊗✦✧○●◎◉◇◆□■△▲▽▼♀♂"),
        ("＝=≠≈≒", "≡≦≧≢≃≅≐≔≕∼∝"),
        ("＄$€£¥￥", "￡￠￦¢₩₹₽฿₫₱₪₴₿"),
        ("＠@", "⊕⊙㊣©®™℠℡℅"),
        ("＃#", "§¶№〒†‡〃㊣①②③④⑤⑥⑦⑧⑨⑩〡〢〣〤〥〦〧〨〩十卄卅ⅠⅡⅢⅣⅤⅥⅦⅧⅨⅩ"),
        ("＆&", "§¶"),
        ("＿_﹏￣", "︴︳﹉﹊﹋﹌▔▁▂▃▄▅▆▇█▏▎▍▌▋▊▉　"),
        ("～~〜", "∼∽˜"),
        ("＾^︿︽↑", "《〈＜⇧⇑√∛∜∠⊥∟⊿∧∨∩∪∅∴∵∫∑∏∂∇∞ΑΒΓΔΕΖΗΘΙΚΛΜΝΞΟΠΡΣΤΥΦΧΨΩαβγδεζηθικλμνξοπρστυφχψω"),
        ("｜|︱↑↓↕←→↔↖↗↘↙‖¦", "∥│┃┌┬┐├┼┤└┴┘═╞╪╡╱╲╳╭╮╰╯⇐⇒⇑⇓⇔⇕⟵⟶⟷"),
        ("＜<〈《‹«←≤", "≦≮≪≲"),
        ("＞>〉》›»→≥", "≧≯≫≳"),
        ("｀`ˋˊ´", "¨¯˘˚¸"),
        ("·‧・•", "◦‣⁃○●◎◉"),
    ] {
        for mark in family.chars() {
            let alternatives = table.entry(mark).or_default();
            for related in family.chars().chain(additional.chars()).filter(|&c| c != mark) {
                alternatives.push(related.to_string());
                if let Some(items) = upstream.get(&related) {
                    alternatives.extend(items.iter().cloned());
                }
            }
        }
    }
    // Some suggestions are emoji. Keep each sequence as one item and append it
    // after the existing symbols so the earlier choices keep their positions.
    for (marks, alternatives) in [
        ("＊*×", &["✳", "✴"][..]),
        ("＊*", &["⭐", "🌟", "✨"]),
        ("！!", &["❗", "❕", "⚠️", "‼️"]),
        ("？?", &["❓", "❔", "🤔"]),
        ("｜|", &["⬆️", "⬇️", "⬅️", "➡️", "↔️", "↕️"]),
        ("＄$", &["💰", "💵", "💴", "💶", "💷"]),
        ("％%", &["🌡️"]),
        ("＃#", &["🔢", "#️⃣"]),
        ("·‧・•", &["🔹", "🔸", "🔺", "🔻"]),
    ] {
        for mark in marks.chars() {
            table.entry(mark).or_default().extend(alternatives.iter().map(|&s| s.to_owned()));
        }
    }
    table
}

impl Engine {
    pub fn set_windows_full_punct(&mut self, mask: u32) {
        self.windows_full_punct_mask = mask;
    }

    pub fn windows_pause_learning(&mut self) {
        self.set_learning(false);
        self.clear_left();
        self.left_fresh = false;
        self.clear_pred();
        self.cands = None;
        self.invalidate();
    }
    pub fn associated_words(&self, prefix: &str) -> Output {
        let candidates = self.lex.windows_associated_words(prefix);
        Output { handled: true, commit: String::new(), preedit: String::new(), cursor_utf16: 0,
            selected: (!candidates.is_empty()).then_some(0), columns: 0, first: 0, total: candidates.len() as u32, vertical: 0, candidates, english_run_utf16_start: 0, english_run_utf16_len: 0,
            active_span_utf16_start: 0, active_span_utf16_len: 0, candidate_keys: 0, user_word_marking: false, user_word_result: None }
    }
    pub fn new_with_personal(data: &Path, layout: Layout, personal: Option<&Path>, packs: u32) -> Result<Engine,EngineError> {
        Engine::new_with_personal_over(data, layout, personal, packs, None, None)
    }
    fn new_with_personal_over(
        data: &Path,
        layout: Layout,
        personal: Option<&Path>,
        packs: u32,
        shared_core: Option<&Lexicon>,
        shared_tables: Option<(Option<Arc<DigitTable>>, Option<Option<Arc<MixedTable>>>, Option<Arc<EnglishTable>>, Option<Arc<AutoTable>>, Option<Arc<WordBoost>>)>,
    ) -> Result<Engine, EngineError> {
        if packs & !PACK_ALL != 0 { return Err(EngineError::LoadFailed); }
        check_boosts_early(data);
        let pack_dir = data.join("packs");
        let lex = if let Some(personal) = personal {
            let (personal_rows, personal_keys) = windows_parse_personal(personal)?;
            let owned_core;
            let core = match shared_core {
                Some(core) => core,
                None => {
                    let built = windows_load_personal_core(data, &personal_rows, &personal_keys)?;
                    // Mapped from a cache file beside the dictionary: no private copy, and a mapped prediction index.
                    owned_core = personal.parent()
                        .and_then(|folder| built.windows_mapped_personal_core(&folder.join(WINDOWS_PERSONAL_CACHE)))
                        .unwrap_or(built);
                    &owned_core
                }
            };
            let lex = if packs != 0 {
                let (pack_text, oov_len) = read_packs_split(&pack_dir, packs).map_err(|_| EngineError::LoadFailed)?;
                let (oov, rest) = pack_text.split_at(oov_len);
                let rest = rest.strip_prefix('\n').filter(|_| !oov.is_empty() && !oov.ends_with('\n')).unwrap_or(rest);
                core.windows_with_personal_layer_parts(
                    &[(oov, crate::OverlayLayer::PackOov), (rest, crate::OverlayLayer::PackOther)],
                    &personal_keys,
                ).map_err(|_| EngineError::LoadFailed)?
            } else {
                core.core_view()
            };
            let protect = std::fs::read_to_string(data.join(RERANK_PROTECT_FILE)).map_err(|_| EngineError::LoadFailed)?;
            Arc::new(lex.with_protected(&protect).map_err(|_| EngineError::LoadFailed)?)
        } else {
            load_lexicon_over(shared_core, data, (packs != 0).then_some((pack_dir.as_path(), packs)), None, true, WINDOWS_ASSET_MODE)
                .map_err(|_| EngineError::LoadFailed)?.0
        };
        let demote = std::fs::read_to_string(data.join("demote.tsv")).map_err(|_| EngineError::LoadFailed)?;
        if !Demote::parse(&demote).is_some_and(|d| d.check(&lex)) { return Err(EngineError::LoadFailed); }
        let mut engine = Engine::with_lexicon(lex, layout);
        engine.asset_mode = WINDOWS_ASSET_MODE;
        engine.data_dir = Some(data.to_path_buf());
        engine.windows_personal_lexicon = personal.is_some();
        engine.windows_resident = true;
        (engine.word_boost_file, engine.word_boost) = load_word_boosts(
            data, (packs != 0).then_some((pack_dir.as_path(), packs)), true,
            shared_tables.as_ref().and_then(|tables| tables.4.as_ref()),
        )
            .map_err(|_| EngineError::LoadFailed)?;
        if let Some((digit_table, mixed, en_table, auto_table, _)) = shared_tables {
            engine.digit_table = digit_table;
            match mixed {
                Some(table) => engine.mixed = table,
                None => if let Ok(text) = std::fs::read_to_string(data.join("mixed-words.tsv")) { engine.set_mixed_words(&text); }
            }
            engine.en_table = en_table;
            engine.auto_table = auto_table;
        } else {
            engine.digit_table = windows_digit_table(data);
            engine.auto_table = load_auto_table_mode(data, WINDOWS_ASSET_MODE)?;
            if let Ok(text) = std::fs::read_to_string(data.join("mixed-words.tsv")) { engine.set_mixed_words(&text); }
            match std::fs::read_to_string(data.join("english-next.tsv")) {
                Ok(text) => engine.en_table = Some(Arc::new(EnglishTable::parse(&text).map_err(|_| EngineError::LoadFailed)?)),
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
                Err(_) => return Err(EngineError::LoadFailed),
            }
        }
        Ok(engine)
    }
    pub fn is_prediction_row(&self) -> bool { self.cands.is_none() && !self.pred.is_empty() }
    pub fn candidate_reading(&self) -> String {
        let Some(cands) = &self.cands else { return String::new() };
        let Some(item) = cands.list.get(cands.sel) else { return String::new() };
        // A mixed word spans an English token, which has no reading.
        if cands.mixed.as_ref() == Some(item) { return String::new(); }
        let (start,end) = self.cand_span(cands.anchor_start, item.1);
        if (start..end).any(|index| self.is_punct(index)) { return String::new(); }
        self.syls[start..end].concat()
    }
    pub fn commit_candidate_reading(&mut self) -> Output {
        let reading = self.candidate_reading();
        if reading.is_empty() { return self.view(false,String::new()); }
        let cands = self.cands.as_ref().unwrap();
        let (start,end) = self.cand_span(cands.anchor_start, cands.list[cands.sel].1);
        let before = (0..start).map(|i| self.token_width(i)).sum::<usize>();
        let after = (0..end).map(|i| self.token_width(i)).sum::<usize>();
        let commit = self.display.chars().take(before).collect::<String>() + &reading + &self.display.chars().skip(after).collect::<String>();
        self.clear_all(); self.view(true,commit)
    }
    /// Windows items on a lexicon window upstream just opened: the typed reading as the last item (a lexicon row
    /// that is only the reading is then left out) and, with raw-key mixing, the original letters after the
    /// selection. Windows built from a prediction row, English, digit or punctuation windows keep upstream's list
    /// (their indexes carry meaning).
    fn decorate_windows_candidates(&mut self) {
        let Some(mut cands) = self.cands.take() else { return };
        let plain = cands.short.is_none() && cands.zh.is_none() && cands.dalt.is_none() && cands.mixed.is_none()
            && cands.rows.is_empty() && !cands.list.is_empty();
        // A confirmed word put first keeps the original letters over the span of the item it displaced.
        let preferred = cands.list.first().is_some_and(|(word, length)| {
            let (start, end) = self.cand_span(cands.anchor_start, *length);
            self.syls.get(start..end).is_some_and(|reading| self.windows_confirmed.has(reading, word))
        });
        let length = cands.list.get(usize::from(preferred)).or(cands.list.first()).map_or(0, |item| item.1);
        let (start,end) = self.cand_span(cands.anchor_start, length);
        if !plain || end > self.syls.len() || start >= end {
            self.add_number_key_outputs(&mut cands);
            self.cands = Some(cands);
            return;
        }
        if (start..end).any(|index| self.is_punct(index)) {
            // Upstream has already placed the literal and any width alternative.
            // Add our table only to a plain, explicitly opened punctuation list.
            let alternatives = if self.key_scheme == 1 && self.windows_punct_enabled && end == start + 1 {
                match self.syls[start].strip_prefix(PUNCT_PREFIX).map(str::as_bytes) {
                    Some([mark]) if mark.is_ascii_punctuation() => self.punct.get(&char::from(*mark)),
                    _ => None,
                }
            } else {
                None
            };
            if let Some(alternatives) = alternatives {
                let mut listed: HashSet<_> = cands.list.iter().map(|(word, _)| word.as_str()).collect();
                let additional: Vec<_> = alternatives.iter()
                    .filter(|word| listed.insert(word.as_str()))
                    .map(|word| (word.clone(), 1))
                    .collect();
                cands.list.extend(additional);
            }
            self.add_number_key_outputs(&mut cands);
            self.cands = Some(cands);
            return;
        }
        let reading_item = self.windows_reading_item || !self.space_inputs_zhuyin;
        if reading_item {
            let keep: Vec<bool> = cands.list.iter().map(|(word,_)| !windows_reading_text(word)).collect();
            retain_with_alt(&mut cands, &keep);
        }
        if self.mixed_input {
            let original: Option<Vec<_>> = (start..end).map(|i| self.typed_literals.get(&i).cloned()).collect();
            if let Some(original) = original {
                let text = original.concat();
                let index = (cands.sel + 1 + usize::from(preferred)).min(cands.list.len());
                insert_with_alt(&mut cands, index, (text.clone(),length));
                cands.literals.insert(index,WindowsLiteralCandidate { text,start,end });
            }
        }
        if reading_item {
            let text = self.syls[start..end].concat();
            let index = cands.list.len();
            insert_with_alt(&mut cands, index, (text.clone(),length));
            cands.literals.insert(index,WindowsLiteralCandidate { text,start,end });
        }
        self.add_number_key_outputs(&mut cands);
        self.cands = (!cands.list.is_empty()).then_some(cands);
    }

    /// A number-row key's digit, Zhuyin or tone, and Shift symbol belong in the same one-unit list.
    fn add_number_key_outputs(&self, cands: &mut Cands) {
        if self.ascii || self.key_scheme != 1 || !self.windows_punct_enabled {
            return;
        }
        let Some(shown) = self.candidate_number_key_char(cands) else { return };
        let Some(key) = self.number_key_of_char(shown) else { return };
        for word in self.number_key_outputs(key) {
            if cands.list.iter().any(|(listed, _)| *listed == word) {
                continue;
            }
            let at = cands.list.len();
            insert_with_alt(cands, at, (word, 1));
        }
    }

    /// The one character this candidate list edits, when it is a number-row key's digit, Zhuyin, tone or Shift symbol.
    fn candidate_number_key_char(&self, cands: &Cands) -> Option<char> {
        let rest = cands.rows.len().min(cands.list.len());
        if cands.list[rest..].iter().any(|(_, length)| *length != 1) {
            return None;
        }
        if self.syls.is_empty() {
            if self.drun.is_some() {
                return None;
            }
            let pending = self.pending();
            let ch = single_char(&pending)?;
            return self.number_key_of_char(ch).map(|_| ch);
        }
        // Scheme 1 highlights the character at the cursor. Left moves onto that
        // character before Down, so the list belongs to the anchor, not the
        // character that happens to sit immediately before the cursor.
        let index = cands.anchor_start.unwrap_or_else(|| self.cursor.saturating_sub(1));
        let ch = self.one_char_token(index)?;
        self.number_key_of_char(ch).map(|_| ch)
    }

    fn one_char_token(&self, index: usize) -> Option<char> {
        let text = if self.is_punct(index) {
            self.syls[index].strip_prefix(PUNCT_PREFIX)?
        } else {
            self.syls[index].as_str()
        };
        single_char(text)
    }

    fn number_key_of_char(&self, ch: char) -> Option<char> {
        if ch.is_ascii_digit() {
            return Some(ch);
        }
        if ('０'..='９').contains(&ch) {
            return char::from_u32(u32::from(b'0') + (u32::from(ch) - u32::from('０')));
        }
        for key in ['1', '2', '3', '4', '5', '6', '7', '8', '9', '0'] {
            if self.layout.symbol_of(key).is_some_and(|(_, symbol)| symbol == ch) || self.layout.key_tone_mark(key) == Some(ch) {
                return Some(key);
            }
            if let Some(entry) = HALF_PUNCT_SHIFT.iter().find(|entry| entry.keycap == key) {
                let full = if self.punct_layout == 1 { entry.full1 } else { entry.full0 };
                if entry.ascii == ch || full.chars().eq([ch]) {
                    return Some(key);
                }
            }
        }
        None
    }

    fn number_key_outputs(&self, key: char) -> Vec<String> {
        let mut outputs = vec![key.to_string()];
        if let Some((_, symbol)) = self.layout.symbol_of(key) {
            outputs.push(symbol.to_string());
        }
        if let Some(mark) = self.layout.key_tone_mark(key) {
            outputs.push(mark.to_string());
        }
        if let Some(entry) = HALF_PUNCT_SHIFT.iter().find(|entry| entry.keycap == key) {
            outputs.push(entry.ascii.to_string());
            let full = if self.punct_layout == 1 { entry.full1 } else { entry.full0 };
            outputs.push(full.to_string());
        }
        outputs
    }
}
fn single_char(text: &str) -> Option<char> {
    let mut chars = text.chars();
    let ch = chars.next()?;
    chars.next().is_none().then_some(ch)
}
fn retain_with_alt(cands: &mut Cands, keep: &[bool]) {
    let mut alt = HashMap::new();
    let mut next = 0;
    let list = std::mem::take(&mut cands.list);
    for (i, item) in list.into_iter().enumerate() {
        if !keep[i] { continue; }
        if let Some(reading) = cands.alt.remove(&i) { alt.insert(next, reading); }
        cands.list.push(item);
        next += 1;
    }
    cands.alt = alt;
}
fn insert_with_alt(cands: &mut Cands, index: usize, item: (String,usize)) {
    cands.list.insert(index, item);
    cands.alt = std::mem::take(&mut cands.alt).into_iter().map(|(i, reading)| (if i >= index { i + 1 } else { i }, reading)).collect();
}
/// The optional digit count table, read as upstream `new_with_packs` reads it (digits.md A.3.2):
/// missing or malformed leaves the digit layer off.
fn windows_digit_table(data: &Path) -> Option<Arc<DigitTable>> {
    std::fs::read_to_string(data.join("digits.tsv")).ok().and_then(|t| DigitTable::parse(&t)).map(Arc::new)
}
fn windows_parse_personal(
    personal: &Path,
) -> Result<(Vec<(String, String, f64)>, HashMap<String, std::collections::HashSet<String>>), EngineError> {
    let personal_text = std::fs::read_to_string(personal).map_err(|_| EngineError::LoadFailed)?;
    let mut rows = Vec::new();
    let mut keys: HashMap<String, std::collections::HashSet<String>> = HashMap::new();
    for line in personal_text.lines() {
        if matches!(line.chars().next(), Some('#') | Some('_')) {
            continue;
        }
        let mut fields = line.split_whitespace();
        let (Some(reading), Some(word), Some(score), None) = (fields.next(), fields.next(), fields.next(), fields.next()) else {
            continue;
        };
        if word.chars().count() != reading.split('-').count() {
            continue;
        }
        let score = score.parse::<f64>().map_err(|_| EngineError::LoadFailed)?;
        keys.entry(reading.to_owned()).or_default().insert(word.to_owned());
        rows.push((reading.to_owned(), word.to_owned(), score));
    }
    Ok((rows, keys))
}
/// The folder beside a personal dictionary that holds its mapped lexicon core and prediction index.
pub const WINDOWS_PERSONAL_CACHE: &str = "lexicon-cache";
fn windows_load_personal_core(
    data: &Path,
    personal_rows: &[(String, String, f64)],
    personal_keys: &HashMap<String, std::collections::HashSet<String>>,
) -> Result<Lexicon, EngineError> {
    let mut personal_sources: HashMap<String, u8> = personal_rows.iter().map(|(_, word, _)| (word.clone(), 0u8)).collect();
    let replaced = |r: &str, w: &str| personal_keys.get(r).is_some_and(|words| words.contains(w));
    let mut builder = crate::Builder::default();
    stream_lines(data.join("bopomola-data.txt"), LoadSource::DataDir, |line| {
        if !matches!(line.chars().next(), Some('#') | Some('_')) {
            let mut fields = line.split_whitespace();
            if let (Some(reading), Some(word), Some(_), None) = (fields.next(), fields.next(), fields.next(), fields.next()) {
                if word.chars().count() == reading.split('-').count() {
                    if let Some(source) = personal_sources.get_mut(word) { *source |= crate::SRC_BASE; }
                    if replaced(reading, word) { return; }
                }
            }
        }
        builder.feed_base_line(line);
    }).map_err(|_| EngineError::LoadFailed)?;
    for (reading, word, score) in personal_rows {
        if personal_sources.get(word).copied().unwrap_or(0) & crate::SRC_BASE != 0 {
            builder.windows_push_personal(reading, word, *score, crate::SRC_BASE);
        }
    }
    builder.finish_base();
    let non_base_start = builder.windows_raw_len();
    for (reading, word, score) in personal_rows {
        if personal_sources.get(word).copied().unwrap_or(0) & crate::SRC_BASE == 0 {
            builder.windows_push_personal(reading, word, *score, 0);
        }
    }
    let non_base_end = builder.windows_raw_len();
    builder.windows_mark_personal_base_end();
    // Keep upstream layer flags even when a personal score replaces a row.
    // The colloquial k term still uses membership of the shipped base/overlay.
    for (file, layer) in [
        ("overlay-add.tsv", crate::OverlayLayer::Overlay),
        ("sandhi-add.tsv", crate::OverlayLayer::Sandhi),
        (NAMES_FILE, crate::OverlayLayer::Names),
    ] {
        stream_lines(data.join(file), LoadSource::DataDir, |line| {
            if let Some((reading, word, _, tag)) = crate::overlay_row(line) {
                if layer == crate::OverlayLayer::Overlay {
                    if let Some(source) = personal_sources.get_mut(word) { *source |= crate::SRC_OVL_PACK; }
                }
                if replaced(reading, word) {
                    if tag == "manual" { builder.windows_push_manual(word, reading); }
                    return;
                }
            }
            builder.feed_overlay_line(line, layer);
        }).map_err(|_| EngineError::LoadFailed)?;
    }
    for index in non_base_start..non_base_end {
        let src = personal_sources.get(builder.windows_raw_word(index)).copied().unwrap_or(0);
        builder.windows_set_src(index, src);
    }
    let variants = VariantOrder::parse(&std::fs::read_to_string(data.join(VARIANT_ORDER_FILE)).map_err(|_| EngineError::LoadFailed)?).map_err(|_| EngineError::LoadFailed)?;
    builder.finish(Some(&variants), crate::apply_variant_order).map_err(|_| EngineError::LoadFailed)
}
#[cfg(test)]
mod windows_privacy_tests {
    use super::*;
    #[test]
    fn pause_drops_context_pending_learning_and_row_metadata_without_losing_text() {
        let lex = Arc::new(Lexicon::parse("ㄋㄧˇ 你 -1\nㄋㄧˇ 妳 -2\n").unwrap());
        let mut e = Engine::with_lexicon(lex, Layout::Standard);
        e.set_windows_input_options(0);e.set_learning(true);
        e.set_left_context("隔離前文隔離前文");
        for ch in "su3".chars() { e.key(Key::ch(ch,0)).unwrap(); }
        assert!(!e.left.is_empty() && e.recur.len()>0);
        e.open_candidates_with_anchor(vec![Pred{word:"妳".into(),reading:vec!["ㄋㄧˇ".into()],start:0,key:"前文".into(),weight:1.0,from_next:false}], None, None);
        assert!(!e.cands.as_ref().unwrap().rows.is_empty());
        let shown=e.display.clone();
        e.windows_pause_learning();
        assert_eq!(e.display,shown);
        assert!(e.cands.is_none()&&e.pred.is_empty());
        assert!(e.left.is_empty()&&e.left_full.is_empty()&&!e.left_cut&&!e.left_fresh&&e.recur.len()==0);
        assert!(!e.learning && e.fixed.iter().all(|f|f.pre.is_none()&&f.displaced_new.is_empty()));
        assert!(e.rerank_job.is_none()&&e.windows_learning_prefix.is_none());
        e.key(Key::new(KeyKind::Enter)).unwrap();
        assert!(e.learner.records().is_empty());
    }
}

#[cfg(test)]
mod personal_lexicon_tests {
    use super::*;
    #[test]
    fn personal_duplicates_replace_only_the_same_pair_and_keep_layer_metadata() {
        let dir = std::env::temp_dir().join(format!("shanjie-personal-overlap-{}",std::process::id()));
        std::fs::create_dir_all(dir.join("packs")).unwrap();
        std::fs::write(dir.join("bopomola-data.txt"), "ㄨㄛˇ 我 -8\nㄋㄧˇ 你 -8\n").unwrap();
        std::fs::write(dir.join("overlay-add.tsv"), "ㄏㄠˇ\t好\t-8\tmanual\nㄓㄨˋ\t著\t-8\tmanual\nㄓㄜ˙\t著\t-9\tmanual\n").unwrap();
        std::fs::write(dir.join("sandhi-add.tsv"), "ㄧ\t一\t-8\tsandhi\n").unwrap();
        std::fs::write(dir.join("names-add.tsv"), "ㄌㄧˇ\t李\t-8\tnames\n").unwrap();
        std::fs::write(dir.join("packs/acg-add.tsv"), "ㄇㄧˇ-ㄎㄚ\t米卡\t-8\tacg\n").unwrap();
        std::fs::write(dir.join("packs/it-add.tsv"), "ㄉㄧㄢˋ-ㄋㄠˇ\t電腦\t-8\tit\n").unwrap();
        std::fs::write(dir.join("packs/quotes-add.tsv"), "ㄋㄧˇ-ㄏㄠˇ\t你好\t-8\tquotes\n").unwrap();
        std::fs::write(dir.join("demote.tsv"), "").unwrap();
        for name in ["variant-order.tsv", "rerank-protect.tsv", "std-exempt.tsv"] { std::fs::write(dir.join(name), "").unwrap(); }
        let personal = dir.join("dictionary.tsv");
        let rows = "ㄨㄛˇ 我 -1\nㄏㄠˇ 好 -1\nㄧ 一 -1\nㄌㄧˇ 李 -1\nㄇㄧˇ-ㄎㄚ 米卡 -1\nㄉㄧㄢˋ-ㄋㄠˇ 電腦 -1\nㄋㄧˇ-ㄏㄠˇ 你好 -1\nㄓㄨˋ 著 -1\n";
        std::fs::write(&personal, rows).unwrap();
        let base_engine = Engine::new_with_personal(&dir,Layout::Standard,Some(&personal),0).unwrap();
        for packs in (0..=PACK_ALL).filter(|mask| mask & !PACK_ALL == 0) {
            for _ in 0..2 {
                let e = Engine::new_with_personal(&dir,Layout::Standard,Some(&personal),packs).unwrap();
                assert!(e.lex.same_core(&base_engine.lex), "packs={packs} should share personal core");
                for (r,w) in [("ㄨㄛˇ","我"),("ㄏㄠˇ","好"),("ㄧ","一"),("ㄌㄧˇ","李"),("ㄇㄧˇ-ㄎㄚ","米卡"),("ㄉㄧㄢˋ-ㄋㄠˇ","電腦"),("ㄋㄧˇ-ㄏㄠˇ","你好"),("ㄓㄨˋ","著")] {
                    let key: Vec<_> = r.split('-').map(str::to_owned).collect();
                    let entries: Vec<_> = e.lex.entries(&key).into_iter().filter(|item| item.0==w).collect();
                    assert_eq!(entries,[(w.into(),-1.0)],"packs={packs} reading={r}");
                }
                assert!(e.lex.manual().iter().any(|(w,r)| w==['好'] && r==["ㄏㄠˇ"]));
                assert!(e.lex.manual().iter().any(|(w,r)| w==['著'] && r==["ㄓㄜ˙"]));
                assert!(!e.lex.is_overlay_only("我"));
                assert!(!e.lex.is_overlay_only("一"));
                assert!(!e.lex.is_overlay_only("李"));
                assert!(e.lex.is_overlay_only("好") && e.lex.is_overlay_only("著"));
                assert_eq!(e.lex.is_overlay_only("米卡"), packs & PACK_ACG != 0);
                assert_eq!(e.lex.is_overlay_only("電腦"), packs & PACK_IT != 0);
                if packs & PACK_ACG != 0 { assert!(e.lex.layer_stats().0 > 0); }
            }
        }
        assert_eq!(std::fs::read_to_string(personal).unwrap(),rows);
    }
    #[test]
    fn personal_lexicon_keeps_the_names_layer() {
        let dir = std::env::temp_dir().join(format!("shanjie-names-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("bopomola-data.txt"), "ㄨㄛˇ 我 -1.0\n").unwrap();
        std::fs::write(dir.join("overlay-add.tsv"), "").unwrap();
        std::fs::write(dir.join("sandhi-add.tsv"), "").unwrap();
        std::fs::write(dir.join("names-add.tsv"), "ㄊㄞˊ-ㄨㄢ-ㄧˋ-ㄉㄚˋ\t臺灣藝大\t-4.6\tnames\n").unwrap();
        std::fs::write(dir.join("demote.tsv"), "").unwrap();
        for name in ["variant-order.tsv", "rerank-protect.tsv", "std-exempt.tsv"] { std::fs::write(dir.join(name), "").unwrap(); }
        let personal = dir.join("dictionary.tsv");
        std::fs::write(&personal, "ㄋㄧˇ 你 -1.0\n").unwrap();
        let plain = Engine::new(&dir, Layout::Standard).unwrap();
        let with_personal = Engine::new_with_personal(&dir, Layout::Standard, Some(&personal), 0).unwrap();
        assert_eq!(plain.associated_words("臺灣藝").candidates, ["大"]);
        assert_eq!(with_personal.associated_words("臺灣藝").candidates, ["大"]);
        std::fs::remove_dir_all(&dir).ok();
    }
    #[test]
    fn acg_pack_loads_with_and_without_a_personal_dictionary() {
        let dir = std::env::temp_dir().join(format!("shanjie-pack-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("packs")).unwrap();
        std::fs::write(dir.join("bopomola-data.txt"), "ㄨㄛˇ 我 -1.0\n").unwrap();
        for name in ["overlay-add.tsv", "sandhi-add.tsv", "names-add.tsv", "demote.tsv"] { std::fs::write(dir.join(name), "").unwrap(); }
        std::fs::write(dir.join("packs/acg-add.tsv"), "ㄇㄧˇ-ㄎㄚ-ㄕㄚ\t米卡莎\t-4.6\tacg\n").unwrap();
        for name in ["variant-order.tsv", "rerank-protect.tsv", "std-exempt.tsv"] { std::fs::write(dir.join(name), "").unwrap(); }
        let personal = dir.join("dictionary.tsv");
        std::fs::write(&personal, "ㄋㄧˇ 你 -1.0\n").unwrap();
        for source in [None, Some(personal.as_path())] {
            // The second iteration of each pair is served from the resident cache.
            let off = Engine::new_with_personal(&dir, Layout::Standard, source, 0).unwrap();
            assert!(off.associated_words("米卡").candidates.is_empty());
            assert_eq!(off.lex.layer_stats().0, 0);
            let first_on = Engine::new_with_personal(&dir, Layout::Standard, source, PACK_ACG).unwrap();
            let second_on = Engine::new_with_personal(&dir, Layout::Standard, source, PACK_ACG).unwrap();
            assert!(first_on.lex.same_core(&off.lex));
            assert!(Arc::ptr_eq(&first_on.lex, &second_on.lex));
            assert_eq!(first_on.associated_words("米卡").candidates, ["莎"]);
            assert_eq!(second_on.associated_words("米卡").candidates, ["莎"]);
            assert!(first_on.lex.layer_stats().0 > 0);
        }
        assert!(Engine::new_with_personal(&dir, Layout::Standard, None, !PACK_ALL).is_err());
        std::fs::remove_dir_all(&dir).ok();
    }
    #[test]
    fn digit_table_loads_on_every_lexicon_path() {
        let dir = std::env::temp_dir().join(format!("shanjie-digits-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("bopomola-data.txt"), "ㄨㄛˇ 我 -1.0\n").unwrap();
        for name in ["overlay-add.tsv", "sandhi-add.tsv", "names-add.tsv", "demote.tsv"] { std::fs::write(dir.join(name), "").unwrap(); }
        for name in ["variant-order.tsv", "rerank-protect.tsv", "std-exempt.tsv"] { std::fs::write(dir.join(name), "").unwrap(); }
        let personal = dir.join("dictionary.tsv");
        std::fs::write(&personal, "ㄋㄧˇ 你 -1.0\n").unwrap();
        for source in [None, Some(personal.as_path())] {
            assert!(Engine::new_with_personal(&dir, Layout::Standard, source, 0).unwrap().digit_table.is_none(), "no table: digits stay off");
        }
        let mut table = String::from("T\t1000\nN\t100\nS\t10\nD\t<s>\t5\t100\n");
        for k in 1..=9 { table += &format!("L\t{k}\t10\n"); }
        table += "L\t10+\t10\n";
        for c in "0123456789./-".chars() { table += &format!("C\t{c}\t10\n"); }
        std::fs::write(dir.join("digits.tsv"), table).unwrap();
        for source in [None, Some(personal.as_path())] {
            // The second engine of each pair comes from the resident cache.
            for _ in 0..2 {
                assert!(Engine::new_with_personal(&dir, Layout::Standard, source, 0).unwrap().digit_table.is_some(), "personal={}", source.is_some());
            }
        }
        std::fs::remove_dir_all(&dir).ok();
    }
}
