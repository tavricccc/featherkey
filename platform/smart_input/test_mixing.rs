#[test]
fn windows_literal_keys_consume_context_freshness_and_clear_stale_context() {
    let mut e = engine();
    e.zhuyin_only = true;
    e.set_left_context("甲乙");
    e.key(Key::ch('1', 0)).unwrap();
    assert_eq!(e.recur_pairs(), 1);
    assert!(!e.left_fresh);
    e.key(Key::new(KeyKind::Backspace)).unwrap();
    e.key(Key::ch('2', 0)).unwrap();
    assert_eq!(e.recur_pairs(), 0);
}
#[test]
fn upstream_english_preserves_windows_caps_and_shift_display() {
    let mut e = engine();
    e.set_mixed_input(false);
    e.set_upstream_english(true, true, true, true).unwrap();
    for ch in "rust".chars() {
        e.key_with_latin(Key::ch(ch, 0), Some(ch.to_ascii_uppercase()))
            .unwrap();
    }
    assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit, "RUST");
    let out = e
        .key_with_latin(Key::ch('r', MOD_SHIFT), Some('r'))
        .unwrap();
    assert_eq!(out.preedit, "r");
    assert_eq!(out.english_run_utf16_len, 1);
    e.key_with_latin(Key::ch('u', 0), Some('U')).unwrap();
    assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit, "rU");
    for ch in "su".chars() {
        e.key_with_latin(Key::ch(ch, 0), Some(ch.to_ascii_uppercase()))
            .unwrap();
    }
    e.key(Key::ch('3', 0)).unwrap();
    assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit, "你");
    e.layout = Layout::Eten;
    e.set_upstream_english(true, true, true, true).unwrap();
    assert!(
        !e.english,
        "upstream English never turns on for Eten, which it does not support"
    );
}
#[test]
fn symbols_kept_behind_a_reading_stay_before_an_english_run() {
    let mut e = engine();
    e.set_mixed_input(false);
    e.set_upstream_english(true, true, true, true).unwrap();
    e.set_windows_input_options(1 << 22);
    e.key(Key::ch('s', 0)).unwrap();
    assert_eq!(
        e.key(Key::ch(',', MOD_SHIFT)).unwrap().preedit,
        "ㄋ，",
        "the kept unfinished reading"
    );
    assert_eq!(e.key(Key::ch('a', MOD_SHIFT)).unwrap().preedit, "，A");
    assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit, "，A");
}
#[test]
fn incomplete_reading_keeps_unconvertible_tone_digits() {
    let lex = Arc::new(
        Lexicon::parse("ㄋㄧˇ 你 -0.1\nㄐㄧˇ 己 -0.1\nㄅㄚˋ 爸 -0.1\nㄓˊ 直 -0.1\n").unwrap(),
    );
    {
        let mut e = Engine::with_lexicon(lex.clone(), Layout::Standard);
        e.set_mixed_input(true);
        for digits in [
            "13",
            "14",
            "16",
            "17",
            "13467",
            "1234567890",
            "r3",
            "r4",
            "r6",
            "r7",
            "r3467",
            "q3",
            "w3",
            "e3",
            "s3",
            "d3",
            "f3",
            "a3",
            "z3",
            "x3",
            "c3",
            "v3",
            "r3a",
        ] {
            assert_eq!(type_keys(&mut e, digits).preedit, digits);
            assert_eq!(e.reset(ResetMode::Commit).commit, digits);
        }
        assert_eq!(type_keys(&mut e, "13su3").preedit, "13你");
        e.reset(ResetMode::Discard);
        assert_eq!(type_keys(&mut e, "r3su3").preedit, "r3你");
        e.reset(ResetMode::Discard);
        type_keys(&mut e, "r3");
        e.key(Key::new(KeyKind::Backspace)).unwrap();
        assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit, "r");
        type_keys(&mut e, "r4");
        e.reset(ResetMode::Discard);
        assert_eq!(type_keys(&mut e, "ru3").preedit, "己");
        e.reset(ResetMode::Discard);
        assert_eq!(
            type_keys(&mut e, "184").preedit,
            "爸",
            "a complete valid syllable still converts"
        );
        e.reset(ResetMode::Discard);
        assert_eq!(type_keys(&mut e, "su3").preedit, "你");
    }
}
fn engine() -> Engine {
    let lex = Lexicon::parse("ㄋㄧˇ 你 -0.1\nㄏㄠˇ 好 -0.1\nㄧˇ 以 -0.2\nㄋㄧˇ-ㄏㄠˇ 你好 -0.1\n")
        .unwrap();
    let mut e = Engine::with_lexicon(Arc::new(lex), Layout::Standard);
    e.set_mixed_input(true);
    e
}
fn type_keys(e: &mut Engine, keys: &str) -> Output {
    let mut out = e.view(true, String::new());
    for ch in keys.chars() {
        out = e
            .key(if ch == ' ' {
                Key::new(KeyKind::Space)
            } else {
                Key::ch(ch, 0)
            })
            .unwrap();
    }
    out
}
#[test]
fn optional_duplicate_key_tolerance_keeps_original_selectable() {
    let lex = Arc::new(
        Lexicon::parse("ㄏㄨㄟˊ 回 -0.1\nㄐㄧㄚ 家 -0.1\nㄏㄨㄟˊ-ㄐㄧㄚ 回家 -0.01\n").unwrap(),
    );
    for layout in [Layout::Standard, Layout::Eten] {
        let word_keys: String = "ㄏㄨㄟ"
            .chars()
            .map(|s| layout.key_of_symbol(s).unwrap())
            .collect();
        let tone = layout.key_of_tone('ˊ').unwrap();
        let home_keys: String = "ㄐㄧㄚ"
            .chars()
            .map(|s| layout.key_of_symbol(s).unwrap())
            .collect();
        let correct = format!("{word_keys}{tone}{home_keys} ");
        let extra = format!(
            "{}{word_keys}{tone}{home_keys} ",
            word_keys.chars().next().unwrap()
        );
        for enabled in [false, true] {
            let mut e = Engine::with_lexicon(lex.clone(), layout);
            e.set_mixed_input(true);
            e.set_mixed_tolerance(enabled);
            assert_eq!(type_keys(&mut e, &correct).preedit, "回家");
            e.reset(ResetMode::Discard);
            let out = type_keys(&mut e, &extra);
            assert_eq!(
                out.preedit,
                if enabled {
                    "回家".into()
                } else {
                    format!("{}回家", word_keys.chars().next().unwrap())
                }
            );
            if enabled {
                let shown = e.key(Key::new(KeyKind::Down)).unwrap();
                let index = shown.candidates.iter().position(|s| s == &extra).unwrap();
                assert_eq!(e.pick(index).unwrap().unwrap().preedit, extra);
                assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit, extra);
            }
        }
        let mut e = Engine::with_lexicon(lex.clone(), layout);
        e.set_mixed_input(true);
        e.set_mixed_tolerance(true);
        for english in ["call", "hello", "ABC", "SSD123"] {
            for ch in english.chars() {
                e.key_with_latin(Key::ch(ch.to_ascii_lowercase(), 0), Some(ch))
                    .unwrap();
            }
            assert_eq!(e.view(true, String::new()).preedit, english);
            e.reset(ResetMode::Discard);
        }
    }
}
#[test]
fn mixed_boundaries_and_lifecycle() {
    let mut e = engine();
    assert_eq!(type_keys(&mut e, "gj").preedit, "gj");
    assert_eq!(e.key(Key::new(KeyKind::Backspace)).unwrap().preedit, "g");
    assert_eq!(e.key(Key::ch('j', MOD_SHIFT)).unwrap().preedit, "gJ");
    assert_eq!(e.reset(ResetMode::Commit).commit, "gJ");
    assert_eq!(type_keys(&mut e, "su3hello").preedit, "你hello");
    assert_eq!(type_keys(&mut e, "su3").preedit, "你hello你");
    assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit, "你hello你");
    assert_eq!(type_keys(&mut e, "callsu3").preedit, "call你");
    assert_eq!(e.reset(ResetMode::Commit).commit, "call你");
    type_keys(&mut e, "hello");
    assert_eq!(e.key(Key::new(KeyKind::Backspace)).unwrap().preedit, "hell");
    assert_eq!(e.reset(ResetMode::Commit).commit, "hell");
    type_keys(&mut e, "hello");
    assert!(e.key(Key::new(KeyKind::Esc)).unwrap().preedit.is_empty());
    assert_eq!(type_keys(&mut e, "hello world").preedit, "hello world");
    assert_eq!(
        e.key(Key::new(KeyKind::Enter)).unwrap().commit,
        "hello world"
    );
    type_keys(&mut e, "hello ");
    e.key(Key::new(KeyKind::Backspace)).unwrap();
    assert_eq!(e.key(Key::new(KeyKind::Backspace)).unwrap().preedit, "hell");
    e.reset(ResetMode::Discard);
    e.set_mixed_input(false);
    assert!(!type_keys(&mut e, "hello").preedit.contains("hello"));
}

