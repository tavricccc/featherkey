#[test]
#[ignore = "Reads the built data and model in dist/data; scripts/verify.ps1 and the release job run it after the build"]
fn tone3_sandhi_and_auto_english_coexist_with_windows_modes() {
    let data = test_data_root();
    let model = data.join("models/builtin/bigram.sjlm");
    for right in [false, true] {
        for mixed in [false, true] {
            let mut e = Engine::new_with_personal(
                &data,
                Layout::Standard,
                None,
                shanjie_core::engine::PACK_ALL,
            )
            .unwrap();
            e.load_lm(&model).unwrap();
            e.set_windows_input_options((1 << 21) | (1 << 23));
            e.set_key_scheme(right as u32).unwrap();
            e.set_mixed_input(mixed);
            e.set_upstream_english(!mixed, false, true, true).unwrap();
            assert!(e.tone3());
            assert!(
                e.auto_table_loaded(),
                "english.tsv must load through Windows resident cache"
            );

            for (keys, want) in [
                ("ji6vu;3", "我想"),
                ("vul6ru,7", "小姐"),
                ("xu4c97", "厲害"),
                ("5 2l7", "知道"),
                ("bk4w/ w/ ", "熱騰騰"),
            ] {
                e.reset(ResetMode::Discard);
                let out = press(&mut e, keys);
                assert_eq!(out.preedit, want, "right={right} mixed={mixed} keys={keys}");
                assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit, want);
            }

            // 506 and 107 stay literal digits in both the upstream digit layer and raw-key mixing.
            for digits in ["506", "107"] {
                e.reset(ResetMode::Discard);
                assert_eq!(
                    press(&mut e, digits).preedit,
                    digits,
                    "right={right} mixed={mixed}"
                );
                assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit, digits);
            }

            // Turning tone3 off stops third-tone sandhi, colloquial neutral syllables, and `colloq` rows.
            e.set_tone3(false).unwrap();
            for (keys, blocked) in [
                ("ji6vu;3", "我想"),
                ("xu4c97", "厲害"),
                ("bk4w/ w/ ", "熱騰騰"),
            ] {
                e.reset(ResetMode::Discard);
                assert_ne!(
                    press(&mut e, keys).preedit,
                    blocked,
                    "tone3 off right={right} mixed={mixed} keys={keys}"
                );
            }
            e.set_tone3(true).unwrap();
            e.reset(ResetMode::Discard);

            // Closing-key auto-English runs in upstream English mode (overwrite=0) and stays out of raw-key mixing.
            let speech = press(&mut e, "speech ");
            if !mixed {
                check_auto_token(&mut e, right, speech);
                check_tone_hint(&mut e, right);
            } else {
                assert_eq!(
                    speech.preedit, "speech ",
                    "raw-key mixing keeps its own literal space"
                );
            }
        }
    }
}

fn check_one_symbol_typo(layout: Layout, mixed: bool, right: bool) {
    let data = test_data_root();
    for profile in [Profile::Chat, Profile::Formal] {
        let mut engine = Engine::new_with_personal(&data, layout, None, 0).unwrap();
        engine
            .load_lm(&data.join("models/builtin/bigram.sjlm"))
            .unwrap();
        engine.set_profile(profile).unwrap();
        engine.set_windows_input_options(1 << 23);
        engine.set_key_scheme(right as u32).unwrap();
        engine
            .set_upstream_english(!mixed, true, true, true)
            .unwrap();
        engine.set_mixed_input(mixed);
        engine.set_fuzzy(32).unwrap();
        engine.set_learning(true);
        for action in 0..3 {
            check_typo_action(&mut engine, layout, mixed, right, action);
        }
        engine.set_fuzzy(0).unwrap();
    }
}

#[test]
#[ignore = "Reads the built data and model in dist/data"]
fn one_symbol_typo_standard_raw_mixing_left_anchor() {
    check_one_symbol_typo(Layout::Standard, true, false);
}

#[test]
#[ignore = "Reads the built data and model in dist/data"]
fn one_symbol_typo_eten_upstream_english_right_anchor() {
    check_one_symbol_typo(Layout::Eten, false, true);
}

