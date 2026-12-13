#[test]
fn shifted_english_stays_literal_at_space_and_does_not_leak_to_next_reading() {
    let lex = Arc::new(Lexicon::parse("ㄨㄛ 窩 -0.1\nㄙㄠ 騷 -0.1\nㄇㄒ ㄇㄒ -0.9\n").unwrap());
    let mut e = Engine::with_lexicon(lex.clone(), Layout::Standard);
    e.set_mixed_input(true);
    e.set_upstream_english(false, true, true, true).unwrap();

    e.key_with_latin(Key::ch('l', MOD_SHIFT), Some('L'))
        .unwrap();
    e.key_with_latin(Key::ch('s', 0), Some('s')).unwrap();
    e.key(Key::new(KeyKind::Space)).unwrap();
    for ch in "ij ".chars() {
        let key = if ch == ' ' {
            Key::new(KeyKind::Space)
        } else {
            Key::ch(ch, 0)
        };
        e.key_with_latin(key, ch.is_ascii_alphabetic().then_some(ch))
            .unwrap();
    }
    let expected = "Ls 窩";
    assert_eq!(
        e.reset(ResetMode::Commit).commit,
        expected,
        "raw-key mixing"
    );
}

#[test]
#[ignore = "Reads the built data and model in dist/data; scripts/verify.ps1 and the release job run it after the build"]
fn digit_runs_hand_back_complete_readings_to_windows_mixing() {
    let data = test_data_root();
    let mut e = Engine::new(&data, Layout::Standard).unwrap();
    e.load_lm(&data.join("models/builtin/bigram.sjlm")).unwrap();
    e.set_windows_input_options((1 << 20) | (1 << 21) | (1 << 22) | (1 << 23));
    // The mixing mode is one choice: upstream English, raw-key mixing or off.
    for (mixed, english) in [(false, true), (true, false), (false, false)] {
        e.set_mixed_input(mixed);
        e.set_upstream_english(english, true, true, true).unwrap();
        check_digit_punctuation(&mut e, mixed, english);
        e.set_windows_input_options((1 << 20) | (1 << 21) | (1 << 22) | (1 << 23));
        if english {
            let out = e.key(Key::ch('9', 0)).unwrap();
            assert!(
                e.digits_typed().is_some(),
                "the real digit table and model must be active"
            );
            assert!(e.is_mixed_pending(), "Space must reach the open digit run");
            assert_eq!(out.preedit, "9", "a buffered key is shown only once");
            e.reset(ResetMode::Discard);
            check_buffered_digit(&mut e, mixed);
        }
        check_digit_commit(&mut e, mixed, english);
    }
}

#[test]
#[ignore = "Reads the built data and model in dist/data; scripts/verify.ps1 and the release job run it after the build"]
fn sessions_on_one_model_share_the_digit_tables() {
    let data = test_data_root();
    let model = data.join("models/builtin/bigram.sjlm");
    let open = |packs: u32| {
        let mut e = Engine::new_with_personal(&data, Layout::Standard, None, packs).unwrap();
        e.load_lm(&model).unwrap();
        e
    };
    let (mut first, mut second) = (open(0), open(0));
    assert!(
        first.windows_shares_digit_cache(&second),
        "a session on the same lexicon and model reuses the tables"
    );
    assert!(
        !first.windows_shares_digit_cache(&open(shanjie_core::engine::PACK_IT)),
        "another lexicon builds its own"
    );
    for e in [&mut first, &mut second] {
        e.set_mixed_input(false);
        e.set_upstream_english(true, true, true, true).unwrap();
    }
    for ch in "2026su3".chars() {
        let (a, b) = (
            first.key(Key::ch(ch, 0)).unwrap(),
            second.key(Key::ch(ch, 0)).unwrap(),
        );
        assert_eq!(
            (a.preedit, a.candidates),
            (b.preedit, b.candidates),
            "after {ch}"
        );
    }
}

#[test]
#[ignore = "Reads the built data and model in dist/data; scripts/verify.ps1 and the release job run it after the build"]
fn shifted_caps_tail_refreshes_predictions_in_upstream_english_mode() {
    let data = test_data_root();
    let mut e = Engine::new(&data, Layout::Standard).unwrap();
    e.load_lm(&data.join("models/builtin/bigram.sjlm")).unwrap();
    e.set_windows_input_options(0);
    e.set_upstream_english(true, true, true, true).unwrap();
    e.set_prediction(true).unwrap();
    for ch in "gemini".chars() {
        e.key_with_latin(Key::ch(ch, shanjie_core::engine::MOD_SHIFT), Some(ch))
            .unwrap();
    }
    let mut out = None;
    for ch in "CL3".chars() {
        out = Some(
            e.key_with_latin(
                Key::ch(ch.to_ascii_lowercase(), 0),
                ch.is_ascii_alphabetic().then_some(ch),
            )
            .unwrap(),
        );
    }
    let out = out.unwrap();
    assert_eq!(out.preedit, "Gemini好");
    assert!(
        !out.candidates.is_empty(),
        "the restored Chinese syllable must refresh its prediction row"
    );
}

