fn school_readings(rows: &str) -> Vec<(&str, &str)> {
    rows.lines()
        .filter(|s| !s.is_empty() && !s.starts_with('#'))
        .map(|line| {
            let fields: Vec<_> = line.split('\t').collect();
            (fields[0], fields[1])
        })
        .collect()
}
const GENERAL_READINGS: [&str; 4] = [
    "ㄋㄧˇ ㄏㄠˇ",
    "ㄨㄛˇ ㄒㄧㄤˇ ㄑㄩˋ",
    "ㄓㄜˋ ㄍㄜ˙",
    "ㄐㄧㄣ ㄊㄧㄢ",
];
#[test]
#[ignore = "Reads shipping F32 models; the mixed-input CTest delegate runs Windows model regressions"]
fn school_word_boost_reaches_windows_models_without_changing_general_phrases() {
    let data = test_data_root();
    let rows = std::fs::read_to_string(data.join("word-boost.tsv")).unwrap();
    let schools = school_readings(&rows);
    for layout in [Layout::Standard, Layout::Eten] {
        for profile in [Profile::Chat, Profile::Formal] {
            // The ordinary constructor gives the evaluation-only off switch its own capped lexicon;
            // production sessions intentionally share their immutable default-on cached state.
            let packs = data.join("packs");
            let mut off = Engine::new_with_packs(&data, layout, Some((&packs, 29))).unwrap();
            let mut on = Engine::new_with_personal(&data, layout, None, 29).unwrap();
            for engine in [&mut off, &mut on] {
                engine
                    .load_lm(&data.join("models/builtin/bigram.sjlm"))
                    .unwrap();
                engine
                    .load_tinylm(&data.join("models/builtin/tinylm.sjtl"))
                    .unwrap();
                engine
                    .load_colloquial(&data.join("models/builtin/colloquial.sjlm"))
                    .unwrap();
                engine.set_profile(profile).unwrap();
                engine.set_prediction(false).unwrap();
                engine.set_english(false).unwrap();
            }
            off.set_word_boost(false, shanjie_core::lm::WORD_BOOST);
            assert!(on.word_boost_loaded());
            assert!(on.word_boost_tag().starts_with("+wb:"));
            assert!(off.word_boost_tag().is_empty());
            let decode = |engine: &mut Engine, reading: &str| {
                engine.reset(ResetMode::Discard);
                for syllable in reading.split(' ') {
                    let mut toned = false;
                    for symbol in syllable.chars() {
                        let key = if let Some(tone) = layout.key_of_tone(symbol) {
                            toned = true;
                            tone
                        } else {
                            layout.key_of_symbol(symbol).unwrap()
                        };
                        engine.key(Key::ch(key, 0)).unwrap();
                    }
                    if !toned {
                        engine.key(Key::new(KeyKind::Space)).unwrap();
                    }
                }
                if let Some(job) = engine.take_rerank_job() {
                    engine.apply_rerank(job.run()).unwrap();
                }
                engine.key(Key::new(KeyKind::Enter)).unwrap().commit
            };
            for rerank in [false, true] {
                off.set_rerank(rerank).unwrap();
                on.set_rerank(rerank).unwrap();
                let (mut before, mut after) = (0, 0);
                for &(word, reading) in &schools {
                    let a = decode(&mut off, reading);
                    let b = decode(&mut on, reading);
                    before += usize::from(a == word);
                    after += usize::from(b == word);
                    assert!(
                        a != word || b == word,
                        "school regression: {word}, {a} -> {b}"
                    );
                }
                assert!(after >= before);
                println!("WORD_BOOST layout={} profile={profile:?} rerank={rerank} top1={before}->{after}/{}", if layout == Layout::Eten {"eten"} else {"standard"}, schools.len());
                for reading in GENERAL_READINGS {
                    assert_eq!(
                        decode(&mut off, reading),
                        decode(&mut on, reading),
                        "general phrase changed: {reading}"
                    );
                }
            }
        }
    }
}

