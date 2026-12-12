//! Public fixtures only; no installed data or user settings.
// This module is compiled only for tests. RELEASE feeds the sealed model/data
// directory; standalone Cargo tests retain their existing dist/data default.
fn test_data_root() -> std::path::PathBuf {
    std::env::var_os("SHANJIE_TEST_DATA_ROOT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../dist/data"))
}

use shanjie_core::{engine::{Engine,Layout,Key,KeyKind,ResetMode,MOD_SHIFT},lm::Profile,Lexicon};
use std::sync::Arc;

#[test]
fn restored_symbol_candidates_are_editable_in_both_schemes() {
    use shanjie_core::ffi::ShanjieKey;
    use shanjie_shell::{input::Special, profile::Document};

    let prefs = Document::parse("[shortcuts]\nbackquote_symbols=1\n").unwrap();
    let lex = Arc::new(Lexicon::parse("ㄋㄧˇ 你 -1\n").unwrap());
    for layout in [Layout::Standard, Layout::Eten] {
        for scheme in [0, 1] {
            let mut engine = Engine::with_lexicon(Arc::clone(&lex), layout);
            engine.set_windows_input_options(0);
            engine.set_key_scheme(scheme).unwrap();

            for (keycap, modifiers, mark, alternative) in [
                ('\\', MOD_SHIFT, "｜", "↕"),
                ('8', MOD_SHIFT, "＊", "※"),
                ('8', MOD_SHIFT, "＊", "★"),
                ('8', MOD_SHIFT, "＊", "☆"),
                ('-', 0, "－", "→"),
                ('/', 0, "／", "↙"),
                ('\\', 0, "、", "↖"),
                ('.', 0, "。", "……"),
                ('[', 0, "「", "［"),
                ('9', 0, "（", "｛"),
                ('/', MOD_SHIFT, "？", "﹖"),
                ('1', MOD_SHIFT, "！", "﹗"),
                ('1', MOD_SHIFT, "！", "⚠️"),
                ('2', MOD_SHIFT, "＠", "⊙"),
                ('=', MOD_SHIFT, "＋", "﹢"),
                ('4', MOD_SHIFT, "＄", "￡"),
                ('5', MOD_SHIFT, "％", "℃"),
            ] {
                // Use the same backquote mapping and editable insertion as the Windows shell.
                let mut special = Special::default();
                special.key(ShanjieKey { kind: 1, ch: 96, modifiers: 0 }, &prefs);
                let symbol = special.key(ShanjieKey { kind: 1, ch: keycap as u32, modifiers }, &prefs);
                assert_eq!(symbol.preedit, mark);
                let inserted = engine.insert_windows_punctuation(&symbol.preedit).unwrap();
                assert_eq!(inserted.preedit, mark);
                assert!(inserted.commit.is_empty());

                let opened = engine.key(Key::new(KeyKind::Down)).unwrap();
                assert_eq!(opened.candidates.first().map(String::as_str), Some(mark));
                if alternative == "⚠️" {
                    assert_eq!(opened.candidates, ["！", "!", "﹗", "¡", "‼", "❗", "❕", "⚠️", "‼️"]);
                }
                let index = opened.candidates.iter().position(|item| item == alternative)
                    .unwrap_or_else(|| panic!("scheme {scheme}, {mark}: missing {alternative} in {:?}", opened.candidates));
                assert_eq!(engine.pick(index).unwrap().unwrap().preedit, alternative);
                assert_eq!(engine.key(Key::new(KeyKind::Enter)).unwrap().commit, alternative);
            }

            engine.insert_windows_punctuation("｜").unwrap();
            let first_page = engine.key(Key::new(KeyKind::Down)).unwrap();
            assert_eq!(first_page.candidates.iter().filter(|item| *item == "｜").count(), 1);
            let second_page = engine.page(1).unwrap().unwrap();
            assert!(second_page.candidates.iter().any(|item| item == "↘"));
            assert_eq!(engine.page(-1).unwrap().unwrap().candidates, first_page.candidates);
            engine.reset(ResetMode::Discard);

            engine.insert_windows_punctuation("。").unwrap();
            let cjk_period = engine.key(Key::new(KeyKind::Down)).unwrap();
            assert!(cjk_period.candidates.iter().any(|item| item == "·"));
            engine.reset(ResetMode::Discard);

            assert!(engine.set_punctuation("｜\t║"));
            engine.set_windows_input_options(0);
            engine.insert_windows_punctuation("｜").unwrap();
            assert_eq!(engine.key(Key::new(KeyKind::Down)).unwrap().candidates, ["｜", "║"]);
        }
    }
}

#[test]
fn restored_symbol_candidates_enter_the_composition_from_an_idle_key() {
    let lex = Arc::new(Lexicon::parse("ㄋㄧˇ 你 -1\n").unwrap());
    let mut upstream = Engine::with_lexicon(Arc::clone(&lex), Layout::Standard);
    upstream.set_key_scheme(1).unwrap();
    let passed = upstream.key(Key::ch('\\', 0)).unwrap();
    assert!(!passed.handled && passed.preedit.is_empty() && passed.commit.is_empty(), "upstream K8 still passes the key on");

    let mut engine = Engine::with_lexicon(lex, Layout::Standard);
    engine.set_windows_input_options(0);
    engine.set_key_scheme(1).unwrap();
    for key in [Key::ch('\\', 0), Key::ch('8', MOD_SHIFT), Key::ch('=', 0)] {
        let passed = engine.key(key).unwrap();
        assert!(!passed.handled && passed.preedit.is_empty() && passed.commit.is_empty(), "an explicit opt-out follows upstream K8");
    }
    engine.set_windows_input_options(1 << 28);

    for (keycap, modifiers, mark, alternative) in [
        ('8', MOD_SHIFT, "*", "★"),
        ('\\', MOD_SHIFT, "|", "↕"),
        ('\\', 0, "\\", "↖"),
        ('=', 0, "=", "≠"),
        ('[', 0, "[", "「"),
        (']', 0, "]", "」"),
        ('=', MOD_SHIFT, "+", "±"),
        ('4', MOD_SHIFT, "$", "€"),
    ] {
        engine.reset(ResetMode::Discard);
        let key = Key::ch(keycap, modifiers);
        let inserted = engine.key(key).unwrap();
        assert!(inserted.handled && inserted.commit.is_empty(), "{mark} stays in the composition");
        assert_eq!(inserted.preedit, mark);
        let opened = engine.key(Key::new(KeyKind::Down)).unwrap();
        assert_eq!(opened.candidates[0], mark);
        let index = opened.candidates.iter().position(|word| word == alternative)
            .unwrap_or_else(|| panic!("{mark} candidates: {:?}", opened.candidates));
        assert_eq!(engine.pick(index).unwrap().unwrap().preedit, alternative);
        assert_eq!(engine.key(Key::new(KeyKind::Enter)).unwrap().commit, alternative);

        engine.reset(ResetMode::Discard);
        engine.insert_windows_punctuation("。").unwrap();
        let inserted = engine.key(key).unwrap();
        assert_eq!(inserted.preedit, format!("。{mark}"));
        assert!(inserted.commit.is_empty());

        let opened = engine.key(Key::new(KeyKind::Down)).unwrap();
        assert_eq!(opened.candidates[0], mark);
        if mark == "*" {
            assert!(opened.candidates.iter().any(|word| word == "☆"), "star page: {:?}", opened.candidates);
            assert!(!opened.candidates.iter().any(|word| word == "✳" || word == "✴"));
        }
        let index = opened.candidates.iter().position(|word| word == alternative)
            .unwrap_or_else(|| panic!("{mark} candidates: {:?}", opened.candidates));
        assert_eq!(engine.pick(index).unwrap().unwrap().preedit, format!("。{alternative}"));
        assert_eq!(engine.key(Key::new(KeyKind::Enter)).unwrap().commit, format!("。{alternative}"));
    }

    engine.reset(ResetMode::Discard);
    assert_eq!(engine.key(Key::ch('-', 0)).unwrap().preedit, "ㄦ", "the main-keyboard minus stays Zhuyin");

    for (mark, full, alternative) in [("-", "－", "→"), ("/", "／", "↗")] {
        engine.reset(ResetMode::Discard);
        engine.insert_windows_punctuation("。").unwrap();
        assert_eq!(engine.insert_windows_punctuation(mark).unwrap().preedit, format!("。{mark}"));
        let opened = engine.key(Key::new(KeyKind::Down)).unwrap();
        assert_eq!(opened.candidates[..2], [mark, full]);
        let index = opened.candidates.iter().position(|word| word == alternative)
            .unwrap_or_else(|| panic!("{mark} keypad candidates: {:?}", opened.candidates));
        assert_eq!(engine.pick(index).unwrap().unwrap().preedit, format!("。{alternative}"));
        assert_eq!(engine.key(Key::new(KeyKind::Enter)).unwrap().commit, format!("。{alternative}"));
    }
}