#[test]
fn upstream_english_keeps_the_windows_punctuation_while_idle() {
    let mut e = engine();
    e.set_mixed_input(false);
    e.set_upstream_english(true, true, true, true).unwrap();
    // Shift+letter starts upstream's English run; the Windows raw state stays out of it.
    let out = e.key(Key::ch('r', MOD_SHIFT)).unwrap();
    assert_eq!(out.english_run_utf16_len, 1);
    assert!(e.mixed_raw.is_empty());
    // While the run is open upstream owns punctuation: a non-Zhuyin mark ends the run into a token.
    let out = e.key(Key::ch('[', 0)).unwrap();
    assert_eq!(out.english_run_utf16_len, 0);
    e.reset(ResetMode::Discard);
    // Idle again, the Windows policy maps the symbol as before.
    assert_eq!(e.key(Key::ch('[', 0)).unwrap().preedit, "「");
    e.reset(ResetMode::Discard);
    // Switching to raw-key mixing leaves only the Windows policy, whose order rule turns non-Zhuyin keys into English.
    e.set_upstream_english(false, true, true, true).unwrap();
    e.set_mixed_input(true);
    assert!(!e.english && e.mixed_input);
    assert_eq!(type_keys(&mut e, "gj").preedit, "gj");
}

#[test]
fn zhuyin_order_does_not_matter_unless_it_looks_english() {
    let lex = Arc::new(Lexicon::parse("ㄎㄢˋ 看 -0.1\nㄓㄨㄥ 中 -0.1\n").unwrap());
    for mixed in [false, true] {
        let mut e = Engine::with_lexicon(lex.clone(), Layout::Standard);
        e.set_mixed_input(mixed);
        for keys in ["d04", "0d4"] {
            assert_eq!(
                type_keys(&mut e, keys).preedit,
                "看",
                "mixed={mixed} {keys}"
            );
            e.reset(ResetMode::Discard);
        }
        // Final, medial, initial (/j5) still reaches 中 when the run starts with a symbol.
        assert_eq!(type_keys(&mut e, "/j5 ").preedit, "中", "mixed={mixed}");
        e.reset(ResetMode::Discard);
    }
}

