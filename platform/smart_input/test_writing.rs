#[test]
fn shifted_english_applies_official_writing_under_windows_options() {
    let lex = Arc::new(
        Lexicon::parse("ㄋㄧˇ 你 -0.1\nㄏㄠˇ 好 -0.1\nㄔㄣ 稱 -0.1\nㄧㄣ 因 -0.1\n").unwrap(),
    );
    let type_word = |engine: &mut Engine, word: &str| {
        for ch in word.chars() {
            let mods = if ch.is_ascii_uppercase() {
                MOD_SHIFT
            } else {
                0
            };
            engine.key(Key::ch(ch.to_ascii_lowercase(), mods)).unwrap();
        }
    };

    // Upstream English under Windows input options applies canonical spellings on Enter,
    // Space, focus-loss commit, and tone-key split into Chinese, while keeping intentional casing.
    let mut engine = Engine::with_lexicon(lex.clone(), Layout::Standard);
    engine.set_windows_input_options(0);
    engine.set_mixed_input(false);
    engine
        .set_upstream_english(true, false, true, true)
        .unwrap();

    for (typed, want) in [
        ("Chatgpt", "ChatGPT"),
        ("Github", "GitHub"),
        ("Macos", "macOS"),
    ] {
        type_word(&mut engine, typed);
        assert_eq!(
            engine.key(Key::new(KeyKind::Enter)).unwrap().commit,
            want,
            "Enter {typed}"
        );

        type_word(&mut engine, typed);
        assert_eq!(
            engine.key(Key::new(KeyKind::Space)).unwrap().preedit,
            want,
            "Space {typed}"
        );
        assert_eq!(
            engine.key(Key::new(KeyKind::Enter)).unwrap().commit,
            want,
            "Space+Enter {typed}"
        );

        type_word(&mut engine, typed);
        assert_eq!(
            engine.reset(ResetMode::Commit).commit,
            want,
            "ResetCommit {typed}"
        );

        type_word(&mut engine, typed);
        type_keys(&mut engine, "su3");
        assert_eq!(
            engine.key(Key::new(KeyKind::Enter)).unwrap().commit,
            format!("{want}你"),
            "Split {typed}"
        );
    }

    // Official short acronyms whose tails look like 1st-tone readings stay English on Space.
    for (typed, want) in [("Gpt", "GPT"), ("Cpu", "CPU")] {
        type_word(&mut engine, typed);
        assert_eq!(
            engine.key(Key::new(KeyKind::Space)).unwrap().preedit,
            want,
            "Space {typed}"
        );
        assert_eq!(
            engine.key(Key::new(KeyKind::Enter)).unwrap().commit,
            want,
            "Space+Enter {typed}"
        );
    }

    // Deliberate non-plain casings remain verbatim.
    for verbatim in [
        "CHATGPT", "CHatgpt", "ChatGpt", "GithuB", "MacOs", "MacOS", "GITHUB", "MACOS", "Rust",
    ] {
        type_word(&mut engine, verbatim);
        assert_eq!(
            engine.key(Key::new(KeyKind::Enter)).unwrap().commit,
            verbatim,
            "verbatim {verbatim}"
        );
    }
    // Unfinished reading followed by mid-word Shift keeps intentional casing.
    engine.key(Key::ch('c', 0)).unwrap();
    engine.key(Key::ch('h', MOD_SHIFT)).unwrap();
    type_keys(&mut engine, "atgpt");
    assert_eq!(
        engine.key(Key::new(KeyKind::Enter)).unwrap().commit,
        "cHatgpt"
    );

    // Backspace after table-canonicalized token reopens raw typed letters; user-picked casing sticks.
    type_word(&mut engine, "Chatgpt");
    assert_eq!(
        engine.key(Key::new(KeyKind::Space)).unwrap().preedit,
        "ChatGPT"
    );
    assert_eq!(
        engine.key(Key::new(KeyKind::Backspace)).unwrap().preedit,
        "Chatgp"
    );
    assert_eq!(type_keys(&mut engine, "t ").preedit, "ChatGPT");
    let list = engine.key(Key::new(KeyKind::Down)).unwrap().candidates;
    assert_eq!(list, vec!["ChatGPT", "chatgpt", "Chatgpt", "CHATGPT"]);
    assert_eq!(engine.pick(2).unwrap().unwrap().preedit, "Chatgpt");
    assert_eq!(
        engine.key(Key::new(KeyKind::Backspace)).unwrap().preedit,
        "Chatgp"
    );
    assert_eq!(type_keys(&mut engine, "t ").preedit, "Chatgpt");
    assert_eq!(
        engine.key(Key::new(KeyKind::Enter)).unwrap().commit,
        "Chatgpt"
    );

    // ASCII state keeps typed casing verbatim without touching later Chinese-mode runs.
    engine.set_ascii(true).unwrap();
    for typed in ["Chatgpt", "Github", "Macos"] {
        type_word(&mut engine, typed);
        assert_eq!(
            engine.key(Key::new(KeyKind::Enter)).unwrap().commit,
            typed,
            "ascii {typed}"
        );
    }
    engine.set_ascii(false).unwrap();
    type_word(&mut engine, "Chatgpt");
    assert_eq!(
        engine.key(Key::new(KeyKind::Enter)).unwrap().commit,
        "ChatGPT"
    );

    // Raw-key mixing keeps Shift-typed casing verbatim by default.
    let mut mixed = Engine::with_lexicon(lex, Layout::Standard);
    mixed.set_windows_input_options(0);
    mixed.set_mixed_input(true);
    mixed
        .set_upstream_english(false, false, true, true)
        .unwrap();
    for typed in ["Chatgpt", "Github", "Macos"] {
        type_word(&mut mixed, typed);
        assert_eq!(
            mixed.key(Key::new(KeyKind::Enter)).unwrap().commit,
            typed,
            "mixed {typed}"
        );
    }
}