#[test]
fn number_key_candidates_include_the_keys_zhuyin_and_symbol() {
    let standard = Layout::Standard.symbol_of('8').unwrap().1;
    let eten = Layout::Eten.symbol_of('8').unwrap().1;
    let lex = Arc::new(Lexicon::parse(&format!("{standard} 啊 -1\n{eten} 啊 -1\n")).unwrap());
    for (layout, label) in [(Layout::Standard, "standard"), (Layout::Eten, "eten")] {
        let zhuyin = layout.symbol_of('8').unwrap().1.to_string();
        let mut engine = Engine::with_lexicon(Arc::clone(&lex), layout);
        engine.set_windows_input_options(1 | 1 << 28); // Shift+8 below types * with nothing composed.
        engine.set_key_scheme(1).unwrap();

        let tone = engine.key(Key::ch(layout.key_of_tone('ˇ').unwrap(), 0)).unwrap();
        assert_eq!(tone.preedit, "ˇ", "{label}");
        let opened = engine.key(Key::new(KeyKind::Down)).unwrap();
        for want in ["ˇ", "3", "#"] {
            assert!(opened.candidates.iter().any(|word| word == want), "{label} ˇ missing {want} in {:?}", opened.candidates);
        }
        engine.reset(ResetMode::Discard);

        let digit = engine.insert_windows_punctuation("8").unwrap();
        assert_eq!(digit.preedit, "8", "{label}");
        let opened = engine.key(Key::new(KeyKind::Down)).unwrap();
        for want in ["8", zhuyin.as_str(), "*"] {
            assert!(opened.candidates.iter().any(|word| word == want), "{label} 8 missing {want} in {:?}", opened.candidates);
        }
        engine.reset(ResetMode::Discard);

        let star = engine.key(Key::ch('8', MOD_SHIFT)).unwrap();
        assert_eq!(star.preedit, "*", "{label}");
        let mut opened = engine.key(Key::new(KeyKind::Down)).unwrap();
        let mut listed = opened.candidates.clone();
        while (opened.first as usize + opened.candidates.len()) < opened.total as usize {
            opened = engine.page(1).unwrap().unwrap();
            listed.extend(opened.candidates.iter().cloned());
        }
        for want in ["*", "8", zhuyin.as_str()] {
            assert!(listed.iter().any(|word| word == want), "{label} * missing {want} in {listed:?}");
        }
    }
}

#[test]
fn mixed_number_row_down_lists_each_keys_reading_and_symbol() {
    let shift = [('1', '!'), ('2', '@'), ('3', '#'), ('4', '$'), ('5', '%'), ('6', '^'), ('7', '&'), ('8', '*'), ('9', '('), ('0', ')')];
    let full = ['！', '＠', '＃', '＄', '％', '＾', '＆', '＊', '（', '）'];
    let lex = Arc::new(Lexicon::parse("ㄅ ㄅ -1\nㄉ ㄉ -1\nㄓ 之 -1\nㄚ 啊 -1\nㄞ 哀 -1\nㄢ 安 -1\nㄣ 恩 -1\nㄦ 二 -1\nㄆ ㄆ -1\nㄊ ㄊ -1\nㄍ ㄍ -1\nㄐ ㄐ -1\nㄔ ㄔ -1\nㄗ ㄗ -1\nㄧ ㄧ -1\nㄨ ㄨ -1\nㄩ ㄩ -1\nㄛ ㄛ -1\nㄜ ㄜ -1\nㄝ ㄝ -1\nㄟ ㄟ -1\nㄠ ㄠ -1\nㄡ ㄡ -1\nㄤ ㄤ -1\nㄥ ㄥ -1\n").unwrap());
    for (layout, name) in [(Layout::Standard, "standard"), (Layout::Eten, "eten")] {
        let mut engine = Engine::with_lexicon(Arc::clone(&lex), layout);
        engine.set_mixed_input(true);
        engine.set_windows_input_options((1 << 23) | (1 << 24));
        engine.set_key_scheme(1).unwrap();
        for ((key, symbol), full) in shift.into_iter().zip(full) {
            engine.reset(ResetMode::Discard);
            let typed = engine.key(Key::ch(key, 0)).unwrap();
            let reading = layout.symbol_of(key).map(|(_, s)| s.to_string()).or_else(|| {
                ['ˊ', 'ˇ', 'ˋ', '˙'].into_iter().find(|mark| layout.key_of_tone(*mark) == Some(key)).map(|mark| mark.to_string())
            });
            if layout.symbol_of(key).is_some() {
                assert!(engine.is_mixed_hint(), "{name} {key} opened a candidate window before Down: {:?}", typed.candidates);
            }
            let mut opened = engine.key(Key::new(KeyKind::Down)).unwrap();
            let mut listed = opened.candidates.clone();
            while (opened.first as usize + opened.candidates.len()) < opened.total as usize {
                opened = engine.page(1).unwrap().unwrap();
                listed.extend(opened.candidates.iter().cloned());
            }
            let label = format!("{name} {key} preedit={} down={listed:?}", typed.preedit);
            for want in [key.to_string(), reading.unwrap_or_default(), symbol.to_string(), full.to_string()] {
                if want.is_empty() { continue; }
                assert!(listed.iter().any(|word| word == &want), "{label} missing {want}");
            }
        }
        engine.reset(ResetMode::Discard);
        engine.key(Key::ch('8', 0)).unwrap();
        assert_eq!(engine.key(Key::ch('u', 0)).unwrap().preedit, "8u", "{name} keeps composing");
        engine.reset(ResetMode::Discard);
        engine.key(Key::ch('8', 0)).unwrap();
        let opened = engine.key(Key::new(KeyKind::Down)).unwrap();
        let star = opened.candidates.iter().position(|word| word == "*").unwrap();
        assert_eq!(engine.pick(star).unwrap().unwrap().preedit, "*");
        // A letter key is not on the number row: Down keeps its Zhuyin so the reading can be finished.
        engine.reset(ResetMode::Discard);
        let letter = layout.key_of_symbol('ㄧ').unwrap();
        engine.key(Key::ch(letter, 0)).unwrap();
        assert_eq!(engine.key(Key::new(KeyKind::Down)).unwrap().preedit, "ㄧ", "{name} {letter} stays Zhuyin on Down");
    }
}

#[test]
fn mixed_number_row_left_then_down_lists_the_highlighted_keys_outputs() {
    let shift = [('1', '!'), ('2', '@'), ('3', '#'), ('4', '$'), ('5', '%'), ('6', '^'), ('7', '&'), ('8', '*'), ('9', '('), ('0', ')')];
    let full = ['！', '＠', '＃', '＄', '％', '＾', '＆', '＊', '（', '）'];
    let lex = Arc::new(Lexicon::parse("ㄅ ㄅ -1\nㄉ ㄉ -1\nㄓ 之 -1\nㄚ 啊 -1\nㄞ 哀 -1\nㄢ 安 -1\nㄣ 恩 -1\nㄦ 二 -1\nㄆ ㄆ -1\nㄊ ㄊ -1\nㄍ ㄍ -1\nㄐ ㄐ -1\nㄔ ㄔ -1\nㄗ ㄗ -1\nㄧ ㄧ -1\nㄨ ㄨ -1\nㄩ ㄩ -1\nㄛ ㄛ -1\nㄜ ㄜ -1\nㄝ ㄝ -1\nㄟ ㄟ -1\nㄠ ㄠ -1\nㄡ ㄡ -1\nㄤ ㄤ -1\nㄥ ㄥ -1\n").unwrap());
    for (layout, name) in [(Layout::Standard, "standard"), (Layout::Eten, "eten")] {
        let mut engine = Engine::with_lexicon(Arc::clone(&lex), layout);
        engine.set_mixed_input(true);
        engine.set_windows_input_options((1 << 23) | (1 << 24));
        engine.set_key_scheme(1).unwrap();
        for ((key, symbol), full) in shift.into_iter().zip(full) {
            engine.reset(ResetMode::Discard);
            engine.key(Key::ch(key, 0)).unwrap();
            let highlighted = engine.key(Key::new(KeyKind::Left)).unwrap();
            assert_eq!(highlighted.cursor_utf16, 0, "{name} {key} moves onto the character");
            assert!(highlighted.candidates.is_empty() || engine.is_mixed_hint(), "{name} {key} opened a window on Left: {:?}", highlighted.candidates);
            let mut opened = engine.key(Key::new(KeyKind::Down)).unwrap();
            let mut listed = opened.candidates.clone();
            while (opened.first as usize + opened.candidates.len()) < opened.total as usize {
                opened = engine.page(1).unwrap().unwrap();
                listed.extend(opened.candidates.iter().cloned());
            }
            let reading = layout.symbol_of(key).map(|(_, s)| s.to_string()).or_else(|| {
                ['ˊ', 'ˇ', 'ˋ', '˙'].into_iter().find(|mark| layout.key_of_tone(*mark) == Some(key)).map(|mark| mark.to_string())
            });
            let label = format!("{name} {key} highlighted down={listed:?}");
            for want in [key.to_string(), reading.unwrap_or_default(), symbol.to_string(), full.to_string()] {
                if want.is_empty() { continue; }
                assert!(listed.iter().any(|word| word == &want), "{label} missing {want}");
            }
        }
        engine.reset(ResetMode::Discard);
        engine.key(Key::ch('8', 0)).unwrap();
        engine.key(Key::new(KeyKind::Left)).unwrap();
        engine.key(Key::new(KeyKind::End)).unwrap();
        engine.insert_windows_punctuation("你").unwrap();
        engine.key(Key::new(KeyKind::Left)).unwrap();
        let highlighted = engine.key(Key::new(KeyKind::Left)).unwrap();
        assert_eq!(highlighted.cursor_utf16, 0, "{name} highlights 8 with 你 after it");
        let opened = engine.key(Key::new(KeyKind::Down)).unwrap();
        let reading = layout.symbol_of('8').unwrap().1.to_string();
        for want in ["8", "８", reading.as_str(), "*", "＊"] {
            assert!(opened.candidates.iter().any(|word| word == want), "{name} middle highlight {:?} missing {want}", opened.candidates);
        }
    }
}