#[test]
#[ignore = "Reads the built data and model in dist/data"]
fn abbreviation_uses_r3_predictions_without_raw_key_mixing() {
    let data = test_data_root();
    for layout in [Layout::Standard, Layout::Eten] {
        let mut engine = Engine::new_with_personal(
            &data,
            layout,
            None,
            shanjie_core::engine::PACK_ACG
                | shanjie_core::engine::PACK_IT
                | shanjie_core::engine::PACK_MEME
                | shanjie_core::engine::PACK_BEAUTY,
        )
        .unwrap();
        engine
            .load_lm(&data.join("models/builtin/bigram.sjlm"))
            .unwrap();
        engine.set_prediction(true).unwrap();
        for mixed in [false, true] {
            engine.set_abbreviation(true).unwrap();
            engine
                .set_upstream_english(!mixed, false, true, true)
                .unwrap();
            engine.set_mixed_input(mixed);
            for (symbols, expected) in [
                ("ㄇㄊ", "明天"),
                ("ㄇㄅㄈ", "沒辦法"),
                ("ㄗㄨㄟㄐㄧㄣ", "最近"),
            ] {
                engine.reset(ResetMode::Discard);
                let mut snapshot = engine.set_prediction(true).unwrap();
                for symbol in symbols.chars() {
                    snapshot = engine
                        .key(Key::ch(layout.key_of_symbol(symbol).unwrap(), 0))
                        .unwrap();
                }
                assert_eq!(
                    snapshot.candidates.first().map(String::as_str),
                    Some(expected),
                    "eten={} mixed={mixed} symbols={symbols}",
                    layout == Layout::Eten
                );
                let picked = engine.pick(0).unwrap().unwrap();
                assert_eq!(picked.preedit, expected);
                engine.key(Key::new(KeyKind::End)).unwrap();
                assert_eq!(
                    engine.key(Key::new(KeyKind::Enter)).unwrap().commit,
                    expected
                );
            }
            engine.set_abbreviation(false).unwrap();
            engine.set_mixed_input(mixed);
        }
    }
}

fn check_auto_token(e: &mut Engine, right: bool, speech: shanjie_core::engine::Output) {
    assert_eq!(speech.preedit, "speech", "right={right}");
    assert_eq!(
        speech.english_run_utf16_len, 0,
        "Space auto-English produces a finished token"
    );
    let speech_snapshot = shanjie_shell::protocol::Snapshot {
        preedit: speech.preedit.clone(),
        english_run_utf16_start: speech.english_run_utf16_start,
        english_run_utf16_len: speech.english_run_utf16_len,
        ..Default::default()
    };
    assert_eq!(
        shanjie_shell::input::panel_view(speech_snapshot.clone(), false, true)
            .english_run_utf16_len,
        0
    );
    assert_eq!(
        shanjie_shell::input::panel_view(speech_snapshot, false, false).english_run_utf16_len,
        0
    );
    let token_cands = e.key(Key::new(KeyKind::Down)).unwrap().candidates;
    assert_eq!(
        token_cands[0], "speech",
        "right={right} token_cands={token_cands:?}"
    );
    assert!(
        token_cands.iter().any(|w| w == "SPEECH") && token_cands.len() >= 4,
        "right={right} token_cands={token_cands:?}"
    );
    let picked_upper = token_cands.iter().position(|w| w == "SPEECH").unwrap();
    assert_eq!(
        e.pick(picked_upper).unwrap().unwrap().preedit,
        "SPEECH",
        "right={right}"
    );
    let token_cands2 = e.key(Key::new(KeyKind::Down)).unwrap().candidates;
    let zh_idx = token_cands2.len() - 1;
    let picked_zh = e.pick(zh_idx).unwrap().unwrap();
    assert_eq!(
        picked_zh.preedit, token_cands2[zh_idx],
        "right={right} zh fallback"
    );
    assert_ne!(picked_zh.preedit, "SPEECH", "right={right}");

    e.reset(ResetMode::Discard);
    assert_eq!(press(e, "speech ").preedit, "speech", "right={right}");
    let undone = e.key(Key::new(KeyKind::Esc)).unwrap();
    assert!(
        !undone.preedit.is_empty() && undone.preedit != "speech",
        "Esc undoes Space auto-English"
    );
    let (cands, last_page_len) = all_candidates(e);
    assert!(
        cands.len() >= 2 && cands[cands.len() - 2..] == ["speech", "SPEECH"],
        "right={right} cands={cands:?}"
    );
    let upper_idx = last_page_len - 1;
    assert_eq!(
        e.pick(upper_idx).unwrap().unwrap().preedit,
        "SPEECH",
        "right={right}"
    );
}

