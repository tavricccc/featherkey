#[test]
#[ignore = "Reads the built data and model in dist/data; the mixed-input CTest delegate runs it"]
fn raw_decimal_fuzzy_and_standalone_tone_combinations_keep_literal_input() {
    let data = test_data_root();
    let layout = Layout::Standard;
    for fuzzy in [0, 32] {
        for standalone in [false, true] {
            let mut e = Engine::new_with_personal(&data, layout, None, 0).unwrap();
            e.load_lm(&data.join("models/builtin/bigram.sjlm")).unwrap();
            e.set_prediction(false).unwrap();
            e.set_windows_input_options(
                (1 << 20) | (1 << 21) | (1 << 23) | (1 << 24) | u32::from(standalone),
            );
            e.set_upstream_english(false, true, true, true).unwrap();
            e.set_mixed_input(true);
            e.set_fuzzy(fuzzy).unwrap();
            for number in [
                "3.14", "0.5", "13.14", "34.6", "6.7", "7.3", "3.14159", "1.3",
            ] {
                let out = type_decimal(&mut e, number);
                assert_eq!(out.preedit, number, "fuzzy={fuzzy} standalone={standalone}");
                assert!(out.commit.is_empty());
                assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit, number);
                assert!(e.key(Key::new(KeyKind::Enter)).unwrap().commit.is_empty());
            }
            type_decimal(&mut e, "3.14");
            assert_eq!(e.key(Key::new(KeyKind::Backspace)).unwrap().preedit, "3.1");
            assert_eq!(e.key(Key::new(KeyKind::Left)).unwrap().cursor_utf16, 2);
            assert_eq!(e.key(Key::new(KeyKind::Backspace)).unwrap().preedit, "31");
            e.key(Key::new(KeyKind::End)).unwrap();
            assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit, "31");
            check_decimal_alternatives(&mut e);
            for (keys, expected) in [("184", "爸"), ("3.14su3", "3.14你"), ("su33.14", "你3.14")]
            {
                assert_eq!(
                    type_decimal(&mut e, keys).preedit,
                    expected,
                    "fuzzy={fuzzy} standalone={standalone} {keys}"
                );
                assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit, expected);
            }
            check_standalone_tones(&mut e, standalone);
        }
    }
}

/// Upstream v1.3.2 reads a hurried `8 1 7` as ㄅㄚ˙ and turns it back into digits when more digits follow.
#[test]
#[ignore = "Reads the built data and model in dist/data; the mixed-input CTest delegate runs it"]
fn reordered_digit_syllable_turns_back_and_keeps_raw_keys_aligned() {
    let data = test_data_root();
    for mixed in [false, true] {
        let mut e = Engine::new_with_personal(&data, Layout::Standard, None, 0).unwrap();
        e.load_lm(&data.join("models/builtin/bigram.sjlm")).unwrap();
        e.set_prediction(false).unwrap();
        e.set_windows_input_options((1 << 20) | (1 << 21) | (1 << 23) | (1 << 24));
        e.set_upstream_english(true, true, true, true).unwrap();
        e.set_mixed_input(mixed);
        assert_eq!(press(&mut e, "cl3w8 ").preedit, "好他", "mixed={mixed}");
        e.key(Key::new(KeyKind::Left)).unwrap();
        assert_eq!(press(&mut e, "817").preedit, "好吧他", "mixed={mixed}");
        let out = press(&mut e, "12589");
        assert_eq!(out.preedit, "好81712589他", "mixed={mixed}");
        // The character behind the number still offers its own keys, not those of the syllable that is gone.
        e.key(Key::new(KeyKind::End)).unwrap();
        let opened = e.key(Key::new(KeyKind::Down)).unwrap();
        let offers = |keys: &str| opened.candidates.iter().any(|word| word == keys);
        assert_eq!(
            (offers("w8 "), offers("817")),
            (mixed, false),
            "{:?}",
            opened.candidates
        );
        e.key(Key::new(KeyKind::Esc)).unwrap();
        assert_eq!(
            e.key(Key::new(KeyKind::Enter)).unwrap().commit,
            "好81712589他"
        );
    }
}

#[test]
fn raw_digit_navigation_preserves_editable_literal_and_cursor() {
    for digit in "125890".chars() {
        for (key, cursor) in [
            (KeyKind::Left, 0),
            (KeyKind::Home, 0),
            (KeyKind::Right, 1),
            (KeyKind::End, 1),
        ] {
            let lex = Arc::new(Lexicon::parse("ㄅ ㄅ -0.5\n").unwrap());
            let mut e = Engine::with_lexicon(lex, Layout::Standard);
            e.set_mixed_input(true);
            e.set_windows_input_options(1 << 20 | 1 << 23);
            assert_eq!(e.key(Key::ch(digit, 0)).unwrap().preedit, digit.to_string());
            let out = e.key(Key::new(key)).unwrap();
            assert_eq!(out.preedit, digit.to_string());
            assert_eq!(out.cursor_utf16, cursor);
            assert!(out.commit.is_empty() && !e.windows_phonetic_pending());
            let text = if cursor == 0 {
                format!("x{digit}")
            } else {
                format!("{digit}x")
            };
            assert_eq!(e.insert_windows_literal("x").unwrap().preedit, text);
            assert_eq!(
                e.key(Key::new(KeyKind::Backspace)).unwrap().preedit,
                digit.to_string()
            );
            assert_eq!(
                e.key(Key::new(KeyKind::Enter)).unwrap().commit,
                digit.to_string()
            );
        }
    }
}

