#[test]
fn zhuyin_only_keeps_every_symbol_and_tone_in_typed_order() {
    for (layout, keys) in [
        (
            Layout::Standard,
            "1qaz2wsxedcrfv5tgbyhnujm8ik,9ol.0p;/-6347",
        ),
        (Layout::Eten, "bpmfdtnlvkhg7c,./j;'sexuaorwiqzy890-=2341"),
    ] {
        let lex = Arc::new(Lexicon::parse("ㄋㄧˇ 你 -0.1\nㄏㄠˇ 好 -0.1\n").unwrap());
        let mut e = Engine::with_lexicon(lex, layout);
        e.set_learning(true);
        e.set_windows_input_options(1 << 25 | 1 << 23 | 1 << 24);
        e.set_upstream_english(true, true, true, true).unwrap();
        for ch in keys.chars() {
            let out = e.key(Key::ch(ch, 0)).unwrap();
            assert!(out.candidates.is_empty() && !e.windows_phonetic_pending());
        }
        e.key(Key::new(KeyKind::Space)).unwrap();
        assert_eq!(
            e.key(Key::new(KeyKind::Enter)).unwrap().commit,
            "ㄅㄆㄇㄈㄉㄊㄋㄌㄍㄎㄏㄐㄑㄒㄓㄔㄕㄖㄗㄘㄙㄧㄨㄩㄚㄛㄜㄝㄞㄟㄠㄡㄢㄣㄤㄥㄦˊˇˋ˙ "
        );
        assert!(e.learner().records().is_empty());
    }
}

#[test]
fn zhuyin_only_edits_symbols_and_restores_normal_conversion_when_disabled() {
    let lex = Arc::new(Lexicon::parse("ㄋㄧˇ 你 -0.1\nㄏㄠˇ 好 -0.1\n").unwrap());
    let mut e = Engine::with_lexicon(lex, Layout::Standard);
    e.set_mixed_input(true);
    e.set_windows_input_options(1 << 25 | 1 << 21);
    for ch in "su3cl3".chars() {
        e.key(Key::ch(ch, 0)).unwrap();
    }
    for kind in [KeyKind::Up, KeyKind::Down] {
        let out = e.key(Key::new(kind)).unwrap();
        assert_eq!(out.preedit, "ㄋㄧˇㄏㄠˇ");
        assert!(out.candidates.is_empty());
    }
    e.key(Key::new(KeyKind::Home)).unwrap();
    e.key(Key::new(KeyKind::Right)).unwrap();
    assert_eq!(
        e.key(Key::new(KeyKind::Delete)).unwrap().preedit,
        "ㄋˇㄏㄠˇ"
    );
    assert_eq!(e.key(Key::ch('u', 0)).unwrap().preedit, "ㄋㄧˇㄏㄠˇ");
    assert_eq!(
        e.key(Key::new(KeyKind::Backspace)).unwrap().preedit,
        "ㄋˇㄏㄠˇ"
    );
    e.key(Key::new(KeyKind::Right)).unwrap();
    let out = e.key(Key::new(KeyKind::Enter)).unwrap();
    assert_eq!(
        (out.commit.as_str(), out.preedit.as_str()),
        ("ㄋˇ", "ㄏㄠˇ")
    );
    e.reset(ResetMode::Discard);
    e.set_windows_input_options(0);
    for ch in "su3".chars() {
        e.key(Key::ch(ch, 0)).unwrap();
    }
    assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit, "你");
}

#[test]
#[ignore = "Reads the built data and model in dist/data"]
fn zhuyin_only_never_opens_predictions_with_builtin_data() {
    let data = test_data_root();
    for mixed in [false, true] {
        let mut e = Engine::new(&data, Layout::Standard).unwrap();
        e.load_lm(&data.join("models/builtin/bigram.sjlm")).unwrap();
        e.set_prediction(true).unwrap();
        e.set_upstream_english(!mixed, true, true, true).unwrap();
        e.set_mixed_input(mixed);
        e.set_windows_input_options(1 << 25 | 1 << 23 | 1 << 24);
        for ch in "su3cl312347".chars() {
            let out = e.key(Key::ch(ch, 0)).unwrap();
            assert!(out.candidates.is_empty());
        }
        assert_eq!(
            e.key(Key::new(KeyKind::Enter)).unwrap().commit,
            "ㄋㄧˇㄏㄠˇㄅㄉˇˋ˙"
        );
    }
}
#[test]
fn incomplete_initial_digits_preserve_literals_and_valid_zhuyin() {
    let lex = Arc::new(
        Lexicon::parse(
            "ㄋㄧˇ 你 -0.1\nㄐㄧˇ 己 -0.1\nㄅㄚˋ 爸 -0.1\nㄨㄛˇ 我 -0.1\nㄎㄢˋ 看 -0.1\n",
        )
        .unwrap(),
    );
    {
        let mut e = Engine::with_lexicon(lex.clone(), Layout::Standard);
        e.set_mixed_input(true);
        for (keys, want) in [
            ("r3", "r3"),
            ("r4", "r4"),
            ("r6", "r6"),
            ("r7", "r7"),
            ("r3467", "r3467"),
            ("r3a", "r3a"),
            ("r3su3", "r3你"),
            ("q3", "q3"),
            ("w3", "w3"),
            ("e3", "e3"),
            ("13", "13"),
            ("14", "14"),
            ("16", "16"),
            ("17", "17"),
            ("13467", "13467"),
            ("1234567890", "1234567890"),
            ("13su3", "13你"),
            ("su3", "你"),
            ("ru3", "己"),
            ("ji3", "我"),
            ("ij3", "我"),
            ("d04", "看"),
            ("0d4", "看"),
            ("184", "爸"),
        ] {
            for c in keys.chars() {
                assert!(e.key(Key::ch(c, 0)).unwrap().handled);
            }
            assert_eq!(e.reset(ResetMode::Commit).commit, want, "{keys}");
            assert!(e.reset(ResetMode::Commit).commit.is_empty());
        }
        for c in "r3".chars() {
            e.key(Key::ch(c, 0)).unwrap();
        }
        e.key(Key::new(KeyKind::Backspace)).unwrap();
        assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit, "r");
        for c in "r4".chars() {
            e.key(Key::ch(c, 0)).unwrap();
        }
        e.reset(ResetMode::Discard);
        for c in "su3".chars() {
            e.key(Key::ch(c, 0)).unwrap();
        }
        assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit, "你");
    }
}

