#[test]
fn restored_symbol_candidates_are_editable_in_both_schemes() {
    use shanjie_core::ffi::ShanjieKey;
    use shanjie_shell::{input::Special, profile::Document};

    let prefs = Document::parse("[shortcuts]\nbackquote_symbols=1\n").unwrap();
    let lex = Arc::new(Lexicon::parse("ㄋㄧˇ 你 -1\n").unwrap());
    for layout in [Layout::Standard, Layout::Eten] {
        for scheme in [0, 1] {
            let mut engine = Engine::with_lexicon(Arc::clone(&lex), layout);
            engine.set_windows_input_options(0);
            engine.set_key_scheme(scheme).unwrap();

            for (keycap, modifiers, mark, alternative) in [
                ('\\', MOD_SHIFT, "｜", "↕"),
                ('8', MOD_SHIFT, "＊", "※"),
                ('8', MOD_SHIFT, "＊", "★"),
                ('8', MOD_SHIFT, "＊", "☆"),
                ('-', 0, "－", "→"),
                ('/', 0, "／", "↙"),
                ('\\', 0, "、", "↖"),
                ('.', 0, "。", "……"),
                ('[', 0, "「", "［"),
                ('9', 0, "（", "｛"),
                ('/', MOD_SHIFT, "？", "﹖"),
                ('1', MOD_SHIFT, "！", "﹗"),
                ('1', MOD_SHIFT, "！", "⚠️"),
                ('2', MOD_SHIFT, "＠", "⊙"),
                ('=', MOD_SHIFT, "＋", "﹢"),
                ('4', MOD_SHIFT, "＄", "￡"),
                ('5', MOD_SHIFT, "％", "℃"),
            ] {
                // Use the same backquote mapping and editable insertion as the Windows shell.
                let mut special = Special::default();
                special.key(
                    ShanjieKey {
                        kind: 1,
                        ch: 96,
                        modifiers: 0,
                    },
                    &prefs,
                );
                let symbol = special.key(
                    ShanjieKey {
                        kind: 1,
                        ch: keycap as u32,
                        modifiers,
                    },
                    &prefs,
                );
                assert_eq!(symbol.preedit, mark);
                let inserted = engine.insert_windows_punctuation(&symbol.preedit).unwrap();
                assert_eq!(inserted.preedit, mark);
                assert!(inserted.commit.is_empty());

                let opened = engine.key(Key::new(KeyKind::Down)).unwrap();
                assert_eq!(opened.candidates.first().map(String::as_str), Some(mark));
                if alternative == "⚠️" {
                    assert_eq!(
                        opened.candidates,
                        ["！", "!", "﹗", "¡", "‼", "❗", "❕", "⚠️", "‼️"]
                    );
                }
                let index = opened
                    .candidates
                    .iter()
                    .position(|item| item == alternative)
                    .unwrap_or_else(|| {
                        panic!(
                            "scheme {scheme}, {mark}: missing {alternative} in {:?}",
                            opened.candidates
                        )
                    });
                assert_eq!(engine.pick(index).unwrap().unwrap().preedit, alternative);
                assert_eq!(
                    engine.key(Key::new(KeyKind::Enter)).unwrap().commit,
                    alternative
                );
            }

            check_symbol_pages(&mut engine);
        }
    }
}