#[test]
fn raw_decimal_prefix_can_complete_a_han_syllable() {
    for fuzzy in [0, 32] {
        for standalone in [false, true] {
            for right in [false, true] {
                let lex = Arc::new(
                    Lexicon::parse(
                        "ㄉㄡˇ 抖 -1\nㄉㄡˋ 豆 -1\nㄓㄡˇ 肘 -1\nㄧㄣ 音 -1\nㄉㄨㄥˋ 動 -1\n",
                    )
                    .unwrap(),
                );
                let mut e = Engine::with_lexicon(lex, Layout::Standard);
                e.set_mixed_input(true);
                e.set_key_scheme(right as u32).unwrap();
                e.set_windows_input_options(
                    (1 << 20) | (1 << 23) | (1 << 24) | u32::from(standalone),
                );
                e.set_fuzzy(fuzzy).unwrap();
                let press = |e: &mut Engine, keys: &str| {
                    keys.chars()
                        .map(|ch| {
                            e.key(if ch == ' ' {
                                Key::new(KeyKind::Space)
                            } else {
                                Key::ch(ch, 0)
                            })
                            .unwrap()
                        })
                        .last()
                        .unwrap()
                };
                for (keys, text) in [
                    ("2.3", "抖"),
                    ("2.4", "豆"),
                    ("5.3", "肘"),
                    ("2.3up ", "抖音"),
                    ("2.32j/4", "抖動"),
                ] {
                    assert_eq!(
                        press(&mut e, keys).preedit,
                        text,
                        "{keys} fuzzy={fuzzy} standalone={standalone} right={right}"
                    );
                    assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit, text);
                }
                press(&mut e, "2.3");
                let row = e.key(Key::new(KeyKind::Down)).unwrap();
                let number = row
                    .candidates
                    .iter()
                    .position(|s| s == "2.3")
                    .unwrap_or_else(|| {
                        panic!(
                            "the numeric interpretation remains selectable right={right} {:?}",
                            row.candidates
                        )
                    });
                assert_eq!(e.pick(number).unwrap().unwrap().preedit, "2.3");
                assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit, "2.3");
                assert_eq!(press(&mut e, "3.14").preedit, "3.14");
                assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit, "3.14");
                for number in ["2.", "1.23"] {
                    press(&mut e, number);
                    assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit, number);
                }
            }
        }
    }
}

#[test]
fn raw_decimal_priority_requires_an_exact_han_reading() {
    let layout = Layout::Standard;
    for fuzzy in [0, 32] {
        for standalone in [false, true] {
            let lex = Arc::new(Lexicon::parse("ㄉㄡˇ 抖 -1\nㄔㄢˇ 產 -1\n").unwrap());
            let mut e = Engine::with_lexicon(lex, layout);
            e.set_mixed_input(true);
            e.set_windows_input_options((1 << 20) | (1 << 23) | (1 << 24) | u32::from(standalone));
            e.set_fuzzy(fuzzy).unwrap();
            for ch in "1.3".chars() {
                e.key(Key::ch(ch, 0)).unwrap();
            }
            assert_eq!(
                e.key(Key::new(KeyKind::Enter)).unwrap().commit,
                "1.3",
                "fuzzy={fuzzy} standalone={standalone}"
            );
        }
    }
}

fn check_decimal_alternatives(e: &mut Engine) {
    let ambiguous = [("2.3", "抖"), ("2.4", "豆"), ("5.3", "肘")];
    for (keys, word) in ambiguous {
        let out = type_decimal(e, keys);
        assert_ne!(
            out.preedit, keys,
            "complete Zhuyin takes precedence over the decimal interpretation"
        );
        let row = e.key(Key::new(KeyKind::Down)).unwrap();
        let literal = row
            .candidates
            .iter()
            .position(|s| s == keys)
            .expect("numeric alternative");
        assert!(
            row.candidates.iter().any(|s| s == word),
            "{keys}: {word} remains selectable"
        );
        assert_eq!(e.pick(literal).unwrap().unwrap().preedit, keys);
        assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit, keys);
        type_decimal(e, keys);
        let row = e.key(Key::new(KeyKind::Down)).unwrap();
        let han = row.candidates.iter().position(|s| s == word).unwrap();
        assert_eq!(e.pick(han).unwrap().unwrap().preedit, word);
        assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit, word);
    }
}

fn type_decimal(e: &mut Engine, keys: &str) -> shanjie_core::engine::Output {
    keys.chars()
        .map(|ch| e.key(Key::ch(ch, 0)).unwrap())
        .last()
        .unwrap()
}

fn check_standalone_tones(e: &mut Engine, standalone: bool) {
    let tones = [('3', "ˇ"), ('4', "ˋ"), ('6', "ˊ"), ('7', "˙")];
    for (digit, tone) in tones {
        let expected = if standalone {
            tone.to_string()
        } else {
            digit.to_string()
        };
        assert_eq!(e.key(Key::ch(digit, 0)).unwrap().preedit, expected);
        assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit, expected);
    }
}
