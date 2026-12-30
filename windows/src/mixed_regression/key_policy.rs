#[test]
fn keys_the_tip_leaves_to_the_app_are_the_ones_the_core_passes() {
    use shanjie_core::ffi::ShanjieKey;
    use shanjie_shell::input::IdleKeys;
    let lex = Arc::new(Lexicon::parse("ㄋㄧˇ 你 -1\n").unwrap());
    for scheme1 in [false, true] {
        for (mixed, english) in [(false, false), (true, false), (false, true)] {
            for idle_symbols in [false, true] {
                for (half_mask, mcbopomofo) in [
                    (0, false),
                    (0, true),
                    (0x0060_99FF, false),
                    ((1 << 27) - 1, true),
                ] {
                    for zhuyin_only in [false, true] {
                        let mut e = Engine::with_lexicon(Arc::clone(&lex), Layout::Standard);
                        e.set_windows_input_options(
                            (1 << 21)
                                | (1 << 23)
                                | (idle_symbols as u32) << 28
                                | (scheme1 as u32) << 24
                                | (scheme1 as u32) << 30
                                | (zhuyin_only as u32) << 25,
                        );
                        e.set_key_scheme(scheme1 as u32).unwrap();
                        e.set_punct_layout(mcbopomofo as u32).unwrap();
                        e.set_half_punct(half_mask).unwrap();
                        e.set_mixed_input(mixed);
                        e.set_upstream_english(english, false, true, true).unwrap();
                        let idle = IdleKeys {
                            scheme1,
                            windows_chinese_punct: false,
                            idle_symbols,
                            letters: mixed || english,
                            half_mask,
                            windows_full_punct_mask: 0,
                            mcbopomofo,
                        };
                        for modifiers in [0, MOD_SHIFT] {
                            for c in "abcdefghijklmnopqrstuvwxyz0123456789`-=[]\\;',./".chars() {
                                e.reset(ResetMode::Discard);
                                let out = e.key(Key::ch(c, modifiers)).unwrap();
                                let key = ShanjieKey {
                                    kind: 1,
                                    ch: c as u32,
                                    modifiers,
                                };
                                assert_eq!(idle.passes(key), !out.handled,
                                    "{c:?} shift={} {idle:?} mixed={mixed} english={english} zhuyin_only={zhuyin_only}", modifiers != 0);
                            }
                        }
                    }
                }
            }
        }
    }
}

/// The active-word underline covers the character the sentence row highlights: the one at the caret in the
/// Windows key scheme (right anchor), the one before the caret in upstream's scheme.
#[test]
fn active_span_covers_the_highlighted_character() {
    use shanjie_core::lm::{CappedLexicon, Lm};
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../upstream/shanjie/eval/golden/kn-tiny");
    // kn-tiny holds a few toy words; the sentence needs its words and every syllable on its own.
    let text = std::fs::read_to_string(dir.join("lexicon.txt")).unwrap()
        + "ㄐㄧㄣ-ㄊㄧㄢ 今天 -3.0\nㄊㄧㄢ-ㄑㄧˋ 天氣 -3.0\nㄖㄨˊ-ㄏㄜˊ 如何 -3.0\n"
        + "ㄐㄧㄣ 今 -5.0\nㄊㄧㄢ 天 -5.0\nㄑㄧˋ 氣 -5.0\nㄖㄨˊ 如 -5.0\nㄏㄜˊ 何 -5.0\n";
    let lexicon = Arc::new(Lexicon::parse(&text).unwrap());
    let lm = Arc::new(
        Lm::parse_with_classes(
            &std::fs::read(dir.join("bigram.sjlm")).unwrap(),
            &std::fs::read(dir.join("classes.sjc")).unwrap(),
        )
        .unwrap(),
    );
    let capped = Arc::new(CappedLexicon::new(lexicon.clone(), "", &lm, None).unwrap());
    let mut failures = Vec::new();
    for scheme in [1, 0] {
        let right = scheme == 1;
        let mut engine = Engine::with_lexicon(lexicon.clone(), Layout::Standard);
        engine.set_lm(Arc::clone(&lm), Arc::clone(&capped));
        engine.set_windows_input_options(0);
        engine.set_key_scheme(scheme).unwrap();
        let mut out = engine.set_prediction(false).unwrap();
        for syllable in ["ㄐㄧㄣ", "ㄊㄧㄢ", "ㄊㄧㄢ", "ㄑㄧˋ", "ㄖㄨˊ", "ㄏㄜˊ"]
        {
            let mut toned = false;
            for symbol in syllable.chars() {
                let key = if let Some(tone) = Layout::Standard.key_of_tone(symbol) {
                    toned = true;
                    tone
                } else {
                    Layout::Standard.key_of_symbol(symbol).unwrap()
                };
                out = engine.key(Key::ch(key, 0)).unwrap();
            }
            if !toned {
                out = engine.key(Key::new(KeyKind::Space)).unwrap();
            }
        }
        assert_eq!(out.preedit, "今天天氣如何", "scheme={scheme} decode");
        loop {
            let units: Vec<u16> = out.preedit.encode_utf16().collect();
            let cursor = out.cursor_utf16 as usize;
            let highlighted = if right {
                (cursor < units.len()).then_some(cursor)
            } else {
                Some(cursor.saturating_sub(1))
            };
            if let Some(at) = highlighted {
                let (start, len) = (
                    out.active_span_utf16_start as usize,
                    out.active_span_utf16_len as usize,
                );
                let line = format!(
                    "scheme={scheme} cursor={cursor} highlight={} underline={}",
                    String::from_utf16_lossy(&units[at..at + 1]),
                    String::from_utf16_lossy(&units[start..(start + len).min(units.len())])
                );
                println!("{line}");
                if !(start <= at && at < start + len) {
                    failures.push(line);
                }
            }
            if cursor == 0 {
                break;
            }
            out = engine.key(Key::new(KeyKind::Left)).unwrap();
        }
    }
    assert!(
        failures.is_empty(),
        "underline missed the highlighted character:\n{}",
        failures.join("\n")
    );
}