#[test]
#[ignore = "Reads the built lexicon in dist/data"]
fn restored_taiwanese_phrases_are_loaded_at_their_readings() {
    let lexicon = shanjie_core::engine::windows_base_lexicon(&test_data_root()).unwrap();
    for (reading, word) in [(["ㄒㄧˋ", "ㄕㄤˋ"], "系上"), (["ㄞ", "ㄉㄠˋ"], "挨到")] {
        let reading = reading.map(str::to_owned);
        assert!(
            lexicon
                .entries(&reading)
                .iter()
                .any(|(entry, _)| *entry == word),
            "{word} must be available at {}",
            reading.join(" "),
        );
    }
}

#[test]
#[ignore = "Reads the built lexicon in dist/data"]
fn pruned_overlay_readings_are_absent_from_the_runtime_lexicon() {
    let lexicon = shanjie_core::engine::windows_base_lexicon(&test_data_root()).unwrap();
    for (reading, word) in [
        (&["ㄈㄨˊ", "ㄓㄡ", "ㄓㄢˋ"][..], "福州站"),
        (&["ㄎㄚ", "ㄌㄚ"][..], "哈喇"),
        (&["ㄎㄚ", "ㄌㄚ˙"][..], "哈喇"),
    ] {
        let reading: Vec<_> = reading
            .iter()
            .map(|syllable| (*syllable).to_owned())
            .collect();
        assert!(
            !lexicon
                .entries(&reading)
                .iter()
                .any(|(entry, _)| *entry == word),
            "{word} must not have an overlay entry at {}",
            reading.join(" "),
        );
    }
}

#[test]
#[ignore = "Reads the built lexicon in dist/data"]
fn submitted_words_are_available_only_at_the_intended_readings() {
    let lexicon = shanjie_core::engine::windows_base_lexicon(&test_data_root()).unwrap();
    let has_word = |word: &str, reading: &str| {
        let syllables: Vec<_> = reading.split_whitespace().map(str::to_owned).collect();
        lexicon
            .entries(&syllables)
            .iter()
            .any(|(entry, _)| *entry == word)
    };

    for (word, reading) in [
        ("整新機", "ㄓㄥˇ ㄒㄧㄣ ㄐㄧ"),
        ("幣托", "ㄅㄧˋ ㄊㄨㄛ"),
        ("圖奇", "ㄊㄨˊ ㄑㄧˊ"),
        ("健保快易通", "ㄐㄧㄢˋ ㄅㄠˇ ㄎㄨㄞˋ ㄧˋ ㄊㄨㄥ"),
        ("莫德納", "ㄇㄛˋ ㄉㄜˊ ㄋㄚˋ"),
        ("隱適美", "ㄧㄣˇ ㄕˋ ㄇㄟˇ"),
        ("星巴", "ㄒㄧㄥ ㄅㄚ"),
        // These additions must keep the readings already in the base lexicon.
        ("迷你", "ㄇㄧˇ ㄋㄧˇ"),
        ("迷你", "ㄇㄧˊ ㄋㄧˇ"),
        ("倒垃圾", "ㄉㄠˋ ㄌㄚ ㄐㄧ"),
        ("倒垃圾", "ㄉㄠˋ ㄌㄜˋ ㄙㄜˋ"),
        ("關係", "ㄍㄨㄢ ㄒㄧ"),
        ("關係", "ㄍㄨㄢ ㄒㄧˋ"),
        ("傾斜", "ㄑㄧㄥˇ ㄒㄧㄝˊ"),
        ("傾斜", "ㄑㄧㄥ ㄒㄧㄝˊ"),
        // 空白頁 is re-added with both the dictionary reading and the submitted reading.
        ("重開", "ㄔㄨㄥˊ ㄎㄞ"),
        ("官將首", "ㄍㄨㄢ ㄐㄧㄤˋ ㄕㄡˇ"),
        ("空白頁", "ㄎㄨㄥˋ ㄅㄞˊ ㄧㄝˋ"),
        ("空白頁", "ㄎㄨㄥ ㄅㄞˊ ㄧㄝˋ"),
        ("鑭系", "ㄌㄢˊ ㄒㄧˋ"),
        ("錒系", "ㄚ ㄒㄧˋ"),
    ] {
        assert!(
            has_word(word, reading),
            "{word} must be available at {reading}"
        );
    }

    for (word, reading) in [
        ("重開", "ㄓㄨㄥˋ ㄎㄞ"),
        ("官將首", "ㄍㄨㄢ ㄐㄧㄤ ㄕㄡˇ"),
        ("鑭系", "ㄌㄢˋ ㄒㄧˋ"),
        ("錒系", "ㄜ ㄒㄧˋ"),
    ] {
        assert!(
            !has_word(word, reading),
            "{word} must not be available at {reading}"
        );
    }
}