#[test]
fn raw_key_mixing_official_writing_switch_respects_default_and_preserves_behavior() {
    let lex = Arc::new(
        Lexicon::parse(
            "ㄋㄧˇ 你 -0.1\nㄏㄠˇ 好 -0.1\nㄎㄞ 開 -0.1\nㄕˋ 是 -0.1\nㄓˊ 值 -0.1\n\
                 ㄔㄣ 稱 -0.1\nㄧㄣ 因 -0.1\nㄇㄛ 摸 -0.1\nㄧㄛ 唷 -0.1\nㄕㄨㄛ 說 -0.1\n\
                 ㄨㄛˇ 我 -0.1\n",
        )
        .unwrap(),
    );
    let type_word = |engine: &mut Engine, word: &str| {
        for ch in word.chars() {
            let mods = if ch.is_ascii_uppercase() {
                MOD_SHIFT
            } else {
                0
            };
            engine.key(Key::ch(ch.to_ascii_lowercase(), mods)).unwrap();
        }
    };

    // Default off: existing raw-key mixing casing stays unchanged.
    let mut off = Engine::with_lexicon(lex.clone(), Layout::Standard);
    off.set_windows_input_options(0);
    off.set_mixed_input(true);
    for typed in ["Chatgpt", "chatgpt", "Github", "Macos"] {
        type_word(&mut off, typed);
        assert_eq!(
            off.key(Key::new(KeyKind::Enter)).unwrap().commit,
            typed,
            "off Enter {typed}"
        );
        type_word(&mut off, typed);
        assert_eq!(
            off.reset(ResetMode::Commit).commit,
            typed,
            "off ResetCommit {typed}"
        );
    }

    // Enabled on: applies upstream official spelling table while preserving raw-key mixing rules.
    let mut engine = Engine::with_lexicon(lex.clone(), Layout::Standard);
    engine.set_windows_input_options(1 << 20);
    engine.set_mixed_input(true);
    engine.set_mixed_english_writing(true);

    for (typed, want) in [
        ("Chatgpt", "ChatGPT"),
        ("chatgpt", "ChatGPT"),
        ("Github", "GitHub"),
        ("github", "GitHub"),
        ("Macos", "macOS"),
        ("macos", "macOS"),
    ] {
        type_word(&mut engine, typed);
        assert_eq!(
            engine.key(Key::new(KeyKind::Enter)).unwrap().commit,
            want,
            "Enter {typed}"
        );

        type_word(&mut engine, typed);
        assert_eq!(
            engine.key(Key::new(KeyKind::Space)).unwrap().preedit,
            format!("{want} "),
            "Space {typed}"
        );
        assert_eq!(
            engine.key(Key::new(KeyKind::Enter)).unwrap().commit,
            format!("{want} "),
            "Space+Enter {typed}"
        );

        type_word(&mut engine, typed);
        assert_eq!(
            engine.reset(ResetMode::Commit).commit,
            want,
            "ResetCommit {typed}"
        );

        type_word(&mut engine, typed);
        assert_eq!(
            engine.insert_windows_literal("，").unwrap().preedit,
            format!("{want}，"),
            "Punct {typed}"
        );
        assert_eq!(
            engine.key(Key::new(KeyKind::Enter)).unwrap().commit,
            format!("{want}，"),
            "Punct+Enter {typed}"
        );

        type_word(&mut engine, typed);
        type_keys(&mut engine, "su3");
        assert_eq!(
            engine.key(Key::new(KeyKind::Enter)).unwrap().commit,
            format!("{want}你"),
            "OrderedZh {typed}"
        );
    }

    // Lowercase official word followed by reordered Chinese reading still splits and canonicalizes.
    type_keys(&mut engine, "chatgptus3");
    assert_eq!(
        engine.key(Key::new(KeyKind::Enter)).unwrap().commit,
        "ChatGPT你"
    );

    // Official table words whose tails match 1st-tone readings stay English on Space.
    for (typed, want) in [
        ("Openai", "OpenAI "),
        ("openai", "OpenAI "),
        ("Comfyui", "ComfyUI "),
        ("Gpt", "GPT "),
        ("Cpu", "CPU "),
        ("gui", "GUI "),
    ] {
        type_word(&mut engine, typed);
        assert_eq!(
            engine.key(Key::new(KeyKind::Space)).unwrap().preedit,
            want,
            "TableSpace {typed}"
        );
        assert_eq!(
            engine.key(Key::new(KeyKind::Enter)).unwrap().commit,
            want,
            "TableSpace+Enter {typed}"
        );
    }

    // Deliberate non-plain casings and non-table words remain verbatim.
    for verbatim in [
        "CHATGPT", "CHatgpt", "ChatGpt", "cHatgpt", "GithuB", "MacOs", "MacOS", "GITHUB", "MACOS",
        "Rust", "rust",
    ] {
        type_word(&mut engine, verbatim);
        assert_eq!(
            engine.key(Key::new(KeyKind::Enter)).unwrap().commit,
            verbatim,
            "verbatim {verbatim}"
        );
    }

    // Duplicate-key tolerance, Shift-prefix Chinese resume, early tone, and reordered first tone stay intact.
    engine.set_mixed_tolerance(true);
    assert_eq!(type_keys(&mut engine, "ccl3").preedit, "好");
    assert_eq!(engine.key(Key::new(KeyKind::Enter)).unwrap().commit, "好");
    assert_eq!(type_keys(&mut engine, "ssu3").preedit, "你");
    assert_eq!(engine.key(Key::new(KeyKind::Enter)).unwrap().commit, "你");
    assert_eq!(type_keys(&mut engine, "css ").preedit, "CSS ");
    assert_eq!(engine.key(Key::new(KeyKind::Enter)).unwrap().commit, "CSS ");
    assert_eq!(type_keys(&mut engine, "jig ").preedit, "說");
    assert_eq!(engine.key(Key::new(KeyKind::Enter)).unwrap().commit, "說");
    assert_eq!(type_keys(&mut engine, "s3u").preedit, "s3u");
    assert_eq!(engine.key(Key::new(KeyKind::Enter)).unwrap().commit, "你");
    for (prefix, suffix, expected) in [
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
            "{prefix}+{suffix}"
        );
    }

    // Caps Lock (caps_lock_english=0): all-caps stays verbatim, Shift-lowercase canonicalizes.
    for ch in "CHATGPT".chars() {
        engine
            .key_with_latin(Key::ch(ch.to_ascii_lowercase(), 0), Some(ch))
            .unwrap();
    }
    assert_eq!(
        engine.key(Key::new(KeyKind::Enter)).unwrap().commit,
        "CHATGPT"
    );
    for ch in "gemini".chars() {
        engine
            .key_with_latin(Key::ch(ch, MOD_SHIFT), Some(ch))
            .unwrap();
    }
    for ch in "CL3".chars() {
        let lower = ch.to_ascii_lowercase();
        engine
            .key_with_latin(Key::ch(lower, 0), ch.is_ascii_alphabetic().then_some(ch))
            .unwrap();
    }
    assert_eq!(
        engine.key(Key::new(KeyKind::Enter)).unwrap().commit,
        "Gemini好"
    );

    // ASCII state never rewrites.
    engine.set_ascii(true).unwrap();
    type_word(&mut engine, "Chatgpt");
    assert_eq!(
        engine.key(Key::new(KeyKind::Enter)).unwrap().commit,
        "Chatgpt"
    );
    engine.set_ascii(false).unwrap();

    // Setting mixed_english_writing while raw-key mixing is off does not leak into non-mixed mode.
    let mut plain = Engine::with_lexicon(lex.clone(), Layout::Standard);
    plain.set_windows_input_options(0);
    plain.set_mixed_input(false);
    plain.set_mixed_english_writing(true);
    assert_eq!(plain.mixed_english_writing("chatgpt"), "chatgpt");
    assert!(!plain.windows_english_word("chatgpt"));
}

