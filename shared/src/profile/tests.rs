use super::*;
mod migration;

#[test]
fn ranking_follows_the_program_when_automatic() {
    let doc = super::Document::parse("[engine]\nranking=auto\n").unwrap();
    assert_eq!(
        (
            doc.ranking(Some("Discord.exe")),
            doc.ranking(Some("WINWORD.EXE")),
            doc.ranking(None)
        ),
        (0, 1, 1)
    );
    let doc =
        super::Document::parse("[engine]\nranking=auto\nchat_apps=winword.exe; notepad.exe\n")
            .unwrap();
    assert_eq!(
        (
            doc.ranking(Some("WINWORD.EXE")),
            doc.ranking(Some("Notepad.exe")),
            doc.ranking(Some("discord.exe"))
        ),
        (0, 0, 1)
    );
    for (fixed, want) in [("chat", 0), ("formal", 1)] {
        let doc = super::Document::parse(&format!("[engine]\nranking={fixed}\n")).unwrap();
        assert_eq!(
            (doc.ranking(Some("discord.exe")), doc.ranking(None)),
            (want, want)
        );
    }
}
#[test]
fn presets_keep_the_personal_engine_choices() {
    assert!(super::FUZZY_KEYS
        .iter()
        .all(|k| super::PERSONAL[0].1.contains(k)));
    let mine = "[profile]\nschema=8\n[engine]\nrerank=0\nrerank_level=aggressive\nfuzzy_zh_z=1\n[input]\ncjk_spacing=1\n";
    let doc = super::Document::parse(&super::preset(mine, false).unwrap()).unwrap();
    assert!(
        !doc.flag("engine", "rerank", true)
            && doc.flag("engine", "fuzzy_zh_z", false)
            && doc.flag("input", "cjk_spacing", false)
    );
    assert_eq!(doc.get("engine", "rerank_level", ""), "aggressive");
}
#[test]
fn one_symbol_fuzzy_defaults_off_and_preserves_the_older_five_bits() {
    for profile in [
        include_str!("../../../profiles/windows.ini"),
        include_str!("../../../profiles/upstream.ini"),
        "[profile]\nschema=9\n",
    ] {
        let mut doc = Document::parse(profile).unwrap();
        doc.migrate();
        assert_eq!(doc.fuzzy() & 32, 0);
        for key in &FUZZY_KEYS[..5] {
            doc.set("engine", key, 1);
        }
        assert_eq!(doc.fuzzy(), 31);
        doc.set("engine", "fuzzy_one_sym", 1);
        doc.migrate();
        assert_eq!(Document::parse(&doc.content()).unwrap().fuzzy(), 63);
        assert_eq!(crate::protocol::Config::from_profile(&doc).fuzzy, 63);
        for windows in [false, true] {
            let changed = Document::parse(&preset(&doc.content(), windows).unwrap()).unwrap();
            assert_eq!(changed.fuzzy(), 63);
        }
    }
}
fn template(windows: bool) -> Document {
    Document::parse(if windows {
        include_str!("../../../profiles/windows.ini")
    } else {
        include_str!("../../../profiles/upstream.ini")
    })
    .unwrap()
}
#[test]
fn idle_symbols_use_the_interaction_default_and_keep_saved_choices() {
    let enabled = |doc: &Document| doc.input_options() & (1 << 28) != 0;
    for (windows, interaction) in [(true, "windows"), (false, "shanjie")] {
        assert_eq!(
            enabled(&template(windows)),
            windows,
            "{interaction} template"
        );
        let mut old = Document::parse(&format!(
            "[profile]\nschema=10\ninteraction={interaction}\n"
        ))
        .unwrap();
        old.migrate();
        assert_eq!(
            enabled(&old),
            windows,
            "{interaction} profile without the setting"
        );
        for value in [0, 1] {
            old.set("punctuation", "symbols_in_composition", value);
            old.migrate();
            assert_eq!(
                enabled(&old),
                value == 1,
                "{interaction} saved choice {value}"
            );
        }
        // Older templates saved 0 as the default: Windows turns it on once, upstream keeps it.
        let mut saved = Document::parse(&format!("[profile]\nschema=11\ninteraction={interaction}\n[punctuation]\nsymbols_in_composition=0\n")).unwrap();
        saved.migrate();
        assert_eq!(
            enabled(&saved),
            windows,
            "{interaction} profile saved by an older template"
        );
    }
}
#[test]
fn templates_default_to_raw_key_mixing_with_stored_panel_off() {
    for windows in [true, false] {
        let doc = template(windows);
        assert!(
            doc.mixing_choice() == MixingChoice::RawKeys
                && !doc.flag("input", "upstream_english", true)
                && !doc.flag("candidates", "reading_panel", true)
                && doc.reading_panel()
        );
    }
}
#[test]
fn english_overwrite_defaults_off_and_keeps_explicit_choices() {
    for (windows, interaction) in [(true, "windows"), (false, "shanjie")] {
        assert!(!template(windows).flag("input", "english_overwrite", true));
        for schema in [6, 9] {
            for (setting, enabled) in [
                ("", false),
                ("english_overwrite=0", false),
                ("english_overwrite=1", true),
            ] {
                let mut doc = Document::parse(&format!(
                    "[profile]\nschema={schema}\ninteraction={interaction}\n[input]\n{setting}\n"
                ))
                .unwrap();
                doc.migrate();
                assert_eq!(doc.flag("input", "english_overwrite", !enabled), enabled);
                for use_windows in [true, false] {
                    let preset_text = preset(&doc.content(), use_windows).unwrap();
                    assert_eq!(
                        Document::parse(&preset_text).unwrap().flag(
                            "input",
                            "english_overwrite",
                            !enabled
                        ),
                        enabled
                    );
                }
            }
        }
    }
}
#[test]
fn shanjie_template_follows_upstream_defaults() {
    let doc = template(false);
    for (section, key) in [
        ("shortcuts", "shift_toggle"),
        ("input", "learning"),
        ("input", "caps_lock_english"),
        ("shortcuts", "forget_candidate"),
    ] {
        assert!(doc.flag(section, key, false), "{key}");
    }
}
#[test]
fn stale_big5_values_load_harmlessly() {
    let stale = "[profile]\nschema=9\ninteraction=windows\n[candidates]\nbig5=1\n";
    let mut doc = Document::parse(stale).unwrap();
    doc.migrate();
    assert!(!doc.0["candidates"].contains_key("big5"));
    assert!(!preset(stale, true).unwrap().contains("big5"));
    assert!(!import_preset(stale, stale).unwrap().contains("big5"));
}
#[test]
fn raw_key_mixing_forces_the_reading_panel_without_rewriting_it() {
    let doc = |mixed, upstream, panel| {
        let mut doc = Document::parse(&format!("[profile]\nschema=9\ninteraction=windows\n[input]\nmixed_input={mixed}\nupstream_english={upstream}\n[candidates]\nreading_panel={panel}\n")).unwrap();
        doc.migrate();
        doc
    };
    // Off, upstream only, then the user's own choice.
    assert!(!doc(0, 0, 0).reading_panel() && !doc(0, 1, 0).reading_panel());
    assert!(doc(0, 1, 1).reading_panel());
    // Raw-key mixing, also from a profile that had upstream's on beside it; the stored value stays 0.
    for upstream in [0, 1] {
        let forced = doc(1, upstream, 0);
        assert!(forced.reading_panel() && !forced.flag("candidates", "reading_panel", true));
    }
}
#[test]
fn the_panel_without_the_reading_row_closes_on_composition_alone() {
    let state = |candidates: &[&str], reading_hint| crate::protocol::Snapshot {
        preedit: "gj".into(),
        cursor: 2,
        candidates: candidates.iter().map(|c| c.to_string()).collect(),
        reading_hint,
        ..Default::default()
    };
    let closed = crate::input::panel_view(state(&[], false), false, true);
    assert!(
        closed.preedit.is_empty() && closed.candidates.is_empty(),
        "nothing left to draw: the panel closes"
    );
    let listed = crate::input::panel_view(state(&["好"], false), false, true);
    assert!(
        listed.preedit.is_empty() && listed.candidates.len() == 1,
        "candidates without the sentence row"
    );
    assert_eq!(
        crate::input::panel_view(state(&["ㄕㄨ", "gj"], true), false, true).preedit,
        "gj",
        "a hint always draws"
    );
    let on = crate::input::panel_view(state(&[], false), true, true);
    assert!(on.preedit == "gj" && on.cursor == 2);
}
#[test]
fn the_english_hint_switch_only_removes_the_hint_only_panel() {
    let run = |preedit: &str| crate::protocol::Snapshot {
        preedit: preedit.into(),
        english_run_utf16_len: 3,
        ..Default::default()
    };
    assert_eq!(
        crate::input::panel_view(run("你hel"), false, true).english_run_utf16_len,
        3,
        "hint on keeps the run"
    );
    assert_eq!(
        crate::input::panel_view(run("你hel"), false, false).english_run_utf16_len,
        0,
        "hint off and nothing else to draw: the panel closes"
    );
    assert_eq!(
        crate::input::panel_view(run("你hel"), true, false).english_run_utf16_len,
        3,
        "the sentence row keeps its run underline"
    );
}
#[test]
fn dictionary_newlines_preserve_rows_and_scores() {
    let rows = ["ㄋㄧˇ  你", "ㄏㄠˇ\t好\t-1.25"];
    let expected = "ㄋㄧˇ\t你\t-0.01\nㄏㄠˇ\t好\t-1.25\n";
    for newline in ["\n", "\r\n", "\r"] {
        let input = format!(
            "{newline} {}{newline}{newline}{} {newline}",
            rows[0], rows[1]
        );
        assert_eq!(dictionary_content(&input).unwrap(), expected);
        assert_eq!(
            dictionary_content(&expected.replace('\n', newline)).unwrap(),
            expected
        );
    }
    assert_eq!(
        dictionary_content("ㄋㄧˇ 你\rㄏㄠˇ 好\nㄕㄢˋ-ㄐㄧㄝˇ 善解\r\n")
            .unwrap()
            .lines()
            .count(),
        3
    );
}
#[test]
fn dictionary_newlines_do_not_relax_validation() {
    for invalid in [
        "ㄋㄧˇ 你好",
        "invalid 你",
        "ㄋㄧˇ 你 0.5",
        "ㄋㄧˇ 你 NaN",
        "ㄋㄧˇ 你 -inf",
        "ㄋㄧˇ 你 -0.01 extra",
    ] {
        for newline in ["\n", "\r\n", "\r"] {
            assert!(dictionary_content(&format!("ㄏㄠˇ 好{newline}{invalid}")).is_err());
        }
    }
}
#[test]
fn shared_presets_keep_personal_choices_and_reject_bad_values() {
    let mine = "[profile]\nschema=6\ninteraction=windows\n[input]\ndictionary=mine.tsv\nkeyboard=2\n[appearance]\nfont_size=24\nfont_family=Segoe UI\n";
    let source = "[profile]\nschema=6\ninteraction=windows\n[appearance]\nfont_family=Comic Sans MS\n[input]\ndictionary=../evil.tsv\nkeyboard=1\n[punctuation]\nstyle=mcbopomofo\n[candidates]\nlayout=horizontal\n";
    let shared = export_preset(source, "朋友\n", "").unwrap();
    assert!(
        !shared.contains("dictionary")
            && !shared.contains("\nkeyboard=")
            && !shared.contains("[appearance]")
    );
    let merged = Document::parse(&import_preset(mine, &shared).unwrap()).unwrap();
    assert_eq!(merged.get("input", "dictionary", ""), "mine.tsv");
    assert!(!merged.0["input"].contains_key("keyboard"));
    assert_eq!(merged.number("appearance", "font_size", 0), 24);
    assert_eq!(merged.get("appearance", "font_family", ""), "Segoe UI");
    assert_ne!(merged.input_options() & (1 << 26), 0);
    assert_eq!(merged.get("candidates", "layout", ""), "horizontal");
    assert_eq!(merged.get("preset", "name", ""), "朋友");
    for bad in [
        // Legacy values (e.g. layout=grid) are migrated first; unknown ones are refused.
        "[candidates]\nenter_to_cursor=2\n",
        "[punctuation]\nstyle=unknown\n",
        "[input]\nescape_x=1\nmixed_input=2\n",
        "[shortcuts]\nshift_side=x\n",
    ] {
        assert!(import_preset(mine, bad).is_err(), "{bad}");
    }
}
#[test]
fn half_punctuation_is_opt_in_and_presets_keep_the_mask() {
    let mut p = Document::parse("[profile]\nschema=9\n").unwrap();
    assert_eq!(p.half_punct_mask(), 0);
    p.set("punctuation", "half_punct", 1);
    assert_eq!(p.half_punct_mask(), HALF_PUNCT_DEFAULT_MASK);
    let custom_mask = (1 << 2) | (1 << 24);
    p.set("punctuation", "half_punct_mask", custom_mask);
    let preset = export_preset(&p.content(), "半形符號", "").unwrap();
    let shared = Document::parse(&import_preset("", &preset).unwrap()).unwrap();
    assert_eq!(shared.half_punct_mask(), custom_mask);
    assert!(import_preset("", "[punctuation]\nhalf_punct_mask=134217728\n").is_err());
}

