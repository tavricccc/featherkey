const SHIFTED: [(char, char); 10] = [
    ('1', '!'),
    ('2', '@'),
    ('3', '#'),
    ('4', '$'),
    ('5', '%'),
    ('6', '^'),
    ('7', '&'),
    ('8', '*'),
    ('9', '('),
    ('0', ')'),
];
const FULL_WIDTH: [char; 10] = ['！', '＠', '＃', '＄', '％', '＾', '＆', '＊', '（', '）'];

fn number_row_lexicon() -> Arc<Lexicon> {
    Arc::new(Lexicon::parse("ㄅ ㄅ -1\nㄉ ㄉ -1\nㄓ 之 -1\nㄚ 啊 -1\nㄞ 哀 -1\nㄢ 安 -1\nㄣ 恩 -1\nㄦ 二 -1\nㄆ ㄆ -1\nㄊ ㄊ -1\nㄍ ㄍ -1\nㄐ ㄐ -1\nㄔ ㄔ -1\nㄗ ㄗ -1\nㄧ ㄧ -1\nㄨ ㄨ -1\nㄩ ㄩ -1\nㄛ ㄛ -1\nㄜ ㄜ -1\nㄝ ㄝ -1\nㄟ ㄟ -1\nㄠ ㄠ -1\nㄡ ㄡ -1\nㄤ ㄤ -1\nㄥ ㄥ -1\n").unwrap())
}
#[test]
fn mixed_number_row_down_lists_each_keys_reading_and_symbol() {
    let lex = number_row_lexicon();
    for (layout, name) in [(Layout::Standard, "standard"), (Layout::Eten, "eten")] {
        let mut engine = Engine::with_lexicon(Arc::clone(&lex), layout);
        engine.set_mixed_input(true);
        engine.set_windows_input_options((1 << 23) | (1 << 24));
        engine.set_key_scheme(1).unwrap();
        for ((key, symbol), full) in SHIFTED.into_iter().zip(FULL_WIDTH) {
            engine.reset(ResetMode::Discard);
            let typed = engine.key(Key::ch(key, 0)).unwrap();
            let reading = layout
                .symbol_of(key)
                .map(|(_, s)| s.to_string())
                .or_else(|| {
                    ['ˊ', 'ˇ', 'ˋ', '˙']
                        .into_iter()
                        .find(|mark| layout.key_of_tone(*mark) == Some(key))
                        .map(|mark| mark.to_string())
                });
            if layout.symbol_of(key).is_some() {
                assert!(
                    engine.is_mixed_hint(),
                    "{name} {key} opened a candidate window before Down: {:?}",
                    typed.candidates
                );
            }
            let mut opened = engine.key(Key::new(KeyKind::Down)).unwrap();
            let mut listed = opened.candidates.clone();
            while (opened.first as usize + opened.candidates.len()) < opened.total as usize {
                opened = engine.page(1).unwrap().unwrap();
                listed.extend(opened.candidates.iter().cloned());
            }
            let label = format!("{name} {key} preedit={} down={listed:?}", typed.preedit);
            for want in [
                key.to_string(),
                reading.unwrap_or_default(),
                symbol.to_string(),
                full.to_string(),
            ] {
                if want.is_empty() {
                    continue;
                }
                assert!(
                    listed.iter().any(|word| word == &want),
                    "{label} missing {want}"
                );
            }
        }
        engine.reset(ResetMode::Discard);
        engine.key(Key::ch('8', 0)).unwrap();
        assert_eq!(
            engine.key(Key::ch('u', 0)).unwrap().preedit,
            "8u",
            "{name} keeps composing"
        );
        engine.reset(ResetMode::Discard);
        engine.key(Key::ch('8', 0)).unwrap();
        let opened = engine.key(Key::new(KeyKind::Down)).unwrap();
        let star = opened
            .candidates
            .iter()
            .position(|word| word == "*")
            .unwrap();
        assert_eq!(engine.pick(star).unwrap().unwrap().preedit, "*");
        // A letter key is not on the number row: Down keeps its Zhuyin so the reading can be finished.
        engine.reset(ResetMode::Discard);
        let letter = layout.key_of_symbol('ㄧ').unwrap();
        engine.key(Key::ch(letter, 0)).unwrap();
        assert_eq!(
            engine.key(Key::new(KeyKind::Down)).unwrap().preedit,
            "ㄧ",
            "{name} {letter} stays Zhuyin on Down"
        );
    }
}

#[test]
fn mixed_number_row_left_then_down_lists_the_highlighted_keys_outputs() {
    let lex = number_row_lexicon();
    for (layout, name) in [(Layout::Standard, "standard"), (Layout::Eten, "eten")] {
        let mut engine = Engine::with_lexicon(Arc::clone(&lex), layout);
        engine.set_mixed_input(true);
        engine.set_windows_input_options((1 << 23) | (1 << 24));
        engine.set_key_scheme(1).unwrap();
        for ((key, symbol), full) in SHIFTED.into_iter().zip(FULL_WIDTH) {
            engine.reset(ResetMode::Discard);
            engine.key(Key::ch(key, 0)).unwrap();
            let highlighted = engine.key(Key::new(KeyKind::Left)).unwrap();
            assert_eq!(
                highlighted.cursor_utf16, 0,
                "{name} {key} moves onto the character"
            );
            assert!(
                highlighted.candidates.is_empty() || engine.is_mixed_hint(),
                "{name} {key} opened a window on Left: {:?}",
                highlighted.candidates
            );
            let mut opened = engine.key(Key::new(KeyKind::Down)).unwrap();
            let mut listed = opened.candidates.clone();
            while (opened.first as usize + opened.candidates.len()) < opened.total as usize {
                opened = engine.page(1).unwrap().unwrap();
                listed.extend(opened.candidates.iter().cloned());
            }
            let reading = layout
                .symbol_of(key)
                .map(|(_, s)| s.to_string())
                .or_else(|| {
                    ['ˊ', 'ˇ', 'ˋ', '˙']
                        .into_iter()
                        .find(|mark| layout.key_of_tone(*mark) == Some(key))
                        .map(|mark| mark.to_string())
                });
            let label = format!("{name} {key} highlighted down={listed:?}");
            for want in [
                key.to_string(),
                reading.unwrap_or_default(),
                symbol.to_string(),
                full.to_string(),
            ] {
                if want.is_empty() {
                    continue;
                }
                assert!(
                    listed.iter().any(|word| word == &want),
                    "{label} missing {want}"
                );
            }
        }
        engine.reset(ResetMode::Discard);
        engine.key(Key::ch('8', 0)).unwrap();
        engine.key(Key::new(KeyKind::Left)).unwrap();
        engine.key(Key::new(KeyKind::End)).unwrap();
        engine.insert_windows_punctuation("你").unwrap();
        engine.key(Key::new(KeyKind::Left)).unwrap();
        let highlighted = engine.key(Key::new(KeyKind::Left)).unwrap();
        assert_eq!(
            highlighted.cursor_utf16, 0,
            "{name} highlights 8 with 你 after it"
        );
        let opened = engine.key(Key::new(KeyKind::Down)).unwrap();
        let reading = layout.symbol_of('8').unwrap().1.to_string();
        for want in ["8", "８", reading.as_str(), "*", "＊"] {
            assert!(
                opened.candidates.iter().any(|word| word == want),
                "{name} middle highlight {:?} missing {want}",
                opened.candidates
            );
        }
    }
}
