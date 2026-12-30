#[test]
#[ignore = "Reads the built data and model in dist/data; scripts/verify.ps1 and the release job run it after the build"]
fn mixed_sentences_recover_reordered_syllables() {
    let data = test_data_root();
    let mut e = Engine::new(&data, Layout::Standard).unwrap();
    e.load_lm(&data.join("models/builtin/bigram.sjlm")).unwrap();
    let colloquial = data.join("models/builtin/colloquial.sjlm");
    if colloquial.exists() {
        e.load_colloquial(&colloquial).unwrap();
    }
    e.set_mixed_input(true);

    e.set_upstream_english(false, true, true, true).unwrap();
    for profile in [Profile::Chat, Profile::Formal] {
        e.set_profile(profile).unwrap();
        for space_symbols in [false, true] {
            let base_opts =
                (1 << 21) | (1 << 22) | (1 << 23) | if space_symbols { 0 } else { 1 << 20 };
            e.set_windows_input_options(base_opts);

            let want_think_de = "把它想得太簡單";
            let want_think_di = "把它想得太簡單";

            for (keys, want) in [
                ("1838w vu;32k69w4u0r320 ", want_think_de),
                ("8138w ;uv3k269w4u0r320 ", want_think_de),
                ("1838w vu;32k79w4u0r320 ", want_think_di),
                ("1838w ;uv3k279w4u0r320 ", want_think_di),
                ("xu06vm4823n0 h4", "連續打三次"),
                ("w4u0r3", "w4減"),
                ("ur/ ", "經"),
                ("jig ", "說"),
                ("su3jig kg6ka7", "妳說什麼"),
                ("ji3urp wu0 jig 8jc4", "我今天說話"),
                ("flu ap6", "敲門"),
                ("jot z/ ", "吹風"),
                ("ul41j4ul4jt fm4y.3y.3u8 ", "要不要出去走走呀"),
                ("ul41j4ul4jt fm4.y3.y3u8 ", "要不要出去走走呀"),
                (
                    "1j4cl3u4n ji3urp wu0 ao6u.3g6ur0 tj3xu35k4ru04g4fu/6",
                    "不好意思我今天沒有時間處理這件事情",
                ),
                ("ji3urp wu0 1u3rul4a;61l4fu04", "我今天比較忙抱歉"),
                (
                    "xu3194u eo3ji35k4zp4jp6ru041j4ul4jwi u06g6u0r ",
                    "禮拜一給我這份文件不要拖延時間",
                ),
                (
                    "xu3914u eo3ji35k4zp4jp6ru041j4ul4jwi u06g6u0r ",
                    "禮拜一給我這份文件不要拖延時間",
                ),
            ] {
                let out = press(&mut e, keys);
                assert_eq!(
                    out.preedit, want,
                    "profile={profile:?} raw-key mixing space_symbols={space_symbols} keys={keys}"
                );
                assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit, want);
            }

            for tail in ["CL3M/4A87", "LC3M/4A87"] {
                for ch in "gemini".chars() {
                    e.key_with_latin(Key::ch(ch, MOD_SHIFT), Some(ch)).unwrap();
                }
                for ch in tail.chars() {
                    let lower = ch.to_ascii_lowercase();
                    let display = ch.is_ascii_alphabetic().then_some(ch);
                    e.key_with_latin(Key::ch(lower, 0), display).unwrap();
                }
                let out = e.key(Key::new(KeyKind::Enter)).unwrap();
                assert_eq!(
                    out.commit, "gemini好用嗎",
                    "profile={profile:?} raw-key mixing space_symbols={space_symbols} tail={tail}"
                );
            }
        }
    }
}

#[test]
#[ignore = "Reads the built data and model in dist/data; scripts/verify.ps1 runs it after the build"]
fn selected_unlisted_phrase_is_remembered_across_partial_enters() {
    let data = test_data_root();
    // Pick a reading absent from the shipped lexicon (so room_for_new_word is true)
    // and learn an unlisted phrase by replacing its first character.
    let word = "蘭天貓";
    let reading = ["ㄌㄢˊ".into(), "ㄊㄧㄢ".into(), "ㄇㄠ".into()];
    let lexicon = shanjie_core::engine::windows_base_lexicon(&data).unwrap();
    assert!(
        lexicon.entries(&reading).is_empty(),
        "learning fixture {word} must have no shipped lexicon entries"
    );
    for profile in [
        shanjie_core::lm::Profile::Chat,
        shanjie_core::lm::Profile::Formal,
    ] {
        let mut e = Engine::new_with_personal(
            &data,
            Layout::Standard,
            None,
            shanjie_core::engine::PACK_ALL,
        )
        .unwrap();
        e.load_lm(&data.join("models/builtin/bigram.sjlm")).unwrap();
        e.set_profile(profile).unwrap();
        e.set_prediction(false).unwrap();
        e.set_windows_input_options(1 << 21);
        e.set_key_scheme(1).unwrap();
        e.set_learning(true);
        let type_word = |e: &mut Engine| {
            let mut text = String::new();
            for ch in "x06wu0 al ".chars() {
                text = e
                    .key(if ch == ' ' {
                        Key::new(KeyKind::Space)
                    } else {
                        Key::ch(ch, 0)
                    })
                    .unwrap()
                    .preedit;
            }
            text
        };
        assert_eq!(type_word(&mut e), "藍天貓");
        e.key(Key::new(KeyKind::Home)).unwrap();
        let mut out = e.key(Key::new(KeyKind::Down)).unwrap();
        loop {
            if let Some(index) = out.candidates.iter().position(|w| w == "蘭") {
                e.pick(index).unwrap().unwrap();
                break;
            }
            assert!(
                out.first as usize + out.candidates.len() < out.total as usize,
                "蘭 must be selectable"
            );
            out = e.key(Key::new(KeyKind::Space)).unwrap();
        }
        assert!(e.learner().new_word_day(&reading, word).is_some());
        assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit, "蘭");
        e.key(Key::new(KeyKind::End)).unwrap();
        assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit, "天貓");
        assert_eq!(type_word(&mut e), word);
    }
}