#[test]
fn names_of_several_words_are_written_with_their_spaces() {
    for (lower, writing) in multiword_names() {
        assert!(
            writing.contains(' ')
                && writing
                    .split(' ')
                    .all(|word| !word.is_empty() && word.bytes().all(|b| b.is_ascii_alphabetic()))
                && lower.len() <= ENGLISH_RUN_MAX,
            "{writing}"
        );
        assert!(
            !english_table().contains_key(lower),
            "upstream has {writing}"
        );
    }
    let lex = Arc::new(Lexicon::parse("ㄋㄧˇ 你 -0.1\n").unwrap());
    let mut upstream = Engine::with_lexicon(lex.clone(), Layout::Standard);
    upstream.set_windows_input_options(0);
    upstream
        .set_upstream_english(true, false, true, true)
        .unwrap();
    let mut mixed = Engine::with_lexicon(lex, Layout::Standard);
    mixed.set_windows_input_options(0);
    mixed.set_mixed_input(true);
    mixed.set_mixed_english_writing(true);
    let type_word = |engine: &mut Engine, word: &str| {
        for ch in word.chars() {
            let mods = if ch.is_ascii_uppercase() {
                MOD_SHIFT
            } else {
                0
            };
            engine.key(Key::ch(ch.to_ascii_lowercase(), mods)).unwrap();
        }
    };
    let mut check = |typed: &str, want: &str| {
        for (mode, engine) in [("upstream", &mut upstream), ("mixed", &mut mixed)] {
            type_word(engine, typed);
            let commit = engine.key(Key::new(KeyKind::Enter)).unwrap().commit;
            assert_eq!(commit, want, "{mode} {typed}");
        }
    };
    check("Claudecode", "Claude Code");
    check("Visualstudiocode", "Visual Studio Code");
    for verbatim in ["ClaudeCode", "CLAUDECODE", "Claudecodes"] {
        check(verbatim, verbatim);
    }
    check("Claude", "Claude");

    for typed in ["claudecode", "Claudecode"] {
        for engine in [&mut upstream, &mut mixed] {
            type_word(engine, typed);
            let preedit = engine.key(Key::new(KeyKind::Space)).unwrap().preedit;
            assert_eq!(preedit.trim_end(), "Claude Code", "Space {typed}");
            engine.reset(ResetMode::Discard);
        }
        type_word(&mut mixed, typed);
        type_keys(&mut mixed, "su3");
        let commit = mixed.key(Key::new(KeyKind::Enter)).unwrap().commit;
        assert_eq!(commit, "Claude Code你", "{typed}");
    }

    // The typed letters stay one pick away, and Backspace gives them back.
    type_word(&mut upstream, "Claudecode");
    upstream.key(Key::new(KeyKind::Space)).unwrap();
    let list = upstream.key(Key::new(KeyKind::Down)).unwrap().candidates;
    assert_eq!(
        list,
        ["Claude Code", "claudecode", "Claudecode", "CLAUDECODE"]
    );
    assert_eq!(upstream.pick(1).unwrap().unwrap().preedit, "claudecode");
    upstream.reset(ResetMode::Discard);
    type_word(&mut upstream, "Claudecode");
    upstream.key(Key::new(KeyKind::Space)).unwrap();
    assert_eq!(
        upstream.key(Key::new(KeyKind::Backspace)).unwrap().preedit,
        "Claudecod"
    );
    upstream.reset(ResetMode::Discard);

    // Neither the ASCII state nor the switch turned off writes names.
    mixed.set_mixed_english_writing(false);
    type_word(&mut mixed, "claudecode");
    assert_eq!(
        mixed.key(Key::new(KeyKind::Enter)).unwrap().commit,
        "claudecode"
    );
    upstream.set_ascii(true).unwrap();
    type_word(&mut upstream, "Claudecode");
    assert_eq!(
        upstream.key(Key::new(KeyKind::Enter)).unwrap().commit,
        "Claudecode"
    );
}