#[test]
fn english_before_chinese_keeps_the_word_and_spaces() {
    let lex = Lexicon::parse(
        "ㄋㄧˇ 你 -0.1\nㄏㄠˇ 好 -0.1\nㄓㄜˋ 這 -0.1\nㄕˋ 是 -0.1\nㄓㄨㄥ 中 -0.1\nㄨㄣˊ 文 -0.1\n",
    )
    .unwrap();
    let mut e = Engine::with_lexicon(Arc::new(lex), Layout::Standard);
    e.set_mixed_input(true);
    for spaces in ["", " "] {
        assert_eq!(
            type_keys(&mut e, "su3cl35k4g4english").preedit,
            "你好這是english"
        );
        type_keys(&mut e, spaces);
        let out = type_keys(&mut e, "5j/ jp6");
        assert_eq!(out.preedit, format!("你好這是english{spaces}中文"));
        assert_eq!(e.reset(ResetMode::Commit).commit, out.preedit);
    }
    type_keys(&mut e, "su3english");
    for _ in 0..2 {
        assert!(e.insert_literal_space().unwrap().commit.is_empty());
    }
    assert_eq!(type_keys(&mut e, "5j/ jp6").preedit, "你english  中文");
    assert_eq!(e.reset(ResetMode::Commit).commit, "你english  中文");
}