#[test]
fn windows_symbol_width_uses_only_the_enabled_keys() {
    use shanjie_core::ffi::ShanjieKey;
    use shanjie_shell::{input::IdleKeys, profile::Document};
    let lexicon = Arc::new(Lexicon::parse("ㄋㄧˇ 你 -1\n").unwrap());
    let mut profile = Document::parse(
        "[profile]\ninteraction=windows\n[punctuation]\nwindows_full_punct_mask=8388610\n",
    )
    .unwrap();
    let mut engine = Engine::with_lexicon(Arc::clone(&lexicon), Layout::Standard);
    engine.set_key_scheme(1).unwrap();
    for (enabled, expected) in [(false, "!"), (true, "！"), (false, "!"), (true, "！")] {
        profile.set("punctuation", "windows_custom_punct", enabled as u32);
        engine.set_windows_full_punct(profile.windows_full_punct_mask());
        engine.set_windows_input_options(1 << 28);
        engine.reset(ResetMode::Discard);
        assert_eq!(
            engine.key(Key::ch('1', MOD_SHIFT)).unwrap().preedit,
            expected
        );
        assert_eq!(
            engine.key(Key::ch('9', MOD_SHIFT)).unwrap().preedit,
            format!("{expected}(")
        );
        let bracket = if enabled { "［" } else { "[" };
        assert_eq!(
            engine.key(Key::ch('[', 0)).unwrap().preedit,
            format!("{expected}({bracket}")
        );
        assert_eq!(
            engine.key(Key::new(KeyKind::Enter)).unwrap().commit,
            format!("{expected}({bracket}")
        );
        if enabled {
            engine.set_windows_input_options(0);
            let idle = IdleKeys::from_profile(&profile);
            assert!(!idle.passes(ShanjieKey {
                kind: 1,
                ch: '1' as u32,
                modifiers: MOD_SHIFT
            }));
            assert!(idle.passes(ShanjieKey {
                kind: 1,
                ch: '9' as u32,
                modifiers: MOD_SHIFT
            }));
            assert_eq!(engine.key(Key::ch('1', MOD_SHIFT)).unwrap().commit, "！");
            assert!(!engine.key(Key::ch('9', MOD_SHIFT)).unwrap().handled);
        }
    }
}