#[test]
fn first_tones_recover_whole_reordered_syllables_and_keep_mixed_boundaries() {
    let lex = Arc::new(
        Lexicon::parse(
            "ㄨㄛ 窩 -0.1\nㄐㄧㄥ 經 -0.1\nㄊㄚ 他 -0.1\nㄊㄞˋ 太 -0.1\nㄐㄧㄢˇ 簡 -0.1\nㄋㄧˇ 你 -0.1\nㄋㄧㄠˇ 鳥 -0.1\n",
        )
        .unwrap(),
    );
    let press = |e: &mut Engine, keys: &str| {
        let mut out = None;
        for ch in keys.chars() {
            let key = if ch == ' ' {
                Key::new(KeyKind::Space)
            } else {
                Key::ch(ch, 0)
            };
            out = Some(
                e.key_with_latin(key, ch.is_ascii_alphabetic().then_some(ch))
                    .unwrap(),
            );
        }
        out.unwrap()
    };
    for symbols in [false, true] {
        let mut e = Engine::with_lexicon(lex.clone(), Layout::Standard);
        e.set_mixed_input(true);
        e.set_upstream_english(false, true, true, true).unwrap();
        e.set_windows_input_options(if symbols { 0 } else { 1 << 20 });

        for (keys, want) in [
            ("ij ", "窩"),
            ("ur/ ", "經"),
            ("8w ", "他"),
            ("9w4", "太"),
            ("u0r3", "簡"),
        ] {
            assert_eq!(
                press(&mut e, keys).preedit,
                want,
                "raw-key mixing symbols={symbols} {keys}"
            );
            let down = e.key(Key::new(KeyKind::Down)).unwrap();
            let idx = down
                .candidates
                .iter()
                .position(|c| c == keys)
                .expect("typed literal selectable");
            assert_eq!(e.pick(idx).unwrap().unwrap().preedit, keys);
            e.reset(ResetMode::Discard);
        }

        for (keys, want) in [
            ("w4u0r3", "w4簡"),
            ("w48w ", "w4他"),
            ("r3us3", "r3你"),
            ("callsu3", "call你"),
            ("callus3", "call你"),
            ("the ", "the "),
            ("and ", "and "),
            ("not ", "not "),
            ("too ", "too "),
            ("see ", "see "),
            ("kanji ", "kanji "),
            ("input ", "input "),
            ("thorium ", "thorium "),
            ("ubuntu ", "ubuntu "),
        ] {
            assert_eq!(
                press(&mut e, keys).preedit,
                want,
                "raw-key mixing symbols={symbols} {keys}"
            );
            e.reset(ResetMode::Discard);
        }
    }
}

