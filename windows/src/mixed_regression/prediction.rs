fn check_upstream_english_digit_candidates(prediction: bool) {
    let data = test_data_root();
    let model = data.join("models/builtin/bigram.sjlm");
    let mut e = Engine::new(&data, Layout::Standard).unwrap();
    e.load_lm(&model).unwrap();
    e.set_windows_input_options(1 << 23);
    e.set_key_scheme(0).unwrap();
    e.set_prediction(prediction).unwrap();
    e.set_mixed_input(false);
    e.set_upstream_english(true, true, true, true).unwrap();

    // A lone digit key shows the digit; Down lists upstream's digit items (the digit and its full-width form)
    // after any prediction row, without the key's Zhuyin symbol.
    assert_eq!(e.key(Key::ch('1', 0)).unwrap().preedit, "1");
    let mut out = e.key(Key::new(KeyKind::Down)).unwrap();
    let mut listed = out.candidates.clone();
    while (out.first as usize + out.candidates.len()) < out.total as usize {
        out = e.key(Key::new(KeyKind::Space)).unwrap();
        listed.extend(out.candidates.iter().cloned());
    }
    let digit = listed
        .iter()
        .position(|w| w == "1")
        .expect("the digit is listed");
    assert_eq!(
        listed.get(digit + 1).map(String::as_str),
        Some("１"),
        "prediction={prediction} cands={listed:?}"
    );
    assert!(
        !listed.iter().any(|w| w == "ㄅ"),
        "prediction={prediction} cands={listed:?}"
    );

    // 1 + Space, 1 + Enter and 184 keep their existing upstream-English behavior.
    e.reset(ResetMode::Discard);
    e.key(Key::ch('1', 0)).unwrap();
    assert_eq!(e.key(Key::new(KeyKind::Space)).unwrap().preedit, "1 ");
    e.reset(ResetMode::Discard);
    e.key(Key::ch('1', 0)).unwrap();
    assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit, "1");
    e.reset(ResetMode::Discard);
    for ch in "184".chars() {
        e.key(Key::ch(ch, 0)).unwrap();
    }
    assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit, "爸");
}

#[test]
#[ignore = "Reads the built data and model in dist/data; scripts/verify.ps1 runs it after the build"]
fn upstream_english_digits_left_anchor_prediction_on() {
    check_upstream_english_digit_candidates(true);
}

#[test]
#[ignore = "Reads the built data and model in dist/data; scripts/verify.ps1 and the release job run it after the build"]
fn fast_typing_digits_recover_reordered_syllables_in_upstream_english_mode() {
    let data = test_data_root();
    let mut e = Engine::new_with_personal(
        &data,
        Layout::Standard,
        None,
        shanjie_core::engine::PACK_ALL,
    )
    .unwrap();
    e.load_lm(&data.join("models/builtin/bigram.sjlm")).unwrap();
    e.set_profile(shanjie_core::lm::Profile::Chat).unwrap();
    e.set_prediction(true).unwrap();
    e.set_windows_input_options(1 << 21);
    e.set_upstream_english(true, true, true, true).unwrap();
    e.set_mixed_input(false);

    for (keys, want) in [
        ("9x6", "來"),
        ("8d ", "咖"),
        ("8e ", "嘎"),
        ("8w ", "他"),
        ("9w4", "太"),
    ] {
        e.reset(shanjie_core::engine::ResetMode::Discard);
        let mut preedit = String::new();
        for ch in keys.chars() {
            let out = if ch == ' ' {
                e.key(Key::new(KeyKind::Space)).unwrap()
            } else {
                e.key(Key::ch(ch, 0)).unwrap()
            };
            preedit = out.preedit;
        }
        assert_eq!(preedit, want, "keys={keys}");
    }
    // Upstream PR #80 (english.tsv) reads context-free reversed "o1 " as English "o1"
    // at the closing key (Revert::Auto) with Esc restoring "杯"; with auto-English off it stays "杯".
    e.reset(shanjie_core::engine::ResetMode::Discard);
    e.key(Key::ch('o', 0)).unwrap();
    e.key(Key::ch('1', 0)).unwrap();
    assert_eq!(
        e.key(Key::new(KeyKind::Space)).unwrap().preedit,
        "o1",
        "keys=o1  (auto-English on)"
    );
    assert_eq!(
        e.key(Key::new(KeyKind::Esc)).unwrap().preedit,
        "杯",
        "Esc restores o1  to 杯"
    );
    e.set_english_auto(false).unwrap();
    e.reset(shanjie_core::engine::ResetMode::Discard);
    e.key(Key::ch('o', 0)).unwrap();
    e.key(Key::ch('1', 0)).unwrap();
    assert_eq!(
        e.key(Key::new(KeyKind::Space)).unwrap().preedit,
        "杯",
        "keys=o1  (auto-English off)"
    );
    e.set_english_auto(true).unwrap();

    // 連續快打整句測試：倒序按鍵流是否能正確辨識為中文，而非退化為英數字串
    e.reset(shanjie_core::engine::ResetMode::Discard);
    let mut sentence_preedit = String::new();
    let sentence_keys = "g4z.3vm ul49x6o1 8d zo wu6gp6";
    for ch in sentence_keys.chars() {
        let out = if ch == ' ' {
            e.key(Key::new(KeyKind::Space)).unwrap()
        } else {
            e.key(Key::ch(ch, 0)).unwrap()
        };
        sentence_preedit = out.preedit;
    }
    assert_eq!(
        sentence_preedit, "是否需要來杯咖啡提神",
        "fast typing whole sentence"
    );

    check_prediction_guard(&mut e);
}