fn check_digit_punctuation(e: &mut Engine, mixed: bool, english: bool) {
    // Shift+5 and the other TSF symbol paths call the direct punctuation API.
    for keep_reading in [false, true] {
        if mixed || english {
            e.set_windows_input_options(
                (1 << 20) | (1 << 23) | if keep_reading { 1 << 22 } else { 0 },
            );
            for prefix in ["", "su3"] {
                for (digits, mark) in [
                    ("99.9", "%"),
                    ("99.9", "％"),
                    ("99.9", "，"),
                    ("99.9", "［"),
                    ("1", "%"),
                    ("99.9", "!"),
                    ("99.9", "("),
                    ("99.9", "$"),
                ] {
                    let before = {
                        let mut out = e.key(Key::new(KeyKind::Esc)).unwrap();
                        for ch in format!("{prefix}{digits}").chars() {
                            out = e.key(Key::ch(ch, 0)).unwrap();
                        }
                        out
                    };
                    if english {
                        assert!(e.digits_typed().is_some());
                    }
                    let want = format!(
                        "{}{digits}{mark}",
                        if prefix.is_empty() { "" } else { "你" }
                    );
                    let out = e.insert_windows_punctuation(mark).unwrap();
                    assert!(
                        out.commit.is_empty(),
                        "{mixed}/{english} {want}: remains editable"
                    );
                    assert_eq!(
                        out.preedit, want,
                        "mixed={mixed}, english={english}, keep_reading={keep_reading}, before={}",
                        before.preedit
                    );
                    assert!(e.digits_typed().is_none());
                    assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit, want);
                }
                for ch in format!("{prefix}99.9").chars() {
                    e.key(Key::ch(ch, 0)).unwrap();
                }
                let want_space = format!("{}99.9 ", if prefix.is_empty() { "" } else { "你" });
                let out = e.insert_literal_space().unwrap();
                assert!(out.commit.is_empty());
                assert_eq!(out.preedit, want_space);
                assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit, want_space);
            }
        }
    }
}

fn check_buffered_digit(e: &mut Engine, mixed: bool) {
    // A lone digit shows as the digit, uncommitted, and Enter sends it; Space keeps composing.
    for digit in ["1", "2", "5", "8", "0"] {
        let shown = press(e, digit);
        assert!(
            shown.commit.is_empty(),
            "{mixed} {digit}: not committed early"
        );
        assert_eq!(shown.preedit, digit, "{mixed} {digit}");
        assert_eq!(
            e.key(Key::new(KeyKind::Enter)).unwrap().commit,
            digit,
            "{mixed} {digit} Enter"
        );
        assert!(e.reset(ResetMode::Commit).commit.is_empty());
        let spaced = press(e, &format!("{digit} "));
        assert!(spaced.commit.is_empty());
        // 5, 8 and 0 alone are whole syllables (ㄓ, ㄚ, ㄢ): Space converts them, as 9 Space does for 哎呦.
        if ["1", "2"].contains(&digit) {
            assert_eq!(spaced.preedit, format!("{digit} "), "{mixed} {digit} Space");
        }
        e.reset(ResetMode::Discard);
        press(e, digit);
        assert!(
            e.key(Key::new(KeyKind::Esc)).unwrap().commit.is_empty(),
            "{mixed} {digit} cancel"
        );
        e.reset(ResetMode::Discard);
    }
    // The keys stay available: later keys still form readings and numbers, also behind a composition.
    for (keys, want) in [
        ("184", "爸"),
        ("3.14", "3.14"),
        ("2026", "2026"),
        ("su31", "你1"),
    ] {
        assert_eq!(press(e, keys).preedit, want, "{mixed} {keys}");
        assert_eq!(
            e.key(Key::new(KeyKind::Enter)).unwrap().commit,
            want,
            "{mixed} {keys} Enter"
        );
        assert!(e.reset(ResetMode::Commit).commit.is_empty());
    }
    press(e, "1");
    assert!(
        !e.key(Key::new(KeyKind::Down))
            .unwrap()
            .candidates
            .is_empty(),
        "Down still opens the list of the reading"
    );
    e.reset(ResetMode::Discard);
}

fn check_digit_commit(e: &mut Engine, mixed: bool, english: bool) {
    for (keys, want) in [
        ("9 u. ", "哎呦"),
        ("gk42u/4", "設定"),
        ("13", "13"),
        ("14", "14"),
        ("16", "16"),
        ("17", "17"),
        ("13467", "13467"),
        ("r3", "r3"),
        ("r4", "r4"),
        ("r6", "r6"),
        ("r7", "r7"),
        ("r3467", "r3467"),
    ] {
        // Literal initial+digit handling is a Windows mixed policy.
        if (!mixed && keys.starts_with('r'))
            || (!mixed && !english && keys.bytes().all(|c| c.is_ascii_digit()))
        {
            continue;
        }
        let mut shown = String::new();
        for ch in keys.chars() {
            let key = if ch == ' ' {
                Key::new(KeyKind::Space)
            } else {
                Key::ch(ch, 0)
            };
            let out = e
                .key_with_latin(key, ch.is_ascii_alphabetic().then_some(ch))
                .unwrap();
            assert!(
                out.commit.is_empty(),
                "{mixed}/{english} {keys}: no early submission"
            );
            shown = out.preedit;
        }
        assert_eq!(shown, want, "{mixed}/{english} {keys}");
        assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit, want);
        assert!(e.reset(ResetMode::Commit).commit.is_empty());
    }
    for (keys, want) in [("9 u. ", "哎呦"), ("gk42u/4", "設定")] {
        for ch in keys.chars() {
            let key = if ch == ' ' {
                Key::new(KeyKind::Space)
            } else {
                Key::ch(ch, 0)
            };
            e.key_with_latin(
                key,
                ch.is_ascii_alphabetic().then_some(ch.to_ascii_uppercase()),
            )
            .unwrap();
        }
        assert_eq!(
            e.key(Key::new(KeyKind::Enter)).unwrap().commit,
            want,
            "Caps display {mixed}/{english}"
        );
    }
}