#[test]
#[ignore = "Reads shipping F32 models; the mixed-input CTest delegate runs Windows model regressions"]
fn school_word_boost_reaches_windows_models_without_changing_general_phrases() {
    let data = test_data_root();
    let rows = std::fs::read_to_string(data.join("word-boost.tsv")).unwrap();
    let schools: Vec<_> = rows.lines().filter(|s| !s.is_empty() && !s.starts_with('#'))
        .map(|line| { let fields: Vec<_> = line.split('\t').collect(); (fields[0], fields[1]) }).collect();
    let general = ["ㄋㄧˇ ㄏㄠˇ", "ㄨㄛˇ ㄒㄧㄤˇ ㄑㄩˋ", "ㄓㄜˋ ㄍㄜ˙", "ㄐㄧㄣ ㄊㄧㄢ"];
    for layout in [Layout::Standard, Layout::Eten] {
        for profile in [Profile::Chat, Profile::Formal] {
            // The ordinary constructor gives the evaluation-only off switch its own capped lexicon;
            // production sessions intentionally share their immutable default-on cached state.
            let packs = data.join("packs");
            let mut off = Engine::new_with_packs(&data, layout, Some((&packs, 29))).unwrap();
            let mut on = Engine::new_with_personal(&data, layout, None, 29).unwrap();
            for engine in [&mut off, &mut on] {
                engine.load_lm(&data.join("models/builtin/bigram.sjlm")).unwrap();
                engine.load_tinylm(&data.join("models/builtin/tinylm.sjtl")).unwrap();
                engine.load_colloquial(&data.join("models/builtin/colloquial.sjlm")).unwrap();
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
                        let key = if let Some(tone) = layout.key_of_tone(symbol) { toned = true; tone }
                            else { layout.key_of_symbol(symbol).unwrap() };
                        engine.key(Key::ch(key, 0)).unwrap();
                    }
                    if !toned { engine.key(Key::new(KeyKind::Space)).unwrap(); }
                }
                if let Some(job) = engine.take_rerank_job() { engine.apply_rerank(job.run()).unwrap(); }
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
                    assert!(a != word || b == word, "school regression: {word}, {a} -> {b}");
                }
                assert!(after >= before);
                println!("WORD_BOOST layout={} profile={profile:?} rerank={rerank} top1={before}->{after}/{}", if layout == Layout::Eten {"eten"} else {"standard"}, schools.len());
                for reading in general { assert_eq!(decode(&mut off, reading), decode(&mut on, reading), "general phrase changed: {reading}"); }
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
            lexicon.entries(&reading).iter().any(|(entry, _)| *entry == word),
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
        let reading: Vec<_> = reading.iter().map(|syllable| (*syllable).to_owned()).collect();
        assert!(
            !lexicon.entries(&reading).iter().any(|(entry, _)| *entry == word),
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
        lexicon.entries(&syllables).iter().any(|(entry, _)| *entry == word)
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
        assert!(has_word(word, reading), "{word} must be available at {reading}");
    }

    for (word, reading) in [
        ("重開", "ㄓㄨㄥˋ ㄎㄞ"),
        ("官將首", "ㄍㄨㄢ ㄐㄧㄤ ㄕㄡˇ"),
        ("鑭系", "ㄌㄢˋ ㄒㄧˋ"),
        ("錒系", "ㄜ ㄒㄧˋ"),
    ] {
        assert!(!has_word(word, reading), "{word} must not be available at {reading}");
    }
}

#[test]
#[ignore = "Reads the built lexicon and model in dist/data"]
fn expanded_names_are_available_at_their_readings() {
    let lexicon = shanjie_core::engine::windows_base_lexicon(&test_data_root()).unwrap();
    for (reading, word) in [
        (&["ㄈㄨˊ", "ㄓㄡ", "ㄓㄢˋ"][..], "浮洲站"),
        (&["ㄕㄢˋ", "ㄐㄧㄝˇ", "ㄕㄨ", "ㄖㄨˋ", "ㄈㄚˇ"][..], "善解輸入法"),
        (&["ㄒㄧㄠˇ", "ㄎㄨㄞˋ", "ㄒㄧ"][..], "小檜溪"),
        (&["ㄧˋ", "ㄉㄚˋ"][..], "藝大"),
    ] {
        let reading: Vec<_> = reading.iter().map(|syllable| (*syllable).to_owned()).collect();
        assert!(lexicon.entries(&reading).iter().any(|(entry, _)| *entry == word), "{word}");
    }
    for layout in [Layout::Standard, Layout::Eten] {
        for profile in [Profile::Chat, Profile::Formal] {
            let mut engine = Engine::new_with_personal(&test_data_root(), layout, None, 0).unwrap();
            engine.load_lm(&test_data_root().join("models/builtin/bigram.sjlm")).unwrap();
            engine.set_profile(profile).unwrap();
            engine.set_prediction(false).unwrap();
            let mut decoded = String::new();
            for symbol in "ㄧˋㄉㄚˋ".chars() {
                let key = layout.key_of_tone(symbol).or_else(|| layout.key_of_symbol(symbol)).unwrap();
                decoded = engine.key(Key::ch(key, 0)).unwrap().preedit;
            }
            let row = engine.key(Key::new(KeyKind::Down)).unwrap();
            assert!(row.candidates.iter().any(|word| word == "藝大"), "school abbreviation must be selectable: eten={} formal={} text={} cursor={} candidates={:?}", layout == Layout::Eten, profile == Profile::Formal, row.preedit, row.cursor_utf16, row.candidates);
            let choice = row.candidates.iter().position(|word| word == "藝大").unwrap();
            assert_eq!(engine.pick(choice).unwrap().unwrap().preedit, "藝大");
            println!("school-list eten={} formal={} decoded={} candidate_first={} picked=藝大", layout == Layout::Eten, profile == Profile::Formal, decoded, row.candidates[0]);
        }
    }
}

#[test]
#[ignore = "Reads the built data and model in dist/data; the mixed-input CTest delegate runs it"]
fn raw_decimal_fuzzy_and_standalone_tone_combinations_keep_literal_input() {
    let data = test_data_root();
    for layout in [Layout::Standard, Layout::Eten] {
        for fuzzy in [0, 32] {
            for standalone in [false, true] {
                let mut e = Engine::new_with_personal(&data, layout, None, 0).unwrap();
                e.load_lm(&data.join("models/builtin/bigram.sjlm")).unwrap();
                e.set_prediction(false).unwrap();
                e.set_windows_input_options((1 << 20) | (1 << 21) | (1 << 23) | (1 << 24) | u32::from(standalone));
                e.set_upstream_english(false, true, true, true).unwrap();
                e.set_mixed_input(true);
                e.set_fuzzy(fuzzy).unwrap();
                let press = |e: &mut Engine, keys: &str| {
                    keys.chars().map(|ch| e.key(Key::ch(ch, 0)).unwrap()).last().unwrap()
                };
                for number in ["3.14", "0.5", "13.14", "34.6", "6.7", "7.3", "3.14159", "1.3"] {
                    let out = press(&mut e, number);
                    assert_eq!(out.preedit, number, "eten={} fuzzy={fuzzy} standalone={standalone}", layout == Layout::Eten);
                    assert!(out.commit.is_empty());
                    assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit, number);
                    assert!(e.key(Key::new(KeyKind::Enter)).unwrap().commit.is_empty());
                }
                press(&mut e, "3.14");
                assert_eq!(e.key(Key::new(KeyKind::Backspace)).unwrap().preedit, "3.1");
                assert_eq!(e.key(Key::new(KeyKind::Left)).unwrap().cursor_utf16, 2);
                assert_eq!(e.key(Key::new(KeyKind::Backspace)).unwrap().preedit, "31");
                e.key(Key::new(KeyKind::End)).unwrap();
                assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit, "31");
                let ambiguous: &[(&str, &str)] = if layout == Layout::Standard {
                    &[("2.3", "抖"), ("2.4", "豆"), ("5.3", "肘")]
                } else {
                    &[("8.3", "產")]
                };
                for &(keys, word) in ambiguous {
                    let out = press(&mut e, keys);
                    assert_ne!(out.preedit, keys, "complete Zhuyin takes precedence over the decimal interpretation");
                    let row = e.key(Key::new(KeyKind::Down)).unwrap();
                    let literal = row.candidates.iter().position(|s| s == keys).expect("numeric alternative");
                    assert!(row.candidates.iter().any(|s| s == word), "{keys}: {word} remains selectable");
                    assert_eq!(e.pick(literal).unwrap().unwrap().preedit, keys);
                    assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit, keys);
                    press(&mut e, keys);
                    let row = e.key(Key::new(KeyKind::Down)).unwrap();
                    let han = row.candidates.iter().position(|s| s == word).unwrap();
                    assert_eq!(e.pick(han).unwrap().unwrap().preedit, word);
                    assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit, word);
                }
                if layout == Layout::Standard {
                    for (keys, expected) in [("184", "爸"), ("3.14su3", "3.14你"), ("su33.14", "你3.14")] {
                        assert_eq!(press(&mut e, keys).preedit, expected, "fuzzy={fuzzy} standalone={standalone} {keys}");
                        assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit, expected);
                    }
                }
                let tones = if layout == Layout::Standard {
                    [('3', "ˇ"), ('4', "ˋ"), ('6', "ˊ"), ('7', "˙")]
                } else {
                    [('3', "ˇ"), ('4', "ˋ"), ('2', "ˊ"), ('1', "˙")]
                };
                for (digit, tone) in tones {
                    let expected = if standalone { tone.to_string() } else { digit.to_string() };
                    assert_eq!(e.key(Key::ch(digit, 0)).unwrap().preedit, expected);
                    assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit, expected);
                }
            }
        }
    }
}