#[test]
fn raw_key_tone_early_recovers_readings_and_keeps_literals() {
    let lex = Arc::new(
        Lexicon::parse(
            "ㄋㄧˇ 你 -0.1\nㄆㄚˊ 爬 -0.1\nㄅㄚˋ 爸 -0.1\nㄉㄚˋ 大 -0.1\nㄇㄟˇ 美 -0.1\n",
        )
        .unwrap(),
    );
    let mut engine = Engine::with_lexicon(lex, Layout::Standard);
    engine.set_mixed_input(true);
    // The medial can also start the following reading (w4 + u0r3).
    // Resolve the ambiguous three-key fragment when Enter confirms it.
    assert_eq!(type_keys(&mut engine, "s3u").preedit, "s3u");
    assert_eq!(engine.key(Key::new(KeyKind::Enter)).unwrap().commit, "你");
    for (keys, expected) in [
        ("q68", "爬"),
        ("148", "爸"),
        ("248", "大"),
        ("a3o", "a3o"),
        ("1234567890", "1234567890"),
    ] {
        assert_eq!(type_keys(&mut engine, keys).preedit, expected, "{keys}");
        assert_eq!(
            engine.key(Key::new(KeyKind::Enter)).unwrap().commit,
            expected,
            "{keys}"
        );
    }
}