fn check_symbol_pages(engine: &mut Engine) {
    engine.insert_windows_punctuation("｜").unwrap();
    let first_page = engine.key(Key::new(KeyKind::Down)).unwrap();
    assert_eq!(
        first_page
            .candidates
            .iter()
            .filter(|item| *item == "｜")
            .count(),
        1
    );
    let second_page = engine.page(1).unwrap().unwrap();
    assert!(second_page.candidates.iter().any(|item| item == "↘"));
    assert_eq!(
        engine.page(-1).unwrap().unwrap().candidates,
        first_page.candidates
    );
    engine.reset(ResetMode::Discard);

    engine.insert_windows_punctuation("。").unwrap();
    let cjk_period = engine.key(Key::new(KeyKind::Down)).unwrap();
    assert!(cjk_period.candidates.iter().any(|item| item == "·"));
    engine.reset(ResetMode::Discard);

    assert!(engine.set_punctuation("｜\t║"));
    engine.set_windows_input_options(0);
    engine.insert_windows_punctuation("｜").unwrap();
    assert_eq!(
        engine.key(Key::new(KeyKind::Down)).unwrap().candidates,
        ["｜", "║"]
    );
}
#[test]
fn restored_symbol_candidates_enter_the_composition_from_an_idle_key() {
    let lex = Arc::new(Lexicon::parse("ㄋㄧˇ 你 -1\n").unwrap());
    let mut upstream = Engine::with_lexicon(Arc::clone(&lex), Layout::Standard);
    upstream.set_key_scheme(1).unwrap();
    let passed = upstream.key(Key::ch('\\', 0)).unwrap();
    assert!(
        !passed.handled && passed.preedit.is_empty() && passed.commit.is_empty(),
        "upstream K8 still passes the key on"
    );

    let mut engine = Engine::with_lexicon(lex, Layout::Standard);
    engine.set_windows_input_options(0);
    engine.set_key_scheme(1).unwrap();
    for key in [Key::ch('\\', 0), Key::ch('8', MOD_SHIFT), Key::ch('=', 0)] {
        let passed = engine.key(key).unwrap();
        assert!(
            !passed.handled && passed.preedit.is_empty() && passed.commit.is_empty(),
            "an explicit opt-out follows upstream K8"
        );
    }
    engine.set_windows_input_options(1 << 28);

    check_idle_alternatives(&mut engine);
    engine.reset(ResetMode::Discard);
    assert_eq!(
        engine.key(Key::ch('-', 0)).unwrap().preedit,
        "ㄦ",
        "the main-keyboard minus stays Zhuyin"
    );

    for (mark, full, alternative) in [("-", "－", "→"), ("/", "／", "↗")] {
        engine.reset(ResetMode::Discard);
        engine.insert_windows_punctuation("。").unwrap();
        assert_eq!(
            engine.insert_windows_punctuation(mark).unwrap().preedit,
            format!("。{mark}")
        );
        let opened = engine.key(Key::new(KeyKind::Down)).unwrap();
        assert_eq!(opened.candidates[..2], [mark, full]);
        let index = opened
            .candidates
            .iter()
            .position(|word| word == alternative)
            .unwrap_or_else(|| panic!("{mark} keypad candidates: {:?}", opened.candidates));
        assert_eq!(
            engine.pick(index).unwrap().unwrap().preedit,
            format!("。{alternative}")
        );
        assert_eq!(
            engine.key(Key::new(KeyKind::Enter)).unwrap().commit,
            format!("。{alternative}")
        );
    }
}