#[test]
fn raw_digit_navigation_preserves_editable_literal_and_cursor() {
    for digit in "125890".chars() {
        for (key, cursor) in [(KeyKind::Left, 0), (KeyKind::Home, 0), (KeyKind::Right, 1), (KeyKind::End, 1)] {
            let lex = Arc::new(Lexicon::parse("ㄅ ㄅ -0.5\n").unwrap());
            let mut e = Engine::with_lexicon(lex, Layout::Standard);
            e.set_mixed_input(true);
            e.set_windows_input_options(1 << 20 | 1 << 23);
            assert_eq!(e.key(Key::ch(digit, 0)).unwrap().preedit, digit.to_string());
            let out = e.key(Key::new(key)).unwrap();
            assert_eq!(out.preedit, digit.to_string());
            assert_eq!(out.cursor_utf16, cursor);
            assert!(out.commit.is_empty() && !e.windows_phonetic_pending());
            let text = if cursor == 0 { format!("x{digit}") } else { format!("{digit}x") };
            assert_eq!(e.insert_windows_literal("x").unwrap().preedit, text);
            assert_eq!(e.key(Key::new(KeyKind::Backspace)).unwrap().preedit, digit.to_string());
            assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit, digit.to_string());
        }
    }
}

#[test]
fn raw_decimal_prefix_can_complete_a_han_syllable() {
    for fuzzy in [0, 32] {
        for standalone in [false, true] {
            for right in [false, true] {
                let lex = Arc::new(Lexicon::parse("ㄉㄡˇ 抖 -1\nㄉㄡˋ 豆 -1\nㄓㄡˇ 肘 -1\nㄧㄣ 音 -1\nㄉㄨㄥˋ 動 -1\n").unwrap());
                let mut e = Engine::with_lexicon(lex, Layout::Standard);
                e.set_mixed_input(true);
                e.set_key_scheme(right as u32).unwrap();
                e.set_windows_input_options((1 << 20) | (1 << 23) | (1 << 24) | u32::from(standalone));
                e.set_fuzzy(fuzzy).unwrap();
                let press = |e: &mut Engine, keys: &str| keys.chars().map(|ch| e.key(if ch == ' ' { Key::new(KeyKind::Space) } else { Key::ch(ch, 0) }).unwrap()).last().unwrap();
                for (keys, text) in [("2.3", "抖"), ("2.4", "豆"), ("5.3", "肘"), ("2.3up ", "抖音"), ("2.32j/4", "抖動")] {
                    assert_eq!(press(&mut e, keys).preedit, text, "{keys} fuzzy={fuzzy} standalone={standalone} right={right}");
                    assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit, text);
                }
                press(&mut e, "2.3");
                let row = e.key(Key::new(KeyKind::Down)).unwrap();
                let number = row.candidates.iter().position(|s| s == "2.3").unwrap_or_else(|| panic!("the numeric interpretation remains selectable right={right} {:?}", row.candidates));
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
    for layout in [Layout::Standard, Layout::Eten] {
        for fuzzy in [0, 32] {
            for standalone in [false, true] {
                let lex = Arc::new(Lexicon::parse("ㄉㄡˇ 抖 -1\nㄔㄢˇ 產 -1\n").unwrap());
                let mut e = Engine::with_lexicon(lex, layout);
                e.set_mixed_input(true);
                e.set_windows_input_options((1 << 20) | (1 << 23) | (1 << 24) | u32::from(standalone));
                e.set_fuzzy(fuzzy).unwrap();
                for ch in "1.3".chars() { e.key(Key::ch(ch, 0)).unwrap(); }
                assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit, "1.3", "fuzzy={fuzzy} standalone={standalone}");
                if layout == Layout::Eten {
                    for ch in "8.3".chars() { e.key(Key::ch(ch, 0)).unwrap(); }
                    let row = e.key(Key::new(KeyKind::Down)).unwrap();
                    assert!(row.candidates.iter().any(|s| s == "產"));
                    let numeric = row.candidates.iter().position(|s| s == "8.3").expect("ETen numeric alternative");
                    e.pick(numeric).unwrap();
                    assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit, "8.3");
                }
            }
        }
    }
}

#[test]
fn zhuyin_only_keeps_every_symbol_and_tone_in_typed_order() {
    for (layout, keys) in [
        (Layout::Standard, "1qaz2wsxedcrfv5tgbyhnujm8ik,9ol.0p;/-6347"),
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
        assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit,
            "ㄅㄆㄇㄈㄉㄊㄋㄌㄍㄎㄏㄐㄑㄒㄓㄔㄕㄖㄗㄘㄙㄧㄨㄩㄚㄛㄜㄝㄞㄟㄠㄡㄢㄣㄤㄥㄦˊˇˋ˙ ");
        assert!(e.learner().records().is_empty());
    }
}

#[test]
fn zhuyin_only_edits_symbols_and_restores_normal_conversion_when_disabled() {
    let lex = Arc::new(Lexicon::parse("ㄋㄧˇ 你 -0.1\nㄏㄠˇ 好 -0.1\n").unwrap());
    let mut e = Engine::with_lexicon(lex, Layout::Standard);
    e.set_mixed_input(true);
    e.set_windows_input_options(1 << 25 | 1 << 21);
    for ch in "su3cl3".chars() { e.key(Key::ch(ch, 0)).unwrap(); }
    for kind in [KeyKind::Up, KeyKind::Down] {
        let out = e.key(Key::new(kind)).unwrap();
        assert_eq!(out.preedit, "ㄋㄧˇㄏㄠˇ");
        assert!(out.candidates.is_empty());
    }
    e.key(Key::new(KeyKind::Home)).unwrap();
    e.key(Key::new(KeyKind::Right)).unwrap();
    assert_eq!(e.key(Key::new(KeyKind::Delete)).unwrap().preedit, "ㄋˇㄏㄠˇ");
    assert_eq!(e.key(Key::ch('u', 0)).unwrap().preedit, "ㄋㄧˇㄏㄠˇ");
    assert_eq!(e.key(Key::new(KeyKind::Backspace)).unwrap().preedit, "ㄋˇㄏㄠˇ");
    e.key(Key::new(KeyKind::Right)).unwrap();
    let out = e.key(Key::new(KeyKind::Enter)).unwrap();
    assert_eq!((out.commit.as_str(), out.preedit.as_str()), ("ㄋˇ", "ㄏㄠˇ"));
    e.reset(ResetMode::Discard);
    e.set_windows_input_options(0);
    for ch in "su3".chars() { e.key(Key::ch(ch, 0)).unwrap(); }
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
        assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit, "ㄋㄧˇㄏㄠˇㄅㄉˇˋ˙");
    }
}
#[test]fn incomplete_initial_digits_preserve_literals_and_valid_zhuyin(){
    let lex=Arc::new(Lexicon::parse("ㄋㄧˇ 你 -0.1\nㄐㄧˇ 己 -0.1\nㄅㄚˋ 爸 -0.1\nㄨㄛˇ 我 -0.1\nㄎㄢˋ 看 -0.1\n").unwrap());
    {
        let mut e=Engine::with_lexicon(lex.clone(),Layout::Standard);
        e.set_mixed_input(true);
        for (keys,want) in [("r3","r3"),("r4","r4"),("r6","r6"),("r7","r7"),("r3467","r3467"),("r3a","r3a"),
            ("r3su3","r3你"),("q3","q3"),("w3","w3"),("e3","e3"),("13","13"),("14","14"),("16","16"),("17","17"),
            ("13467","13467"),("1234567890","1234567890"),("13su3","13你"),("su3","你"),("ru3","己"),("ji3","我"),("ij3","我"),
            ("d04","看"),("0d4","看"),("184","爸")]{
            for c in keys.chars(){assert!(e.key(Key::ch(c,0)).unwrap().handled);}
            assert_eq!(e.reset(ResetMode::Commit).commit,want,"{keys}");
            assert!(e.reset(ResetMode::Commit).commit.is_empty());
        }
        for c in "r3".chars(){e.key(Key::ch(c,0)).unwrap();}
        e.key(Key::new(KeyKind::Backspace)).unwrap();
        assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit,"r");
        for c in "r4".chars(){e.key(Key::ch(c,0)).unwrap();}
        e.reset(ResetMode::Discard);
        for c in "su3".chars(){e.key(Key::ch(c,0)).unwrap();}
        assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit,"你");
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
            let key = if ch == ' ' { Key::new(KeyKind::Space) } else { Key::ch(ch, 0) };
            out = Some(e.key_with_latin(key, ch.is_ascii_alphabetic().then_some(ch)).unwrap());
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
            assert_eq!(press(&mut e, keys).preedit, want, "raw-key mixing symbols={symbols} {keys}");
            let down = e.key(Key::new(KeyKind::Down)).unwrap();
            let idx = down.candidates.iter().position(|c| c == keys).expect("typed literal selectable");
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
            assert_eq!(press(&mut e, keys).preedit, want, "raw-key mixing symbols={symbols} {keys}");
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
    let press_latin = |e: &mut Engine, keys: &str, caps: bool, shift_first: bool, shift_all: bool| {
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
            out = Some(e.key_with_latin(Key::ch(lower, mods), Some(display)).unwrap());
        }
        out.unwrap()
    };

    for right_anchor in [false, true] {
        let mut e = Engine::with_lexicon(std_lex.clone(), Layout::Standard);
        e.set_mixed_input(true);
        e.set_mixed_tolerance(true);
        e.set_upstream_english(false, true, true, true).unwrap();
        e.set_key_scheme(right_anchor as u32).unwrap();

        for perm in ["gji ", "gij ", "jgi ", "jig ", "igj ", "ijg "] {
            let out = press_latin(&mut e, perm, false, false, false);
            assert_eq!(out.preedit, "說", "raw-key mixing right={right_anchor} {perm}");
            let down = e.key(Key::new(KeyKind::Down)).unwrap();
            let idx = down
                .candidates
                .iter()
                .position(|c| c == perm)
                .unwrap_or_else(|| panic!("missing literal {perm:?} right={right_anchor} in {:?}", down.candidates));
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
            assert_eq!(out.preedit, want, "raw-key mixing right={right_anchor} {keys}");
            let down = e.key(Key::new(KeyKind::Down)).unwrap();
            let idx = down.candidates.iter().position(|c| c == keys).expect("literal candidate");
            assert_eq!(e.pick(idx).unwrap().unwrap().preedit, keys);
            e.reset(ResetMode::Discard);
        }

        // Caps Lock without Shift still converts to Chinese while preserving uppercase literal candidate.
        let caps_out = press_latin(&mut e, "jig ", true, false, false);
        assert_eq!(caps_out.preedit, "說", "Caps Lock unshifted raw-key mixing right={right_anchor}");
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
        press_latin(&mut e, "jig ", false, true, false);
        assert_eq!(
            e.reset(ResetMode::Commit).commit,
            format!("Jig{expected_space}"),
            "Shift-first raw-key mixing"
        );
        press_latin(&mut e, "jig ", false, false, true);
        assert_eq!(
            e.reset(ResetMode::Commit).commit,
            format!("JIG{expected_space}"),
            "Shift-all raw-key mixing"
        );
        press_latin(&mut e, "jig ", true, false, true);
        assert_eq!(
            e.reset(ResetMode::Commit).commit,
            format!("jig{expected_space}"),
            "Caps+Shift lowercase raw-key mixing"
        );

        // Repeated-letter and suffix-trap English words stay English even with tolerance on.
        for word in ["too ", "see ", "kanji "] {
            let out = press_latin(&mut e, word, false, false, false);
            assert_eq!(out.preedit, word, "raw-key mixing right={right_anchor} {word}");
            e.reset(ResetMode::Discard);
        }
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
            let idx = down.candidates.iter().position(|c| c == keys).expect("eten literal candidate");
            assert_eq!(e.pick(idx).unwrap().unwrap().preedit, keys);
            e.reset(ResetMode::Discard);
        }
    }
}