fn check_tone_hint(e: &mut Engine, right: bool) {
    // Tone-key auto-English opens an English run; PR #121 english_hint controls only the panel hint
    // without altering the run underline or Esc replay.
    e.reset(ResetMode::Discard);
    let tone_run = press(e, "ps4");
    assert_eq!(tone_run.preedit, "ps4", "right={right}");
    assert_eq!(tone_run.english_run_utf16_len, 3, "right={right}");
    let run_snapshot = shanjie_shell::protocol::Snapshot {
        preedit: tone_run.preedit.clone(),
        english_run_utf16_start: tone_run.english_run_utf16_start,
        english_run_utf16_len: tone_run.english_run_utf16_len,
        ..Default::default()
    };
    assert_eq!(
        shanjie_shell::input::panel_view(run_snapshot.clone(), false, true).english_run_utf16_len,
        3
    );
    let hidden = shanjie_shell::input::panel_view(run_snapshot.clone(), false, false);
    assert!(hidden.preedit.is_empty() && hidden.english_run_utf16_len == 0);
    let underlined = shanjie_shell::input::panel_view(run_snapshot, true, false);
    assert!(underlined.preedit == "ps4" && underlined.english_run_utf16_len == 3);
    let replayed = e.key(Key::new(KeyKind::Esc)).unwrap();
    assert!(
        replayed.english_run_utf16_len == 0
            && !replayed.preedit.is_empty()
            && replayed.preedit != "ps4",
        "right={right} replayed={}",
        replayed.preedit
    );
}

fn check_typo_action(engine: &mut Engine, layout: Layout, mixed: bool, right: bool, action: usize) {
    let target = if action == 0 { "想" } else { "小" };
    let expected = format!("我{target}去");
    engine.set_left_context("測試");
    for syllable in ["ㄨㄛˇ", "ㄒㄧㄟˇ", "ㄑㄩˋ"] {
        for symbol in syllable.chars() {
            let key = layout
                .key_of_tone(symbol)
                .or_else(|| layout.key_of_symbol(symbol))
                .unwrap();
            engine.key(Key::ch(key, 0)).unwrap();
        }
    }
    engine.key(Key::new(KeyKind::Home)).unwrap();
    engine.key(Key::new(KeyKind::Right)).unwrap();
    if !right {
        engine.key(Key::new(KeyKind::Right)).unwrap();
    }
    let opened = engine.key(Key::new(KeyKind::Down)).unwrap();
    let selected = opened
        .candidates
        .iter()
        .position(|word| word == target)
        .unwrap_or_else(|| {
            panic!(
                "eten={} mixed={mixed} right={right}: {:?}",
                layout == Layout::Eten,
                opened.candidates
            )
        });
    if action == 2 {
        for _ in 0..selected {
            engine.key(Key::new(KeyKind::Right)).unwrap();
        }
        engine
            .key(Key {
                modifiers: shanjie_core::engine::MOD_COMMAND,
                ..Key::new(KeyKind::Backspace)
            })
            .unwrap();
        assert!(engine
            .learner()
            .records()
            .iter()
            .all(|record| record.word != target));
        engine.reset(ResetMode::Discard);
    } else {
        let picked = engine.pick(selected).unwrap().unwrap();
        assert_eq!(picked.preedit, expected, "mixed={mixed} right={right}");
        engine.key(Key::new(KeyKind::End)).unwrap();
        assert_eq!(
            engine.key(Key::new(KeyKind::Enter)).unwrap().commit,
            expected
        );
        if action == 1 {
            let learned: Vec<_> = engine
                .learner()
                .records()
                .iter()
                .map(|record| (&record.reading, &record.word))
                .collect();
            assert!(
                engine
                    .learner()
                    .records()
                    .iter()
                    .any(|record| record.word == target),
                "mixed={mixed} right={right} target={target} learned={learned:?}"
            );
        }
    }
    assert!(engine
        .learner()
        .records()
        .iter()
        .all(|record| record.reading.iter().all(|reading| reading != "ㄒㄧㄟˇ")));
}

fn all_candidates(e: &mut Engine) -> (Vec<String>, usize) {
    let mut out = e.key(Key::new(KeyKind::Down)).unwrap();
    let total = out.total as usize;
    let mut items = Vec::with_capacity(total);
    let mut last_page_len = out.candidates.len();
    while items.len() < total {
        last_page_len = out.candidates.len();
        for cand in &out.candidates {
            if items.len() < total {
                items.push(cand.clone());
            }
        }
        if items.len() < total {
            out = e.key(Key::new(KeyKind::Space)).unwrap();
        }
    }
    (items, last_page_len)
}