fn check_prediction_guard(e: &mut Engine) {
    // Upstream v1.2.0 (#304/#393) offers reordered digit candidates whenever
    // `english_reversal_guard` is enabled, or when Windows raw-key mixing is on.
    e.set_prediction(false).unwrap();
    for (upstream, guard) in [(false, false), (false, true), (true, false), (true, true)] {
        e.reset(shanjie_core::engine::ResetMode::Discard);
        e.set_upstream_english(upstream, true, true, guard).unwrap();
        e.set_mixed_input(false);
        e.insert_windows_literal("823").unwrap();
        let out = e.key(Key::new(KeyKind::Down)).unwrap();
        assert_eq!(
            out.candidates.iter().any(|word| word == "打"),
            guard,
            "upstream={upstream} guard={guard}: {:?}",
            out.candidates
        );
    }
    e.reset(shanjie_core::engine::ResetMode::Discard);
    e.set_upstream_english(false, true, true, false).unwrap();
    e.set_mixed_input(true);
    e.insert_windows_literal("823").unwrap();
    assert!(e
        .key(Key::new(KeyKind::Down))
        .unwrap()
        .candidates
        .iter()
        .any(|word| word == "打"));

    e.reset(shanjie_core::engine::ResetMode::Discard);
    e.set_mixed_input(false);
    e.set_upstream_english(true, true, true, true).unwrap();
    for digits in ["1234567890", "3.14", "2026/11/08", "2026-11-08"] {
        let commits = [false, true].map(|guard| {
            e.reset(shanjie_core::engine::ResetMode::Discard);
            e.set_upstream_english(true, true, true, guard).unwrap();
            for ch in digits.chars() {
                e.key(Key::ch(ch, 0)).unwrap();
            }
            e.key(Key::new(KeyKind::Enter)).unwrap().commit
        });
        assert_eq!(
            commits[1], commits[0],
            "digit scoring must stay consistent: {digits}"
        );
    }
    e.reset(shanjie_core::engine::ResetMode::Discard);
    for ch in "RTX4090".chars() {
        let modifiers = if ch.is_ascii_uppercase() {
            MOD_SHIFT
        } else {
            0
        };
        e.key(Key::ch(ch, modifiers)).unwrap();
    }
    assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit, "RTX4090");
}

#[test]
#[ignore = "Reads the built data and model in dist/data; scripts/verify.ps1 and the release job run it after the build"]
fn raw_mixing_completes_english_words_with_builtin_data() {
    let data = test_data_root();
    let mut e = Engine::new(&data, Layout::Standard).unwrap();
    e.load_lm(&data.join("models/builtin/bigram.sjlm")).unwrap();
    e.set_windows_input_options(0);
    e.set_mixed_input(true);
    e.set_mixed_english_writing(false);
    e.set_prediction(true).unwrap();
    for (keys, shown) in [("win", "windows"), ("su3win", "你windows")] {
        let out = press(&mut e, keys);
        assert_eq!(out.selected, None);
        let index = out
            .candidates
            .iter()
            .position(|word| word == "windows")
            .unwrap_or_else(|| panic!("windows is not in {:?}", out.candidates));
        e.key(Key::new(KeyKind::Tab)).unwrap();
        let digit = char::from_digit(index as u32 + 1, 10).unwrap();
        assert_eq!(e.key(Key::ch(digit, 0)).unwrap().preedit, shown);
        assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit, shown);
    }
}