#[test]
fn shifted_english_stays_literal_at_space_and_does_not_leak_to_next_reading() {
    let lex = Arc::new(
        Lexicon::parse("ㄨㄛ 窩 -0.1\nㄙㄠ 騷 -0.1\nㄇㄒ ㄇㄒ -0.9\n").unwrap(),
    );
    let mut e = Engine::with_lexicon(lex.clone(), Layout::Standard);
    e.set_mixed_input(true);
    e.set_upstream_english(false, true, true, true).unwrap();

    e.key_with_latin(Key::ch('l', MOD_SHIFT), Some('L')).unwrap();
    e.key_with_latin(Key::ch('s', 0), Some('s')).unwrap();
    e.key(Key::new(KeyKind::Space)).unwrap();
    for ch in "ij ".chars() {
        let key = if ch == ' ' { Key::new(KeyKind::Space) } else { Key::ch(ch, 0) };
        e.key_with_latin(key, ch.is_ascii_alphabetic().then_some(ch)).unwrap();
    }
    let expected = "Ls 窩";
    assert_eq!(e.reset(ResetMode::Commit).commit, expected, "raw-key mixing");

}

#[test]
#[ignore = "Reads the built data and model in dist/data; scripts/verify.ps1 and the release job run it after the build"]
fn digit_runs_hand_back_complete_readings_to_windows_mixing() {
    let data=test_data_root();
    let mut e=Engine::new(&data,Layout::Standard).unwrap();
    e.load_lm(&data.join("models/builtin/bigram.sjlm")).unwrap();
    e.set_windows_input_options((1<<20)|(1<<21)|(1<<22)|(1<<23));
    // The mixing mode is one choice: upstream English, raw-key mixing or off.
    for (mixed,english) in [(false,true),(true,false),(false,false)] {
        e.set_mixed_input(mixed);e.set_upstream_english(english,true,true,true).unwrap();
        // Shift+5 and the other TSF symbol paths call the direct punctuation API.
        for keep_reading in [false, true] {
            if mixed || english {
                e.set_windows_input_options((1<<20)|(1<<23)|if keep_reading {1<<22} else {0});
                for prefix in ["", "su3"] {
                    for (digits,mark) in [("99.9","%"),("99.9","％"),("99.9","，"),("99.9","［"),
                        ("1","%"),("99.9","!"),("99.9","("),("99.9","$")] {
                        let before = {
                            let mut out = e.key(Key::new(KeyKind::Esc)).unwrap();
                            for ch in format!("{prefix}{digits}").chars() {
                                out = e.key(Key::ch(ch, 0)).unwrap();
                            }
                            out
                        };
                        if english { assert!(e.digits_typed().is_some()); }
                        let want = format!("{}{digits}{mark}", if prefix.is_empty() {""} else {"你"});
                        let out = e.insert_windows_punctuation(mark).unwrap();
                        assert!(out.commit.is_empty(), "{mixed}/{english} {want}: remains editable");
                        assert_eq!(out.preedit, want, "mixed={mixed}, english={english}, keep_reading={keep_reading}, before={}", before.preedit);
                        assert!(e.digits_typed().is_none());
                        assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit, want);
                    }
                    for ch in format!("{prefix}99.9").chars() {
                        e.key(Key::ch(ch, 0)).unwrap();
                    }
                    let want_space = format!("{}99.9 ", if prefix.is_empty() {""} else {"你"});
                    let out = e.insert_literal_space().unwrap();
                    assert!(out.commit.is_empty());
                    assert_eq!(out.preedit, want_space);
                    assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit, want_space);
                }
            }
        }
        e.set_windows_input_options((1<<20)|(1<<21)|(1<<22)|(1<<23));
        if english {
            let out=e.key(Key::ch('9',0)).unwrap();
            assert!(e.digits_typed().is_some(),"the real digit table and model must be active");
            assert!(e.is_mixed_pending(),"Space must reach the open digit run");
            assert_eq!(out.preedit,"9","a buffered key is shown only once");
            e.reset(ResetMode::Discard);
            let press=|e:&mut Engine,keys:&str|{
                let mut out=None;
                for ch in keys.chars() {
                    let key=if ch==' ' {Key::new(KeyKind::Space)} else {Key::ch(ch,0)};
                    out=Some(e.key_with_latin(key,ch.is_ascii_alphabetic().then_some(ch)).unwrap());
                }
                out.unwrap()
            };
            // A lone digit shows as the digit, uncommitted, and Enter sends it; Space keeps composing.
            for digit in ["1","2","5","8","0"] {
                let shown=press(&mut e,digit);
                assert!(shown.commit.is_empty(),"{mixed} {digit}: not committed early");
                assert_eq!(shown.preedit,digit,"{mixed} {digit}");
                assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit,digit,"{mixed} {digit} Enter");
                assert!(e.reset(ResetMode::Commit).commit.is_empty());
                let spaced=press(&mut e,&format!("{digit} "));
                assert!(spaced.commit.is_empty());
                // 5, 8 and 0 alone are whole syllables (ㄓ, ㄚ, ㄢ): Space converts them, as 9 Space does for 哎呦.
                if ["1","2"].contains(&digit) {assert_eq!(spaced.preedit,format!("{digit} "),"{mixed} {digit} Space");}
                e.reset(ResetMode::Discard);
                press(&mut e,digit);
                assert!(e.key(Key::new(KeyKind::Esc)).unwrap().commit.is_empty(),"{mixed} {digit} cancel");
                e.reset(ResetMode::Discard);
            }
            // The keys stay available: later keys still form readings and numbers, also behind a composition.
            for (keys,want) in [("184","爸"),("3.14","3.14"),("2026","2026"),("su31","你1")] {
                assert_eq!(press(&mut e,keys).preedit,want,"{mixed} {keys}");
                assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit,want,"{mixed} {keys} Enter");
                assert!(e.reset(ResetMode::Commit).commit.is_empty());
            }
            press(&mut e,"1");
            assert!(!e.key(Key::new(KeyKind::Down)).unwrap().candidates.is_empty(),"Down still opens the list of the reading");
            e.reset(ResetMode::Discard);
        }
        for (keys,want) in [("9 u. ","哎呦"),("gk42u/4","設定"),
            ("13","13"),("14","14"),("16","16"),("17","17"),("13467","13467"),
            ("r3","r3"),("r4","r4"),("r6","r6"),("r7","r7"),("r3467","r3467")]
        {
            // Literal initial+digit handling is a Windows mixed policy.
            if (!mixed && keys.starts_with('r')) || (!mixed && !english && keys.bytes().all(|c| c.is_ascii_digit())) { continue; }
            let mut shown=String::new();
            for ch in keys.chars() {
                let key=if ch==' ' {Key::new(KeyKind::Space)} else {Key::ch(ch,0)};
                let out=e.key_with_latin(key,ch.is_ascii_alphabetic().then_some(ch)).unwrap();
                assert!(out.commit.is_empty(),"{mixed}/{english} {keys}: no early submission");
                shown=out.preedit;
            }
            assert_eq!(shown,want,"{mixed}/{english} {keys}");
            assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit,want);
            assert!(e.reset(ResetMode::Commit).commit.is_empty());
        }
        for (keys,want) in [("9 u. ","哎呦"),("gk42u/4","設定")] {
            for ch in keys.chars() {
                let key=if ch==' ' {Key::new(KeyKind::Space)} else {Key::ch(ch,0)};
                e.key_with_latin(key,ch.is_ascii_alphabetic().then_some(ch.to_ascii_uppercase())).unwrap();
            }
            assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit,want,"Caps display {mixed}/{english}");
        }
    }
}