#[test]
fn english_run_and_ascii_preserve_non_shift_modifiers() {
    let lex = Arc::new(Lexicon::parse("ㄋㄧˇ 你 -0.1\n").unwrap());
    let mut engine = Engine::with_lexicon(lex, Layout::Standard);
    engine
        .set_upstream_english(true, false, true, true)
        .unwrap();
    engine.key(Key::ch('a', MOD_SHIFT)).unwrap();
    let before = engine.key(Key::ch('b', 0)).unwrap();
    assert_eq!(before.preedit, "Ab");
    let opt = engine.key(Key::ch('a', MOD_OPTION)).unwrap();
    assert!(opt.handled && opt.commit.is_empty());
    assert_eq!(opt.preedit, "Ab");
    let ctrl = engine.key(Key::ch('a', MOD_CONTROL)).unwrap();
    assert!(!ctrl.handled && ctrl.commit.is_empty());
    assert_eq!(ctrl.preedit, "Ab");
    engine.reset(ResetMode::Discard);
    engine.set_ascii(true).unwrap();
    assert_eq!(engine.key(Key::ch('a', 0)).unwrap().preedit, "a");
    let ascii_opt = engine.key(Key::ch('a', MOD_OPTION)).unwrap();
    assert!(!ascii_opt.handled && ascii_opt.preedit == "a");
}

#[test]
fn windows_url_preserves_case_and_ascii_punctuation() {
    for mixed in [true, false] {
        let mut engine = engine();
        engine.set_windows_input_options(1 << 20);
        engine.set_mixed_input(mixed);
        engine.set_mixed_english_writing(true);
        engine
            .set_upstream_english(!mixed, true, true, true)
            .unwrap();
        type_keys(&mut engine, "https");
        assert_eq!(
            engine.key(Key::new(KeyKind::Enter)).unwrap().commit,
            "https"
        );
        type_keys(&mut engine, "https");
        let colon = engine.key(Key::ch(';', MOD_SHIFT)).unwrap();
        assert_eq!(colon.preedit, "https:", "mixed={mixed}");
        for ch in "//example.org/A3?x=1&y=2".chars() {
            let key = match ch {
                'A' => Key::ch('a', MOD_SHIFT),
                '?' => Key::ch('/', MOD_SHIFT),
                '&' => Key::ch('7', MOD_SHIFT),
                _ => Key::ch(ch, 0),
            };
            assert!(engine.key(key).unwrap().commit.is_empty());
        }
        assert_eq!(
            engine.key(Key::new(KeyKind::Enter)).unwrap().commit,
            "https://example.org/A3?x=1&y=2"
        );
        assert_eq!(engine.key(Key::ch(';', MOD_SHIFT)).unwrap().preedit, "：");
    }
}