#[test]
#[ignore = "Reads the built lexicon and model in dist/data"]
fn expanded_names_are_available_at_their_readings() {
    let lexicon = shanjie_core::engine::windows_base_lexicon(&test_data_root()).unwrap();
    for (reading, word) in [
        (&["ㄈㄨˊ", "ㄓㄡ", "ㄓㄢˋ"][..], "浮洲站"),
        (
            &["ㄕㄢˋ", "ㄐㄧㄝˇ", "ㄕㄨ", "ㄖㄨˋ", "ㄈㄚˇ"][..],
            "善解輸入法",
        ),
        (&["ㄒㄧㄠˇ", "ㄎㄨㄞˋ", "ㄒㄧ"][..], "小檜溪"),
        (&["ㄧˋ", "ㄉㄚˋ"][..], "藝大"),
    ] {
        let reading: Vec<_> = reading
            .iter()
            .map(|syllable| (*syllable).to_owned())
            .collect();
        assert!(
            lexicon
                .entries(&reading)
                .iter()
                .any(|(entry, _)| *entry == word),
            "{word}"
        );
    }
    for layout in [Layout::Standard, Layout::Eten] {
        for profile in [Profile::Chat, Profile::Formal] {
            let mut engine = Engine::new_with_personal(&test_data_root(), layout, None, 0).unwrap();
            engine
                .load_lm(&test_data_root().join("models/builtin/bigram.sjlm"))
                .unwrap();
            engine.set_profile(profile).unwrap();
            engine.set_prediction(false).unwrap();
            let mut decoded = String::new();
            for symbol in "ㄧˋㄉㄚˋ".chars() {
                let key = layout
                    .key_of_tone(symbol)
                    .or_else(|| layout.key_of_symbol(symbol))
                    .unwrap();
                decoded = engine.key(Key::ch(key, 0)).unwrap().preedit;
            }
            let row = engine.key(Key::new(KeyKind::Down)).unwrap();
            assert!(row.candidates.iter().any(|word| word == "藝大"), "school abbreviation must be selectable: eten={} formal={} text={} cursor={} candidates={:?}", layout == Layout::Eten, profile == Profile::Formal, row.preedit, row.cursor_utf16, row.candidates);
            let choice = row
                .candidates
                .iter()
                .position(|word| word == "藝大")
                .unwrap();
            assert_eq!(engine.pick(choice).unwrap().unwrap().preedit, "藝大");
            println!(
                "school-list eten={} formal={} decoded={} candidate_first={} picked=藝大",
                layout == Layout::Eten,
                profile == Profile::Formal,
                decoded,
                row.candidates[0]
            );
        }
    }
}

#[test]
#[ignore = "Counts process-wide model loads; CTest runs each case in its own process"]
fn chat_and_formal_sessions_share_one_loaded_model() {
    // Read when an engine opens: keep the user's own dictionary out of the test.
    let profile = std::env::temp_dir().join(format!("featherkey-styles-{}", std::process::id()));
    std::env::set_var("SHANJIE_TEST_PROFILE", "1");
    std::env::set_var("LOCALAPPDATA", &profile);
    let data = test_data_root();
    let open = |ranking| {
        let config = crate::broker::Config {
            ranking,
            ..Default::default()
        };
        crate::engine::Engine::open_local(&data, &config).unwrap()
    };
    let loads = || shanjie_core::ffi::shanjie_windows_resource_loads(1);
    // The resident core warms up in the style of the profile and keeps that engine.
    let mut sessions = vec![open(1)];
    assert_eq!(loads(), 1);
    for ranking in [1, 0, 1, 0, 1] {
        sessions.push(open(ranking));
        assert_eq!(
            loads(),
            1,
            "a session of style {ranking} loaded the model again"
        );
    }
}