#[test]
#[ignore = "Reads the built data and model in dist/data; scripts/verify.ps1 and the release job run it after the build"]
fn sessions_on_one_model_share_the_digit_tables() {
    let data=test_data_root();
    let model=data.join("models/builtin/bigram.sjlm");
    let open=|packs:u32|{
        let mut e=Engine::new_with_personal(&data,Layout::Standard,None,packs).unwrap();
        e.load_lm(&model).unwrap();
        e
    };
    let (mut first,mut second)=(open(0),open(0));
    assert!(first.windows_shares_digit_cache(&second),"a session on the same lexicon and model reuses the tables");
    assert!(!first.windows_shares_digit_cache(&open(shanjie_core::engine::PACK_IT)),"another lexicon builds its own");
    for e in [&mut first,&mut second] {e.set_mixed_input(false);e.set_upstream_english(true,true,true,true).unwrap();}
    for ch in "2026su3".chars() {
        let (a,b)=(first.key(Key::ch(ch,0)).unwrap(),second.key(Key::ch(ch,0)).unwrap());
        assert_eq!((a.preedit,a.candidates),(b.preedit,b.candidates),"after {ch}");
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
        e.key_with_latin(Key::ch(ch, shanjie_core::engine::MOD_SHIFT), Some(ch)).unwrap();
    }
    let mut out = None;
    for ch in "CL3".chars() {
        out = Some(e.key_with_latin(Key::ch(ch.to_ascii_lowercase(), 0), ch.is_ascii_alphabetic().then_some(ch)).unwrap());
    }
    let out = out.unwrap();
    assert_eq!(out.preedit, "Gemini好");
    assert!(!out.candidates.is_empty(), "the restored Chinese syllable must refresh its prediction row");
}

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

    let press = |e: &mut Engine, keys: &str| {
        let mut out = None;
        for ch in keys.chars() {
            let key = if ch == ' ' { Key::new(KeyKind::Space) } else { Key::ch(ch, 0) };
            out = Some(e.key_with_latin(key, ch.is_ascii_alphabetic().then_some(ch)).unwrap());
        }
        out.unwrap()
    };

    e.set_upstream_english(false, true, true, true).unwrap();
    for profile in [Profile::Chat, Profile::Formal] {
        e.set_profile(profile).unwrap();
        for space_symbols in [false, true] {
            let base_opts = (1 << 21) | (1 << 22) | (1 << 23) | if space_symbols { 0 } else { 1 << 20 };
            e.set_windows_input_options(base_opts);

            let want_think_de = if matches!(profile, Profile::Chat) {
                "把他想得太簡單"
            } else {
                "把它想得太簡單"
            };
            let want_think_di = if matches!(profile, Profile::Chat) {
                "把他想的太簡單"
            } else {
                "把它想得太簡單"
            };

            for (keys, want) in [
                ("1838w vu;32k69w4u0r320 ", want_think_de),
                ("8138w ;uv3k269w4u0r320 ", want_think_de),
                ("1838w vu;32k79w4u0r320 ", want_think_di),
                ("1838w ;uv3k279w4u0r320 ", want_think_di),
                ("xu06vm4823n0 h4", "連續打三次"),
                ("w4u0r3", "w4簡"),
                ("ur/ ", "經"),
                ("jig ", "說"),
                ("su3jig kg6ka7", "你說什麼"),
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
    // The supplemental dictionary contains 楓之谷, so learn its unlisted homophone.
    let word = "豐之谷";
    let reading = ["ㄈㄥ".into(), "ㄓ".into(), "ㄍㄨˇ".into()];
    let lexicon = shanjie_core::engine::windows_base_lexicon(&data).unwrap();
    assert!(lexicon.entries(&reading).iter().all(|(entry, _)| *entry != word), "learning fixture {word} must be absent from the shipped lexicon");
    for profile in [shanjie_core::lm::Profile::Chat, shanjie_core::lm::Profile::Formal] {
        let mut e = Engine::new_with_personal(&data, Layout::Standard, None, shanjie_core::engine::PACK_ALL).unwrap();
        e.load_lm(&data.join("models/builtin/bigram.sjlm")).unwrap();
        e.set_profile(profile).unwrap();
        e.set_prediction(false).unwrap();
        e.set_windows_input_options(1 << 21);
        e.set_key_scheme(1).unwrap();
        e.set_learning(true);
        let type_word = |e: &mut Engine| {
            let mut text = String::new();
            for ch in "z/ 5 ej3".chars() {
                text = e.key(if ch == ' ' { Key::new(KeyKind::Space) } else { Key::ch(ch, 0) }).unwrap().preedit;
            }
            text
        };
        assert_eq!(type_word(&mut e), "風之谷");
        e.key(Key::new(KeyKind::Home)).unwrap();
        let mut out = e.key(Key::new(KeyKind::Down)).unwrap();
        loop {
            if let Some(index) = out.candidates.iter().position(|w| w == "豐") {
                e.pick(index).unwrap().unwrap();
                break;
            }
            assert!(out.first as usize + out.candidates.len() < out.total as usize, "豐 must be selectable");
            out = e.key(Key::new(KeyKind::Space)).unwrap();
        }
        assert!(e.learner().new_word_day(&reading, word).is_some());
        assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit, "豐");
        e.key(Key::new(KeyKind::End)).unwrap();
        assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit, "之谷");
        assert_eq!(type_word(&mut e), word);
    }
}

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
    let digit = listed.iter().position(|w| w == "1").expect("the digit is listed");
    assert_eq!(listed.get(digit + 1).map(String::as_str), Some("１"), "prediction={prediction} cands={listed:?}");
    assert!(!listed.iter().any(|w| w == "ㄅ"), "prediction={prediction} cands={listed:?}");

    // 1 + Space, 1 + Enter and 184 keep their existing upstream-English behavior.
    e.reset(ResetMode::Discard);
    e.key(Key::ch('1', 0)).unwrap();
    assert_eq!(e.key(Key::new(KeyKind::Space)).unwrap().preedit, "1 ");
    e.reset(ResetMode::Discard);
    e.key(Key::ch('1', 0)).unwrap();
    assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit, "1");
    e.reset(ResetMode::Discard);
    for ch in "184".chars() { e.key(Key::ch(ch, 0)).unwrap(); }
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
    let mut e = Engine::new_with_personal(&data, Layout::Standard, None, shanjie_core::engine::PACK_ALL).unwrap();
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
            let out = if ch == ' ' { e.key(Key::new(KeyKind::Space)).unwrap() } else { e.key(Key::ch(ch, 0)).unwrap() };
            preedit = out.preedit;
        }
        assert_eq!(preedit, want, "keys={keys}");
    }
    // Upstream PR #80 (english.tsv) reads context-free reversed "o1 " as English "o1"
    // at the closing key (Revert::Auto) with Esc restoring "杯"; with auto-English off it stays "杯".
    e.reset(shanjie_core::engine::ResetMode::Discard);
    e.key(Key::ch('o', 0)).unwrap();
    e.key(Key::ch('1', 0)).unwrap();
    assert_eq!(e.key(Key::new(KeyKind::Space)).unwrap().preedit, "o1", "keys=o1  (auto-English on)");
    assert_eq!(e.key(Key::new(KeyKind::Esc)).unwrap().preedit, "杯", "Esc restores o1  to 杯");
    e.set_english_auto(false).unwrap();
    e.reset(shanjie_core::engine::ResetMode::Discard);
    e.key(Key::ch('o', 0)).unwrap();
    e.key(Key::ch('1', 0)).unwrap();
    assert_eq!(e.key(Key::new(KeyKind::Space)).unwrap().preedit, "杯", "keys=o1  (auto-English off)");
    e.set_english_auto(true).unwrap();

    // 連續快打整句測試：倒序按鍵流是否能正確辨識為中文，而非退化為英數字串
    e.reset(shanjie_core::engine::ResetMode::Discard);
    let mut sentence_preedit = String::new();
    let sentence_keys = "g4z.3vm ul49x6o1 8d zo wu6gp6";
    for ch in sentence_keys.chars() {
        let out = if ch == ' ' { e.key(Key::new(KeyKind::Space)).unwrap() } else { e.key(Key::ch(ch, 0)).unwrap() };
        sentence_preedit = out.preedit;
    }
    assert_eq!(sentence_preedit, "是否需要來杯咖啡提神", "fast typing whole sentence");

    // A stored guard setting must not change digit candidates while mixing is off.
    e.set_prediction(false).unwrap();
    for (upstream, guard) in [(false, false), (false, true), (true, false), (true, true)] {
        e.reset(shanjie_core::engine::ResetMode::Discard);
        e.set_upstream_english(upstream, true, true, guard).unwrap();
        e.set_mixed_input(false);
        e.insert_windows_literal("823").unwrap();
        let out = e.key(Key::new(KeyKind::Down)).unwrap();
        assert_eq!(out.candidates.iter().any(|word| word == "打"), upstream && guard,
            "upstream={upstream} guard={guard}: {:?}", out.candidates);
    }
    e.reset(shanjie_core::engine::ResetMode::Discard);
    e.set_upstream_english(false, true, true, false).unwrap();
    e.set_mixed_input(true);
    e.insert_windows_literal("823").unwrap();
    assert!(e.key(Key::new(KeyKind::Down)).unwrap().candidates.iter().any(|word| word == "打"));

    e.reset(shanjie_core::engine::ResetMode::Discard);
    e.set_mixed_input(false);
    e.set_upstream_english(true, true, true, true).unwrap();
    for digits in ["1234567890", "3.14", "2026/11/08", "2026-11-08"] {
        let commits = [false, true].map(|guard| {
            e.reset(shanjie_core::engine::ResetMode::Discard);
            e.set_upstream_english(true, true, true, guard).unwrap();
            for ch in digits.chars() { e.key(Key::ch(ch, 0)).unwrap(); }
            e.key(Key::new(KeyKind::Enter)).unwrap().commit
        });
        assert_eq!(commits[1], commits[0], "digit scoring must stay consistent: {digits}");
    }
    e.reset(shanjie_core::engine::ResetMode::Discard);
    for ch in "RTX4090".chars() {
        let modifiers = if ch.is_ascii_uppercase() { MOD_SHIFT } else { 0 };
        e.key(Key::ch(ch, modifiers)).unwrap();
    }
    assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit, "RTX4090");
}