#[test]
fn caps_lock_shifted_english_allows_following_chinese_without_breaking_models() {
    let lex = Arc::new(
            Lexicon::parse(
                "ㄏㄠˇ 好 -0.1\nㄩㄥˋ 用 -0.1\nㄇㄚ˙ 嗎 -0.1\nㄏㄠˇ-ㄩㄥˋ 好用 -0.05\nㄅㄚˋ 爸 -0.1\nㄚˋ 亞 -0.1\nㄋㄧˇ 你 -0.1\n",
            )
            .unwrap(),
        );
    for english in [false, true] {
        let mut e = Engine::with_lexicon(lex.clone(), Layout::Standard);
        e.set_mixed_input(!english);
        e.set_windows_input_options(0);
        e.set_upstream_english(english, true, true, true).unwrap();

        // Reordered readings belong to raw-key mixing; upstream mode keeps its ordered contract.
        let tails: &[&str] = if english {
            &["CL3M/4A87"]
        } else {
            &["CL3M/4A87", "LC3M/4A87"]
        };
        for tail in tails {
            for ch in "gemini".chars() {
                e.key_with_latin(Key::ch(ch, MOD_SHIFT), Some(ch)).unwrap();
            }
            for ch in tail.chars() {
                let lower = ch.to_ascii_lowercase();
                let display = ch.is_ascii_alphabetic().then_some(ch);
                e.key_with_latin(Key::ch(lower, 0), display).unwrap();
            }
            assert_eq!(
                e.reset(ResetMode::Commit).commit,
                if english {
                    "Gemini好用嗎"
                } else {
                    "gemini好用嗎"
                },
                "english={english} tail={tail}"
            );
        }

        // Shifted prefix boundary never lets a trailing reading steal the last shifted letter
        // (e.g. Shift+"windows" ends in 's'=ㄋ, so following 'u'+'3' stays literal "windowsU3").
        for ch in "windows".chars() {
            e.key_with_latin(Key::ch(ch, MOD_SHIFT), Some(ch)).unwrap();
        }
        e.key_with_latin(Key::ch('u', 0), Some('U')).unwrap();
        e.key(Key::ch('3', 0)).unwrap();
        assert_eq!(
            e.reset(ResetMode::Commit).commit,
            "windowsU3",
            "english={english}"
        );

        // Model strings such as A84 keep digits literal after a shifted letter.
        e.key_with_latin(Key::ch('a', MOD_SHIFT), Some('A'))
            .unwrap();
        e.key(Key::ch('8', 0)).unwrap();
        e.key(Key::ch('4', 0)).unwrap();
        assert_eq!(
            e.reset(ResetMode::Commit).commit,
            "A84",
            "english={english}"
        );
    }
}

#[test]
fn shifted_english_resumes_zhuyin_without_stealing_prefix_keys() {
    let lex = Arc::new(
        Lexicon::parse("ㄎㄞ 開 -0.1\nㄕˋ 是 -0.1\nㄓˊ 值 -0.1\nㄏㄠˇ 好 -0.1\n").unwrap(),
    );
    for upstream in [false, true] {
        let mut engine = Engine::with_lexicon(lex.clone(), Layout::Standard);
        engine.set_windows_input_options(0);
        engine.set_mixed_input(!upstream);
        engine
            .set_upstream_english(upstream, false, true, true)
            .unwrap();
        let chatgpt = if upstream { "ChatGPT" } else { "Chatgpt" };
        for (prefix, suffix, expected) in [
            ("C", "hatgpt", chatgpt),
            ("AI", "d9 ", "AI開"),
            ("AI", "g4", "AI是"),
            ("CP", "56", "CP值"),
            ("API", "lc3", "API好"),
            ("A", "84", "A84"),
        ] {
            for ch in prefix.chars() {
                engine
                    .key(Key::ch(ch.to_ascii_lowercase(), MOD_SHIFT))
                    .unwrap();
            }
            type_keys(&mut engine, suffix);
            assert_eq!(
                engine.key(Key::new(KeyKind::Enter)).unwrap().commit,
                expected,
                "upstream={upstream} {prefix}+{suffix:?}"
            );
        }
    }
}

#[test]
fn windows_shift_ascii_ends_on_enter_or_reset() {
    let lex = Arc::new(Lexicon::parse("ㄋㄧˇ 你 -0.1\n").unwrap());
    for leaving in [None, Some(ResetMode::Commit), Some(ResetMode::Discard)] {
        let mut e = Engine::with_lexicon(lex.clone(), Layout::Standard);
        e.set_upstream_english(false, false, true, true).unwrap();
        type_keys(&mut e, "su3");
        assert!(e.windows_shift_mode(true).unwrap().commit.is_empty());
        for ch in "Chatgpt".chars() {
            e.key(Key::ch(ch, 0)).unwrap();
        }
        let out = if let Some(mode) = leaving {
            e.reset(mode)
        } else {
            e.key(Key::new(KeyKind::Enter)).unwrap()
        };
        assert!(out.preedit.is_empty());
        assert_eq!(
            out.commit,
            if leaving == Some(ResetMode::Discard) {
                ""
            } else {
                "你Chatgpt"
            }
        );
        assert_eq!(type_keys(&mut e, "su3").preedit, "你");
    }
}