#[test]
fn number_key_candidates_include_the_keys_zhuyin_and_symbol() {
    let standard = Layout::Standard.symbol_of('8').unwrap().1;
    let eten = Layout::Eten.symbol_of('8').unwrap().1;
    let lex = Arc::new(Lexicon::parse(&format!("{standard} 啊 -1\n{eten} 啊 -1\n")).unwrap());
    for (layout, label) in [(Layout::Standard, "standard"), (Layout::Eten, "eten")] {
        let zhuyin = layout.symbol_of('8').unwrap().1.to_string();
        let mut engine = Engine::with_lexicon(Arc::clone(&lex), layout);
        engine.set_windows_input_options(1 | 1 << 28); // Shift+8 below types * with nothing composed.
        engine.set_key_scheme(1).unwrap();

        let tone = engine
            .key(Key::ch(layout.key_of_tone('ˇ').unwrap(), 0))
            .unwrap();
        assert_eq!(tone.preedit, "ˇ", "{label}");
        let opened = engine.key(Key::new(KeyKind::Down)).unwrap();
        for want in ["ˇ", "3", "#"] {
            assert!(
                opened.candidates.iter().any(|word| word == want),
                "{label} ˇ missing {want} in {:?}",
                opened.candidates
            );
        }
        engine.reset(ResetMode::Discard);

        let digit = engine.insert_windows_punctuation("8").unwrap();
        assert_eq!(digit.preedit, "8", "{label}");
        let opened = engine.key(Key::new(KeyKind::Down)).unwrap();
        for want in ["8", zhuyin.as_str(), "*"] {
            assert!(
                opened.candidates.iter().any(|word| word == want),
                "{label} 8 missing {want} in {:?}",
                opened.candidates
            );
        }
        engine.reset(ResetMode::Discard);

        let star = engine.key(Key::ch('8', MOD_SHIFT)).unwrap();
        assert_eq!(star.preedit, "*", "{label}");
        let mut opened = engine.key(Key::new(KeyKind::Down)).unwrap();
        let mut listed = opened.candidates.clone();
        while (opened.first as usize + opened.candidates.len()) < opened.total as usize {
            opened = engine.page(1).unwrap().unwrap();
            listed.extend(opened.candidates.iter().cloned());
        }
        for want in ["*", "8", zhuyin.as_str()] {
            assert!(
                listed.iter().any(|word| word == want),
                "{label} * missing {want} in {listed:?}"
            );
        }
    }
}

fn check_idle_alternatives(engine: &mut Engine) {
    for (keycap, modifiers, mark, alternative) in [
        ('8', MOD_SHIFT, "*", "★"),
        ('\\', MOD_SHIFT, "|", "↕"),
        ('\\', 0, "\\", "↖"),
        ('=', 0, "=", "≠"),
        ('[', 0, "[", "「"),
        (']', 0, "]", "」"),
        ('=', MOD_SHIFT, "+", "±"),
        ('4', MOD_SHIFT, "$", "€"),
    ] {
        engine.reset(ResetMode::Discard);
        let key = Key::ch(keycap, modifiers);
        let inserted = engine.key(key).unwrap();
        assert!(
            inserted.handled && inserted.commit.is_empty(),
            "{mark} stays in the composition"
        );
        assert_eq!(inserted.preedit, mark);
        let opened = engine.key(Key::new(KeyKind::Down)).unwrap();
        assert_eq!(opened.candidates[0], mark);
        let index = opened
            .candidates
            .iter()
            .position(|word| word == alternative)
            .unwrap_or_else(|| panic!("{mark} candidates: {:?}", opened.candidates));
        assert_eq!(engine.pick(index).unwrap().unwrap().preedit, alternative);
        assert_eq!(
            engine.key(Key::new(KeyKind::Enter)).unwrap().commit,
            alternative
        );

        engine.reset(ResetMode::Discard);
        engine.insert_windows_punctuation("。").unwrap();
        let inserted = engine.key(key).unwrap();
        assert_eq!(inserted.preedit, format!("。{mark}"));
        assert!(inserted.commit.is_empty());

        let opened = engine.key(Key::new(KeyKind::Down)).unwrap();
        assert_eq!(opened.candidates[0], mark);
        if mark == "*" {
            assert!(
                opened.candidates.iter().any(|word| word == "☆"),
                "star page: {:?}",
                opened.candidates
            );
            assert!(!opened
                .candidates
                .iter()
                .any(|word| word == "✳" || word == "✴"));
        }
        let index = opened
            .candidates
            .iter()
            .position(|word| word == alternative)
            .unwrap_or_else(|| panic!("{mark} candidates: {:?}", opened.candidates));
        assert_eq!(
            engine.pick(index).unwrap().unwrap().preedit,
            format!("。{alternative}")
        );
        assert_eq!(
            engine.key(Key::new(KeyKind::Enter)).unwrap().commit,
            format!("。{alternative}")
        );
    }
}