#[test]
#[ignore = "Reads the built data and model in dist/data; scripts/verify.ps1 and the release job run it after the build"]
fn tone3_sandhi_and_auto_english_coexist_with_windows_modes() {
    let data = test_data_root();
    let model = data.join("models/builtin/bigram.sjlm");
    let press = |e: &mut Engine, keys: &str| {
        let mut out = None;
        for ch in keys.chars() {
            let key = if ch == ' ' { Key::new(KeyKind::Space) } else { Key::ch(ch, 0) };
            out = Some(e.key_with_latin(key, ch.is_ascii_alphabetic().then_some(ch)).unwrap());
        }
        out.unwrap()
    };
    let all_candidates = |e: &mut Engine| {
        let mut out = e.key(Key::new(KeyKind::Down)).unwrap();
        let total = out.total as usize;
        let mut items = Vec::with_capacity(total);
        let mut last_page_len = out.candidates.len();
        while items.len() < total {
            last_page_len = out.candidates.len();
            for cand in &out.candidates {
                if items.len() < total { items.push(cand.clone()); }
            }
            if items.len() < total {
                out = e.key(Key::new(KeyKind::Space)).unwrap();
            }
        }
        (items, last_page_len)
    };

    for right in [false, true] {
        for mixed in [false, true] {
            let mut e = Engine::new_with_personal(&data, Layout::Standard, None, shanjie_core::engine::PACK_ALL).unwrap();
            e.load_lm(&model).unwrap();
            e.set_windows_input_options((1 << 21) | (1 << 23));
            e.set_key_scheme(right as u32).unwrap();
            e.set_mixed_input(mixed);
            e.set_upstream_english(!mixed, false, true, true).unwrap();
            assert!(e.tone3());
            assert!(e.auto_table_loaded(), "english.tsv must load through Windows resident cache");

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
                assert_eq!(press(&mut e, digits).preedit, digits, "right={right} mixed={mixed}");
                assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit, digits);
            }

            // Turning tone3 off stops third-tone sandhi, colloquial neutral syllables, and `colloq` rows.
            e.set_tone3(false).unwrap();
            for (keys, blocked) in [("ji6vu;3", "我想"), ("xu4c97", "厲害"), ("bk4w/ w/ ", "熱騰騰")] {
                e.reset(ResetMode::Discard);
                assert_ne!(press(&mut e, keys).preedit, blocked, "tone3 off right={right} mixed={mixed} keys={keys}");
            }
            e.set_tone3(true).unwrap();
            e.reset(ResetMode::Discard);

            // Closing-key auto-English runs in upstream English mode (overwrite=0) and stays out of raw-key mixing.
            let speech = press(&mut e, "speech ");
            if !mixed {
                assert_eq!(speech.preedit, "speech", "right={right}");
                assert_eq!(speech.english_run_utf16_len, 0, "Space auto-English produces a finished token");
                let speech_snapshot = shanjie_shell::protocol::Snapshot {
                    preedit: speech.preedit.clone(),
                    english_run_utf16_start: speech.english_run_utf16_start,
                    english_run_utf16_len: speech.english_run_utf16_len,
                    ..Default::default()
                };
                assert_eq!(shanjie_shell::input::panel_view(speech_snapshot.clone(), false, true).english_run_utf16_len, 0);
                assert_eq!(shanjie_shell::input::panel_view(speech_snapshot, false, false).english_run_utf16_len, 0);
                let token_cands = e.key(Key::new(KeyKind::Down)).unwrap().candidates;
                assert_eq!(token_cands[0], "speech", "right={right} token_cands={token_cands:?}");
                assert!(token_cands.iter().any(|w| w == "SPEECH") && token_cands.len() >= 4, "right={right} token_cands={token_cands:?}");
                let picked_upper = token_cands.iter().position(|w| w == "SPEECH").unwrap();
                assert_eq!(e.pick(picked_upper).unwrap().unwrap().preedit, "SPEECH", "right={right}");
                let token_cands2 = e.key(Key::new(KeyKind::Down)).unwrap().candidates;
                let zh_idx = token_cands2.len() - 1;
                let picked_zh = e.pick(zh_idx).unwrap().unwrap();
                assert_eq!(picked_zh.preedit, token_cands2[zh_idx], "right={right} zh fallback");
                assert_ne!(picked_zh.preedit, "SPEECH", "right={right}");

                e.reset(ResetMode::Discard);
                assert_eq!(press(&mut e, "speech ").preedit, "speech", "right={right}");
                let undone = e.key(Key::new(KeyKind::Esc)).unwrap();
                assert!(!undone.preedit.is_empty() && undone.preedit != "speech", "Esc undoes Space auto-English");
                let (cands, last_page_len) = all_candidates(&mut e);
                assert!(cands.len() >= 2 && cands[cands.len() - 2..] == ["speech", "SPEECH"], "right={right} cands={cands:?}");
                let upper_idx = last_page_len - 1;
                assert_eq!(e.pick(upper_idx).unwrap().unwrap().preedit, "SPEECH", "right={right}");

                // Tone-key auto-English opens an English run; PR #121 english_hint controls only the panel hint
                // without altering the run underline or Esc replay.
                e.reset(ResetMode::Discard);
                let tone_run = press(&mut e, "ps4");
                assert_eq!(tone_run.preedit, "ps4", "right={right}");
                assert_eq!(tone_run.english_run_utf16_len, 3, "right={right}");
                let run_snapshot = shanjie_shell::protocol::Snapshot {
                    preedit: tone_run.preedit.clone(),
                    english_run_utf16_start: tone_run.english_run_utf16_start,
                    english_run_utf16_len: tone_run.english_run_utf16_len,
                    ..Default::default()
                };
                assert_eq!(shanjie_shell::input::panel_view(run_snapshot.clone(), false, true).english_run_utf16_len, 3);
                let hidden = shanjie_shell::input::panel_view(run_snapshot.clone(), false, false);
                assert!(hidden.preedit.is_empty() && hidden.english_run_utf16_len == 0);
                let underlined = shanjie_shell::input::panel_view(run_snapshot, true, false);
                assert!(underlined.preedit == "ps4" && underlined.english_run_utf16_len == 3);
                let replayed = e.key(Key::new(KeyKind::Esc)).unwrap();
                assert!(replayed.english_run_utf16_len == 0 && !replayed.preedit.is_empty() && replayed.preedit != "ps4", "right={right} replayed={}", replayed.preedit);
            } else {
                assert_eq!(speech.preedit, "speech ", "raw-key mixing keeps its own literal space");
            }
        }
    }
}