#[test]
fn zhuyin_only_defaults_and_preset_round_trip() {
    assert!(REBUILD.contains(&("input", "zhuyin_only")));
    assert!(REBUILD.contains(&("profile", "interaction")));
    for preset in [
        include_str!("../../../profiles/windows.ini"),
        include_str!("../../../profiles/upstream.ini"),
    ] {
        let mut doc = Document::parse(preset).unwrap();
        assert!(!doc.zhuyin_only());
        doc.set("input", "zhuyin_only", 1);
        let exported = export_preset(&doc.content(), "純注音", "").unwrap();
        let imported = import_preset("[profile]\nschema=9\n", &exported).unwrap();
        let doc = Document::parse(&imported).unwrap();
        assert!(doc.zhuyin_only());
        assert_ne!(doc.input_options() & (1 << 25), 0);
        assert!(doc.flag("input", "zhuyin_only", false));
        assert!(import_preset(preset, "[input]\nzhuyin_only=2\n").is_err());
    }
    let mut old = Document::parse("[profile]\nschema=8\n").unwrap();
    old.migrate();
    assert!(!old.zhuyin_only());
}
#[test]
fn tone3_sandhi_defaults_on_and_stays_personal() {
    assert!(REBUILD.contains(&("engine", "tone3_sandhi")));
    for windows in [true, false] {
        assert!(template(windows).flag("engine", "tone3_sandhi", false));
    }
    let mut old = Document::parse("[profile]\nschema=8\ninteraction=windows\n").unwrap();
    old.migrate();
    assert!(old.flag("engine", "tone3_sandhi", false));
    old.set("engine", "tone3_sandhi", 0);
    old.migrate();
    assert!(!old.flag("engine", "tone3_sandhi", true));
    for windows in [true, false] {
        let merged = Document::parse(&preset(&old.content(), windows).unwrap()).unwrap();
        assert!(!merged.flag("engine", "tone3_sandhi", true));
    }
    assert!(!export_preset(&old.content(), "public", "")
        .unwrap()
        .contains("tone3_sandhi="));
}
#[test]
fn english_hint_defaults_on_and_coexists_with_tone3_sandhi() {
    assert!(!REBUILD.contains(&("candidates", "english_hint")));
    assert!(REBUILD.contains(&("engine", "tone3_sandhi")));
    for windows in [true, false] {
        let doc = template(windows);
        assert!(doc.flag("candidates", "english_hint", false));
        assert!(doc.flag("engine", "tone3_sandhi", false));
    }
    let mut old = Document::parse("[profile]\nschema=8\ninteraction=windows\n").unwrap();
    old.migrate();
    assert!(old.flag("candidates", "english_hint", true));
    assert!(old.flag("engine", "tone3_sandhi", false));
    old.set("candidates", "english_hint", 0);
    old.set("engine", "tone3_sandhi", 0);
    let shared = export_preset(&old.content(), "english-hint", "").unwrap();
    assert!(shared.contains("english_hint=0") && !shared.contains("tone3_sandhi="));
    let imported = Document::parse(&import_preset(&old.content(), &shared).unwrap()).unwrap();
    assert!(!imported.flag("candidates", "english_hint", true));
    assert!(!imported.flag("engine", "tone3_sandhi", true));
    let reset = Document::parse(&preset(&old.content(), true).unwrap()).unwrap();
    assert!(reset.flag("candidates", "english_hint", false));
    assert!(!reset.flag("engine", "tone3_sandhi", true));
}
#[test]
fn space_symbol_toggle_defaults_and_preset_round_trip() {
    let mut old = Document::parse("[profile]\nschema=6\ninteraction=windows\n").unwrap();
    old.migrate();
    assert!(old.flag("input", "space_inputs_zhuyin", false));
    assert_eq!(old.input_options() & (1 << 20), 0);
    assert_ne!(
        old.input_options() & (1 << 22),
        0,
        "an existing profile keeps its punctuation behavior"
    );
    for preset in [
        include_str!("../../../profiles/windows.ini"),
        include_str!("../../../profiles/upstream.ini"),
    ] {
        assert_eq!(
            Document::parse(preset).unwrap().input_options() & (1 << 22),
            0,
            "new profiles follow upstream"
        );
    }
    old.set("input", "space_inputs_zhuyin", 0);
    let shared = export_preset(&old.content(), "注音候選", "").unwrap();
    let imported =
        Document::parse(&import_preset("[profile]\nschema=6\n", &shared).unwrap()).unwrap();
    assert!(!imported.flag("input", "space_inputs_zhuyin", true));
    assert_ne!(imported.input_options() & (1 << 20), 0);
    assert!(import_preset(&old.content(), "[input]\nspace_inputs_zhuyin=2\n").is_err());
}
#[test]
fn mixed_english_writing_defaults_on_and_round_trips_in_presets() {
    for template in [
        include_str!("../../../profiles/windows.ini"),
        include_str!("../../../profiles/upstream.ini"),
    ] {
        let doc = Document::parse(template).unwrap();
        assert!(doc.flag("input", "mixed_english_writing", false));
    }
    let mut doc = Document::parse("[profile]\nschema=9\n[input]\nmixed_input=1\n").unwrap();
    doc.migrate();
    assert!(doc.flag("input", "mixed_english_writing", false));
    doc.set("input", "mixed_english_writing", 0);
    doc.migrate();
    assert!(!doc.flag("input", "mixed_english_writing", true));
    let shared = export_preset(&doc.content(), "原鍵保留原大小寫", "").unwrap();
    let imported =
        Document::parse(&import_preset("[profile]\nschema=9\n", &shared).unwrap()).unwrap();
    assert!(!imported.flag("input", "mixed_english_writing", true));
    assert!(import_preset(&doc.content(), "[input]\nmixed_english_writing=2\n").is_err());
}