#[test]
fn unshifted_reordered_first_tones_beat_english_words_and_keep_literal_candidates() {
    let std_lex = Arc::new(
        Lexicon::parse(
            "ㄕㄨㄛ 說 -0.1\nㄔㄨㄟ 吹 -0.1\nㄑㄧㄠ 敲 -0.1\nㄐㄧㄠ 教 -0.1\nㄐㄩㄣ 軍 -0.1\nㄨㄛ 窩 -0.1\n",
        )
        .unwrap(),
    );
    for right_anchor in [false, true] {
        let mut e = Engine::with_lexicon(std_lex.clone(), Layout::Standard);
        e.set_mixed_input(true);
        e.set_mixed_tolerance(true);
        e.set_upstream_english(false, true, true, true).unwrap();
        e.set_key_scheme(right_anchor as u32).unwrap();

        for perm in ["gji ", "gij ", "jgi ", "jig ", "igj ", "ijg "] {
            let out = press_latin(&mut e, perm, false, false, false);
            assert_eq!(
                out.preedit, "說",
                "raw-key mixing right={right_anchor} {perm}"
            );
            let down = e.key(Key::new(KeyKind::Down)).unwrap();
            let idx = down
                .candidates
                .iter()
                .position(|c| c == perm)
                .unwrap_or_else(|| {
                    panic!(
                        "missing literal {perm:?} right={right_anchor} in {:?}",
                        down.candidates
                    )
                });
            assert_eq!(e.pick(idx).unwrap().unwrap().preedit, perm);
            e.reset(ResetMode::Discard);
        }

        for (keys, want) in [
            ("jot ", "吹"),
            ("flu ", "敲"),
            ("lur ", "教"),
            ("rpm ", "軍"),
        ] {
            let out = press_latin(&mut e, keys, false, false, false);
            assert_eq!(
                out.preedit, want,
                "raw-key mixing right={right_anchor} {keys}"
            );
            let down = e.key(Key::new(KeyKind::Down)).unwrap();
            let idx = down
                .candidates
                .iter()
                .position(|c| c == keys)
                .expect("literal candidate");
            assert_eq!(e.pick(idx).unwrap().unwrap().preedit, keys);
            e.reset(ResetMode::Discard);
        }

        check_shifted_literals(&mut e, right_anchor);
    }

    // Eten layout reordered first-tone words also convert and keep English literal candidates.
    let eten_lex = Arc::new(Lexicon::parse("ㄐㄧㄚ 家 -0.1\nㄊㄨㄛ 脫 -0.1\n").unwrap());
    for right_anchor in [false, true] {
        let mut e = Engine::with_lexicon(eten_lex.clone(), Layout::Eten);
        e.set_mixed_input(true);
        e.set_key_scheme(right_anchor as u32).unwrap();
        for (keys, want) in [("age ", "家"), ("tox ", "脫")] {
            let out = press_latin(&mut e, keys, false, false, false);
            assert_eq!(out.preedit, want, "eten right={right_anchor} {keys}");
            let down = e.key(Key::new(KeyKind::Down)).unwrap();
            let idx = down
                .candidates
                .iter()
                .position(|c| c == keys)
                .expect("eten literal candidate");
            assert_eq!(e.pick(idx).unwrap().unwrap().preedit, keys);
            e.reset(ResetMode::Discard);
        }
    }
}

fn check_shifted_literals(e: &mut Engine, right_anchor: bool) {
    // Caps Lock without Shift still converts to Chinese while preserving uppercase literal candidate.
    let caps_out = press_latin(e, "jig ", true, false, false);
    assert_eq!(
        caps_out.preedit, "說",
        "Caps Lock unshifted raw-key mixing right={right_anchor}"
    );
    let caps_down = e.key(Key::new(KeyKind::Down)).unwrap();
    let caps_idx = caps_down
        .candidates
        .iter()
        .position(|c| c == "JIG ")
        .unwrap_or_else(|| panic!("missing uppercase literal in {:?}", caps_down.candidates));
    assert_eq!(e.pick(caps_idx).unwrap().unwrap().preedit, "JIG ");
    e.reset(ResetMode::Discard);

    // Explicit Shift keeps English (both normal Shift and Shift-lowercase under Caps Lock).
    let expected_space = " ";
    press_latin(e, "jig ", false, true, false);
    assert_eq!(
        e.reset(ResetMode::Commit).commit,
        format!("Jig{expected_space}"),
        "Shift-first raw-key mixing"
    );
    press_latin(e, "jig ", false, false, true);
    assert_eq!(
        e.reset(ResetMode::Commit).commit,
        format!("JIG{expected_space}"),
        "Shift-all raw-key mixing"
    );
    press_latin(e, "jig ", true, false, true);
    assert_eq!(
        e.reset(ResetMode::Commit).commit,
        format!("jig{expected_space}"),
        "Caps+Shift lowercase raw-key mixing"
    );

    // Repeated-letter and suffix-trap English words stay English even with tolerance on.
    for word in ["too ", "see ", "kanji "] {
        let out = press_latin(e, word, false, false, false);
        assert_eq!(
            out.preedit, word,
            "raw-key mixing right={right_anchor} {word}"
        );
        e.reset(ResetMode::Discard);
    }
}

fn press_latin(
    e: &mut Engine,
    keys: &str,
    caps: bool,
    shift_first: bool,
    shift_all: bool,
) -> shanjie_core::engine::Output {
    let mut out = None;
    for (idx, ch) in keys.chars().enumerate() {
        if ch == ' ' {
            out = Some(e.key(Key::new(KeyKind::Space)).unwrap());
            continue;
        }
        let shifted = shift_all || (shift_first && idx == 0);
        let mods = if shifted { MOD_SHIFT } else { 0 };
        let lower = ch.to_ascii_lowercase();
        let display = if caps ^ shifted {
            lower.to_ascii_uppercase()
        } else {
            lower
        };
        out = Some(
            e.key_with_latin(Key::ch(lower, mods), Some(display))
                .unwrap(),
        );
    }
    out.unwrap()
}