fn check_one_symbol_typo(layout: Layout, mixed: bool, right: bool) {
    let data = test_data_root();
    for profile in [Profile::Chat, Profile::Formal] {
        let mut engine = Engine::new_with_personal(&data, layout, None, 0).unwrap();
        engine.load_lm(&data.join("models/builtin/bigram.sjlm")).unwrap();
        engine.set_profile(profile).unwrap();
        engine.set_windows_input_options(1 << 23);
        engine.set_key_scheme(right as u32).unwrap();
        engine.set_upstream_english(!mixed, true, true, true).unwrap();
        engine.set_mixed_input(mixed);
        engine.set_fuzzy(32).unwrap();
        engine.set_learning(true);
        for action in 0..3 {
            let target = if action == 0 { "想" } else { "小" };
            let expected = format!("我{target}去");
            engine.set_left_context("測試");
            for syllable in ["ㄨㄛˇ", "ㄒㄧㄟˇ", "ㄑㄩˋ"] {
                for symbol in syllable.chars() {
                    let key = layout.key_of_tone(symbol).or_else(|| layout.key_of_symbol(symbol)).unwrap();
                    engine.key(Key::ch(key, 0)).unwrap();
                }
            }
            engine.key(Key::new(KeyKind::Home)).unwrap();
            engine.key(Key::new(KeyKind::Right)).unwrap();
            if !right { engine.key(Key::new(KeyKind::Right)).unwrap(); }
            let opened = engine.key(Key::new(KeyKind::Down)).unwrap();
            let selected = opened.candidates.iter().position(|word| word == target)
                .unwrap_or_else(|| panic!("eten={} mixed={mixed} right={right}: {:?}", layout == Layout::Eten, opened.candidates));
            if action == 2 {
                for _ in 0..selected { engine.key(Key::new(KeyKind::Right)).unwrap(); }
                engine.key(Key { modifiers: shanjie_core::engine::MOD_COMMAND, ..Key::new(KeyKind::Backspace) }).unwrap();
                assert!(engine.learner().records().iter().all(|record| record.word != target));
                engine.reset(ResetMode::Discard);
            } else {
                let picked = engine.pick(selected).unwrap().unwrap();
                assert_eq!(picked.preedit, expected, "mixed={mixed} right={right}");
                engine.key(Key::new(KeyKind::End)).unwrap();
                assert_eq!(engine.key(Key::new(KeyKind::Enter)).unwrap().commit, expected);
                if action == 1 {
                    let learned: Vec<_> = engine.learner().records().iter().map(|record| (&record.reading, &record.word)).collect();
                    assert!(engine.learner().records().iter().any(|record| record.word == target),
                        "mixed={mixed} right={right} target={target} learned={learned:?}");
                }
            }
            assert!(engine.learner().records().iter().all(|record| record.reading.iter().all(|reading| reading != "ㄒㄧㄟˇ")));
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
        let mut engine = Engine::new_with_personal(&data, layout, None,
            shanjie_core::engine::PACK_ACG | shanjie_core::engine::PACK_IT
                | shanjie_core::engine::PACK_MEME | shanjie_core::engine::PACK_BEAUTY).unwrap();
        engine.load_lm(&data.join("models/builtin/bigram.sjlm")).unwrap();
        engine.set_prediction(true).unwrap();
        for mixed in [false, true] {
            engine.set_abbreviation(true).unwrap();
            engine.set_upstream_english(!mixed, false, true, true).unwrap();
            engine.set_mixed_input(mixed);
            for (symbols, expected) in [("ㄇㄊ", "明天"), ("ㄇㄅㄈ", "沒辦法"), ("ㄗㄨㄟㄐㄧㄣ", "最近")] {
                engine.reset(ResetMode::Discard);
                let mut snapshot = engine.set_prediction(true).unwrap();
                for symbol in symbols.chars() {
                    snapshot = engine.key(Key::ch(layout.key_of_symbol(symbol).unwrap(), 0)).unwrap();
                }
                assert_eq!(snapshot.candidates.first().map(String::as_str), Some(expected),
                    "eten={} mixed={mixed} symbols={symbols}", layout == Layout::Eten);
                let picked = engine.pick(0).unwrap().unwrap();
                assert_eq!(picked.preedit, expected);
                engine.key(Key::new(KeyKind::End)).unwrap();
                assert_eq!(engine.key(Key::new(KeyKind::Enter)).unwrap().commit, expected);
            }
            engine.set_abbreviation(false).unwrap();
            engine.set_mixed_input(mixed);
        }
    }
}

#[test]
fn keys_the_tip_leaves_to_the_app_are_the_ones_the_core_passes() {
    use shanjie_core::ffi::ShanjieKey;
    use shanjie_shell::input::IdleKeys;
    let lex = Arc::new(Lexicon::parse("ㄋㄧˇ 你 -1\n").unwrap());
    for (eten, layout) in [(false, Layout::Standard), (true, Layout::Eten)] {
        for scheme1 in [false, true] {
            for (mixed, english) in [(false, false), (true, false), (false, true)] {
                for idle_symbols in [false, true] {
                    for (half_mask, mcbopomofo) in [(0, false), (0, true), (0x0060_99FF, false), ((1 << 27) - 1, true)] {
                        for zhuyin_only in [false, true] {
                            let mut e = Engine::with_lexicon(Arc::clone(&lex), layout);
                            e.set_windows_input_options((1 << 21) | (1 << 23) | (idle_symbols as u32) << 28
                                | (scheme1 as u32) << 24 | (scheme1 as u32) << 30 | (zhuyin_only as u32) << 25);
                            e.set_key_scheme(scheme1 as u32).unwrap();
                            e.set_punct_layout(mcbopomofo as u32).unwrap();
                            e.set_half_punct(half_mask).unwrap();
                            e.set_mixed_input(mixed);
                            e.set_upstream_english(english, false, true, true).unwrap();
                            let idle = IdleKeys { scheme1, eten, idle_symbols, letters: mixed || (english && !eten), half_mask, windows_full_punct_mask: 0, mcbopomofo };
                            for modifiers in [0, MOD_SHIFT] {
                                for c in "abcdefghijklmnopqrstuvwxyz0123456789`-=[]\\;',./".chars() {
                                    e.reset(ResetMode::Discard);
                                    let out = e.key(Key::ch(c, modifiers)).unwrap();
                                    let key = ShanjieKey { kind: 1, ch: c as u32, modifiers };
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
}

/// The active-word underline covers the character the sentence row highlights: the one at the caret in the
/// Windows key scheme (right anchor), the one before the caret in upstream's scheme.
#[test]
fn active_span_covers_the_highlighted_character() {
    use shanjie_core::lm::{CappedLexicon, Lm};
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../upstream/shanjie/eval/golden/kn-tiny");
    // kn-tiny holds a few toy words; the sentence needs its words and every syllable on its own.
    let text = std::fs::read_to_string(dir.join("lexicon.txt")).unwrap()
        + "ㄐㄧㄣ-ㄊㄧㄢ 今天 -3.0\nㄊㄧㄢ-ㄑㄧˋ 天氣 -3.0\nㄖㄨˊ-ㄏㄜˊ 如何 -3.0\n"
        + "ㄐㄧㄣ 今 -5.0\nㄊㄧㄢ 天 -5.0\nㄑㄧˋ 氣 -5.0\nㄖㄨˊ 如 -5.0\nㄏㄜˊ 何 -5.0\n";
    let lexicon = Arc::new(Lexicon::parse(&text).unwrap());
    let lm = Arc::new(Lm::parse_with_classes(
        &std::fs::read(dir.join("bigram.sjlm")).unwrap(),
        &std::fs::read(dir.join("classes.sjc")).unwrap(),
    ).unwrap());
    let capped = Arc::new(CappedLexicon::new(lexicon.clone(), "", &lm, None).unwrap());
    let mut failures = Vec::new();
    for scheme in [1, 0] {
        let right = scheme == 1;
        let mut engine = Engine::with_lexicon(lexicon.clone(), Layout::Standard);
        engine.set_lm(Arc::clone(&lm), Arc::clone(&capped));
        engine.set_key_scheme(scheme).unwrap();
        let mut out = engine.set_prediction(false).unwrap();
        for syllable in ["ㄐㄧㄣ", "ㄊㄧㄢ", "ㄊㄧㄢ", "ㄑㄧˋ", "ㄖㄨˊ", "ㄏㄜˊ"] {
            let mut toned = false;
            for symbol in syllable.chars() {
                let key = if let Some(tone) = Layout::Standard.key_of_tone(symbol) { toned = true; tone } else { Layout::Standard.key_of_symbol(symbol).unwrap() };
                out = engine.key(Key::ch(key, 0)).unwrap();
            }
            if !toned { out = engine.key(Key::new(KeyKind::Space)).unwrap(); }
        }
        assert_eq!(out.preedit, "今天天氣如何", "scheme={scheme} decode");
        loop {
            let units: Vec<u16> = out.preedit.encode_utf16().collect();
            let cursor = out.cursor_utf16 as usize;
            let highlighted = if right { (cursor < units.len()).then_some(cursor) } else { Some(cursor.saturating_sub(1)) };
            if let Some(at) = highlighted {
                let (start, len) = (out.active_span_utf16_start as usize, out.active_span_utf16_len as usize);
                let line = format!("scheme={scheme} cursor={cursor} highlight={} underline={}",
                    String::from_utf16_lossy(&units[at..at + 1]), String::from_utf16_lossy(&units[start..(start + len).min(units.len())]));
                println!("{line}");
                if !(start <= at && at < start + len) { failures.push(line); }
            }
            if cursor == 0 { break; }
            out = engine.key(Key::new(KeyKind::Left)).unwrap();
        }
    }
    assert!(failures.is_empty(), "underline missed the highlighted character:\n{}", failures.join("\n"));
}

#[test]
fn windows_symbol_width_uses_only_the_enabled_keys() {
    use shanjie_core::ffi::ShanjieKey;
    use shanjie_shell::{input::IdleKeys, profile::Document};
    let lexicon = Arc::new(Lexicon::parse("ㄋㄧˇ 你 -1\n").unwrap());
    let mut profile = Document::parse("[profile]\ninteraction=windows\n[punctuation]\nwindows_full_punct_mask=8388610\n").unwrap();
    let mut engine = Engine::with_lexicon(Arc::clone(&lexicon), Layout::Standard);
    engine.set_key_scheme(1).unwrap();
    for (enabled, expected) in [(false, "!"), (true, "！"), (false, "!"), (true, "！")] {
        profile.set("punctuation", "windows_custom_punct", enabled as u32);
        engine.set_windows_full_punct(profile.windows_full_punct_mask());
        engine.set_windows_input_options(1 << 28);
        engine.reset(ResetMode::Discard);
        assert_eq!(engine.key(Key::ch('1', MOD_SHIFT)).unwrap().preedit, expected);
        assert_eq!(engine.key(Key::ch('9', MOD_SHIFT)).unwrap().preedit, format!("{expected}("));
        let bracket = if enabled { "［" } else { "[" };
        assert_eq!(engine.key(Key::ch('[', 0)).unwrap().preedit, format!("{expected}({bracket}"));
        assert_eq!(engine.key(Key::new(KeyKind::Enter)).unwrap().commit, format!("{expected}({bracket}"));
        if enabled {
            engine.set_windows_input_options(0);
            let idle = IdleKeys::from_profile(&profile, false);
            assert!(!idle.passes(ShanjieKey { kind: 1, ch: '1' as u32, modifiers: MOD_SHIFT }));
            assert!(idle.passes(ShanjieKey { kind: 1, ch: '9' as u32, modifiers: MOD_SHIFT }));
            assert_eq!(engine.key(Key::ch('1', MOD_SHIFT)).unwrap().commit, "！");
            assert!(!engine.key(Key::ch('9', MOD_SHIFT)).unwrap().handled);
        }
    }
    let mut eten = Engine::with_lexicon(lexicon, Layout::Eten);
    eten.set_key_scheme(1).unwrap();
    eten.set_windows_input_options(1 << 28);
    eten.set_windows_full_punct((1 << 22) | (1 << 26));
    for (key, reading) in [('=', "ㄦ"), ('\'', "ㄘ")] {
        eten.reset(ResetMode::Discard);
        assert_eq!(eten.key(Key::ch(key, 0)).unwrap().preedit, reading);
    }
}