#[test]
fn windows_chinese_punctuation_style_matches_apple_and_mcbopomofo() {
    use shanjie_core::ffi::ShanjieKey;
    use shanjie_shell::{input::IdleKeys, profile::Document};
    let lexicon = Arc::new(Lexicon::parse("ㄋㄧˇ 你 -1\n").unwrap());
    for (style, backslash, shift_quote) in [("apple", "、", "“"), ("mcbopomofo", "＼", "；")] {
        let profile = Document::parse(&format!(
            "[profile]\ninteraction=windows\n[punctuation]\nwindows_style={style}\n"
        ))
        .unwrap();
        assert!(profile.windows_chinese_punct());
        assert_eq!(profile.windows_full_punct_mask(), 0);
        let options = profile.input_options();
        let mut engine = Engine::with_lexicon(Arc::clone(&lexicon), Layout::Standard);
        engine.set_key_scheme(1).unwrap();
        engine
            .set_punct_layout((options & (1 << 26) != 0) as u32)
            .unwrap();
        engine.set_windows_input_options(options & !(1 << 26 | 1 << 27));
        let idle = IdleKeys::from_profile(&profile);
        for (ch, mods, expected) in [
            ('[', 0, "「"),
            (']', 0, "」"),
            ('[', MOD_SHIFT, "『"),
            (']', MOD_SHIFT, "』"),
            (',', MOD_SHIFT, "，"),
            ('.', MOD_SHIFT, "。"),
            ('\\', 0, backslash),
            ('\'', MOD_SHIFT, shift_quote),
        ] {
            engine.reset(ResetMode::Discard);
            let out = engine.key(Key::ch(ch, mods)).unwrap();
            let key = ShanjieKey {
                kind: 1,
                ch: ch as u32,
                modifiers: mods,
            };
            assert!(
                !idle.passes(key),
                "{style} {ch:?}/{mods} must not pass through"
            );
            assert!(
                out.handled && out.preedit == expected,
                "{style} {ch:?}/{mods} -> {:?}",
                out.preedit
            );
        }
    }
}

#[test]
fn scheme0_vertical_expand_pages_whole_pages_and_expands_three_columns() {
    let chars: Vec<char> = "巴吧八爸拔把罷霸芭疤笆靶跋芭耙鈀粑蚆笆岜扒捌叭芭爸拔把罷霸芭疤笆"
        .chars()
        .enumerate()
        .map(|(i, _)| char::from_u32(0x4e00 + i as u32).unwrap())
        .collect();
    let mut text = String::new();
    for (i, ch) in chars.iter().enumerate() {
        text.push_str(&format!("ㄅㄚ {ch} -{}.0\n", i + 1));
    }
    let lexicon = Arc::new(Lexicon::parse(&text).unwrap());
    let open = |expand: bool| {
        let mut e = Engine::with_lexicon(Arc::clone(&lexicon), Layout::Standard);
        e.set_key_scheme(0).unwrap();
        e.set_candidate_vertical(true).unwrap();
        e.set_vertical_expand(expand).unwrap();
        e.key(Key::ch('1', 0)).unwrap();
        e.key(Key::ch('8', 0)).unwrap();
        e.key(Key::new(KeyKind::Space)).unwrap();
        e.key(Key::new(KeyKind::Space)).unwrap(); // open candidates
        e
    };
    // Upstream default (expand=false) keeps single-row scrolling.
    let mut stock = open(false);
    let mut out = stock.key(Key::new(KeyKind::Space)).unwrap();
    assert_eq!((out.first, out.selected), (0, Some(1)));
    // Enabled (expand=true): Space pages by 9, Down across 9->10 jumps to page 2.
    let mut e = open(true);
    out = e.key(Key::new(KeyKind::Down)).unwrap();
    assert_eq!((out.first, out.selected), (0, Some(1)));
    out = e.key(Key::new(KeyKind::Space)).unwrap();
    assert_eq!((out.first, out.selected), (9, Some(0)));
    out = e.key(Key::new(KeyKind::Up)).unwrap();
    assert_eq!((out.first, out.selected), (0, Some(8)));
    out = e.key(Key::new(KeyKind::Down)).unwrap();
    assert_eq!((out.first, out.selected), (9, Some(0)));
    // Left or Right expands into 3 columns; Right moves across columns; Left at col 0 collapses.
    out = e.key(Key::new(KeyKind::Right)).unwrap();
    assert_eq!(
        (out.columns, out.vertical, out.first, out.selected),
        (3, 1, 0, Some(9))
    );
    out = e.key(Key::new(KeyKind::Right)).unwrap();
    assert_eq!((out.first, out.selected), (0, Some(18)));
    out = e.key(Key::new(KeyKind::Left)).unwrap();
    assert_eq!((out.first, out.selected), (0, Some(9)));
    out = e.key(Key::new(KeyKind::Left)).unwrap();
    assert_eq!((out.first, out.selected), (0, Some(0)));
    out = e.key(Key::new(KeyKind::Left)).unwrap();
    assert_eq!((out.columns, out.first, out.selected), (0, 0, Some(0)));
    // Left on a collapsed list also expands into 3 columns; digit picks from the active column.
    out = e.key(Key::new(KeyKind::Left)).unwrap();
    assert_eq!(out.columns, 3);
    out = e.key(Key::new(KeyKind::Right)).unwrap();
    assert_eq!(out.selected, Some(9));
    out = e.key(Key::ch('2', 0)).unwrap();
    assert_eq!(out.preedit, chars[10].to_string());
}
