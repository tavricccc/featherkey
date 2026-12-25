//! Old profiles keep explicit choices and gain each new default once.
use super::*;

#[test]
fn schema_11_drops_the_key_switches_and_folds_punctuation_into_the_half_width_mask() {
    let old = "[profile]\nschema=10\ninteraction=shanjie\n[input]\nescape=clear\nspace_commits=1\n[punctuation]\nshift_comma=0\nplain_backslash=0\nshift_period=1\n[candidates]\nanchor=left\nright_action=page\nspace_pages=0\n";
    let mut doc = super::Document::parse(old).unwrap();
    doc.migrate();
    assert!(doc.flag("punctuation", "half_punct", false));
    assert_eq!(
        doc.number("punctuation", "half_punct_mask", 0),
        1 << 18 | 1 << 25,
        "Shift+, and plain \\ stay half-width"
    );
    for (section, key) in super::REMOVED_KEYS.iter().copied().chain([
        ("punctuation", "shift_comma"),
        ("punctuation", "plain_backslash"),
    ]) {
        assert!(
            !doc.0.get(section).is_some_and(|s| s.contains_key(key)),
            "{section}.{key}"
        );
    }
    let mut kept = super::Document::parse("[profile]\nschema=10\ninteraction=shanjie\n[punctuation]\nhalf_punct=1\nhalf_punct_mask=1\nshift_slash=0\n").unwrap();
    kept.migrate();
    assert_eq!(
        kept.number("punctuation", "half_punct_mask", 0),
        1 | 1 << 20,
        "an earlier mask stays"
    );
    let mut windows = super::Document::parse(
        "[profile]\nschema=10\ninteraction=windows\n[punctuation]\nshift_comma=0\n",
    )
    .unwrap();
    windows.migrate();
    assert!(
        !windows.flag("punctuation", "half_punct", true),
        "scheme 1 already sends half-width marks"
    );
    for text in [
        include_str!("../../../../profiles/windows.ini"),
        include_str!("../../../../profiles/upstream.ini"),
    ] {
        let mut doc = super::Document::parse(text).unwrap();
        doc.set("input", "standalone_tones", 1);
        doc.set("punctuation", "style", "mcbopomofo");
        let shell = 1 << 26 | 1 << 27;
        assert_eq!(
            doc.input_options() & !(shanjie_core::engine::WINDOWS_INPUT_OPTIONS | shell),
            0,
            "every bit is one the core takes"
        );
    }
}

#[test]
fn model_selection_and_enter_migration_preserve_explicit_choices() {
    let mut old = super::Document::parse(
        "[profile]\nschema=6\ninteraction=windows\n[engine]\nclass_table=4\n",
    )
    .unwrap();
    old.migrate();
    assert!(!old.flag("candidates", "enter_to_cursor", true));
    assert_eq!(old.model_id(), "model-v6-classes-v4");
    assert!(!old.0["engine"].contains_key("class_table"));
    for builtin in ["", "model_id=model-v6-classes-v5\n"] {
        let mut doc =
            super::Document::parse(&format!("[profile]\nschema=7\n[engine]\n{builtin}")).unwrap();
        doc.migrate();
        assert_eq!(
            doc.model_id(),
            super::BUILTIN,
            "the old built-in follows the package"
        );
    }
    old.set("candidates", "enter_to_cursor", 1);
    old.set("engine", "model_id", "model-v5-classes-v3");
    old.migrate();
    assert!(old.flag("candidates", "enter_to_cursor", false));
    let preset = super::preset(&old.content(), true).unwrap();
    assert_eq!(
        super::Document::parse(&preset).unwrap().model_id(),
        "model-v5-classes-v3"
    );
    assert!(!super::export_preset(&old.content(), "public", "")
        .unwrap()
        .contains("model_id="));
}

#[test]
fn reading_item_migration_shows_it_once() {
    for (schema, interaction, space, shown) in [
        (9, "windows", 1, true),
        (9, "shanjie", 1, false),
        (9, "shanjie", 0, true),
        (10, "windows", 1, false),
    ] {
        let text = format!("[profile]\nschema={schema}\ninteraction={interaction}\n[input]\nspace_inputs_zhuyin={space}\n[candidates]\nreading_item=0\n");
        let mut doc = super::Document::parse(&text).unwrap();
        doc.migrate();
        assert_eq!(
            doc.flag("candidates", "reading_item", !shown),
            shown,
            "{interaction} schema {schema}"
        );
        assert_eq!(doc.input_options() & (1 << 29) != 0, shown);
        doc.set("candidates", "reading_item", 0);
        doc.migrate();
        assert!(
            !doc.flag("candidates", "reading_item", true),
            "an opt-out after the migration stays"
        );
    }
}

#[test]
fn backquote_migration_aligns_legacy_windows_once() {
    for (schema, interaction, enabled) in [
        (8, "windows", true),
        (9, "windows", false),
        (8, "shanjie", false),
    ] {
        let mut doc = super::Document::parse(&format!("[profile]\nschema={schema}\ninteraction={interaction}\n[shortcuts]\nbackquote_symbols=0\n")).unwrap();
        doc.migrate();
        assert_eq!(
            doc.flag("shortcuts", "backquote_symbols", !enabled),
            enabled
        );
        doc.set("shortcuts", "backquote_symbols", 0);
        doc.migrate();
        assert!(!doc.flag("shortcuts", "backquote_symbols", true));
    }
}

#[test]
fn word_packs_are_on_by_default_and_switched_on_once() {
    const PACKS: [&str; 9] = [
        "acg_pack",
        "it_pack",
        "beauty_pack",
        "meme_pack",
        "quote_pack",
        "medical_pack",
        "legal_pack",
        "astro_pack",
        "acgmeme_pack",
    ];
    let all = crate::protocol::Config::default().packs();
    for (windows, interaction) in [(true, "windows"), (false, "shanjie")] {
        assert!(
            PACKS
                .iter()
                .all(|key| template(windows).flag("engine", key, false)),
            "{interaction} template"
        );
        let saved = format!("[profile]\nschema=12\ninteraction={interaction}\n[engine]\nacg_pack=0\nquote_pack=0\nmedical_pack=0\nlegal_pack=0\n");
        let mut doc = Document::parse(&saved).unwrap();
        doc.migrate();
        assert_eq!(
            crate::protocol::Config::from_profile(&doc).packs(),
            all & !shanjie_core::engine::PACK_ACG,
            "{interaction}: the old defaults turn on, a pack switched off by hand stays off"
        );
        doc.set("engine", "medical_pack", 0);
        doc.migrate();
        assert!(
            !doc.flag("engine", "medical_pack", true),
            "{interaction}: an opt-out after the migration stays"
        );
    }
}

#[test]
fn the_mixing_mode_is_one_choice_and_both_become_raw_key_mixing() {
    let mode = |doc: &Document| {
        (
            doc.flag("input", "mixed_input", false),
            doc.flag("input", "upstream_english", false),
        )
    };
    for interaction in ["windows", "shanjie"] {
        // Raw-key mixing from before upstream English existed (schema 6, v0.8), or a hand-edited newer file.
        for schema in [6, 9] {
            let old = format!(
                "[profile]\nschema={schema}\ninteraction={interaction}\n[input]\nmixed_input=1\n"
            );
            let mut doc = Document::parse(&old).unwrap();
            doc.migrate();
            assert_eq!(mode(&doc), (true, false), "{interaction} schema {schema}");
            doc.migrate();
            assert_eq!(mode(&doc), (true, false), "stays after another migration");
            // A shared preset written that way keeps its single mode too.
            assert_eq!(
                mode(&Document::parse(&import_preset("", &old).unwrap()).unwrap()),
                (true, false)
            );
        }
        let mut upstream = Document::parse(&format!(
            "[profile]\nschema=9\ninteraction={interaction}\n[input]\nupstream_english=1\n"
        ))
        .unwrap();
        upstream.migrate();
        assert_eq!(mode(&upstream), (false, true));
        // Both on (兩者並用, no longer offered) becomes raw-key mixing, which judged first, whatever the schema; it stays so,
        // and a shared preset or a template merge written with both comes in the same way.
        for schema in [6, 9] {
            let old = format!("[profile]\nschema={schema}\ninteraction={interaction}\n[input]\nmixed_input=1\nupstream_english=1\n");
            let mut both = Document::parse(&old).unwrap();
            both.migrate();
            assert_eq!(
                mode(&both),
                (true, false),
                "{interaction} schema {schema} both"
            );
            both.migrate();
            assert_eq!(mode(&both), (true, false), "both stays raw-key mixing");
            assert_eq!(
                mode(&Document::parse(&import_preset("", &old).unwrap()).unwrap()),
                (true, false)
            );
            assert_eq!(
                mode(
                    &Document::parse(&merge_preset(
                        &Document::default(),
                        Document::parse(&old).unwrap()
                    ))
                    .unwrap()
                ),
                (true, false)
            );
        }
        let mut explicit_upstream = Document::parse(&format!("[profile]\nschema=13\ninteraction={interaction}\n[input]\nmixed_input=0\nupstream_english=1\n")).unwrap();
        explicit_upstream.migrate();
        let mut off = Document::parse(&format!(
            "[profile]\nschema=9\ninteraction={interaction}\n[input]\nmixed_input=0\n"
        ))
        .unwrap();
        off.migrate();
        assert_eq!(
            (mode(&explicit_upstream), mode(&off)),
            ((false, true), (false, false))
        );
    }
}

#[test]
fn candidate_layout_preserves_explicit_choices_and_migrates_old_profiles() {
    for value in ["horizontal", "vertical", "sideways"] {
        let stale = format!("[profile]\nschema=9\ninteraction=windows\n[candidates]\nlayout={value}\n[appearance]\nglass_tint=70\n");
        let mut doc = Document::parse(&stale).unwrap();
        doc.migrate();
        assert_eq!(doc.number("appearance", "glass_tint", 0), 70);
        if value != "sideways" {
            assert_eq!(doc.get("candidates", "layout", ""), value);
            assert_eq!(doc.vertical_candidates(), value == "vertical");
            assert_eq!(doc.input_options() & (1 << 27) != 0, value == "vertical");
            for serialized in [
                import_preset(&stale, &stale).unwrap(),
                export_preset(&stale, "layout", "").unwrap(),
            ] {
                assert_eq!(
                    Document::parse(&serialized)
                        .unwrap()
                        .get("candidates", "layout", ""),
                    value
                );
            }
        } else {
            assert_eq!(doc.vertical_candidates(), cfg!(windows));
            let imported = Document::parse(&import_preset(&stale, &stale).unwrap()).unwrap();
            assert_eq!(
                imported.vertical_candidates(),
                cfg!(windows),
                "legacy invalid layout values retain migration compatibility"
            );
        }
    }
    let mut old = Document::parse("[profile]\nschema=9\ninteraction=windows\n").unwrap();
    old.migrate();
    assert_eq!(
        old.vertical_candidates(),
        cfg!(windows),
        "a missing key retains the old Windows vertical appearance"
    );
    assert!(template(true).vertical_candidates());
    assert!(!template(false).vertical_candidates());
}

#[test]
fn migration_keeps_the_new_panel_key_and_explicit_values() {
    // A profile from before the setting: the key is added off, a stale `reading` is still dropped, explicit values stay.
    let mut doc = Document::parse("[profile]\nschema=9\ninteraction=shanjie\n[input]\nlearning=0\nmixed_input=0\nupstream_english=0\ncaps_lock_english=0\n[candidates]\nreading=1\n[shortcuts]\nshift_toggle=0\nforget_candidate=0\n").unwrap();
    doc.migrate();
    assert!(!doc.0["candidates"].contains_key("reading"));
    assert_eq!(
        doc.0["candidates"].get("reading_panel").map(String::as_str),
        Some("0")
    );
    for (section, key) in [
        ("input", "learning"),
        ("input", "upstream_english"),
        ("input", "caps_lock_english"),
        ("shortcuts", "shift_toggle"),
        ("shortcuts", "forget_candidate"),
    ] {
        assert!(!doc.flag(section, key, true), "{key}");
    }
    // Turned on, it survives further migrations and a shared preset.
    doc.set("candidates", "reading_panel", 1);
    doc.migrate();
    assert!(doc.reading_panel());
    let shared = export_preset(&doc.content(), "panel", "").unwrap();
    assert!(Document::parse(&import_preset("", &shared).unwrap())
        .unwrap()
        .reading_panel());
    // Missing keys take the new defaults of the profile's own template.
    let mut empty = Document::parse("[profile]\nschema=9\ninteraction=windows\n").unwrap();
    empty.migrate();
    assert!(
        empty.flag("input", "mixed_input", false)
            && !empty.flag("input", "upstream_english", true)
            && empty.reading_panel()
    );
}

#[test]
fn schema5_punctuation_rows_reach_the_half_width_mask() {
    let mut doc = Document::parse("[profile]\nschema=5\ninteraction=shanjie\n[input]\nshift_punctuation=1\nplain_punctuation=0\nstandalone_tones=1\n").unwrap();
    doc.migrate();
    assert!(!doc.0["input"].contains_key("shift_punctuation"));
    assert!(!doc.0["input"].contains_key("plain_punctuation"));
    assert_eq!(
        doc.half_punct_mask(),
        0x3f << 21,
        "the plain marks that were off are half-width; the Shift ones stay full-width"
    );
    // Existing profiles keep standalone tones and the kept unfinished reading, as before.
    assert_eq!(doc.input_options() & (1 | 1 << 22), 1 | 1 << 22);
}

#[test]
fn migration_preserves_personal_data_and_removes_retired_choices() {
    let mut doc=Document::parse("[profile]\nschema=2\ninteraction=windows\n[engine]\nmodel=1\n[input]\nlearning=1\ndictionary=custom.tsv\nescape_clears=0\n[candidates]\nlayout=grid\ntab_expands=1\n[appearance]\nfont_size=22\n").unwrap();
    doc.migrate();
    doc.set("input", "smart_zhuyin", 1);
    doc.migrate();
    assert!(!doc.0["input"].contains_key("smart_zhuyin"));
    assert!(!doc.0["engine"].contains_key("model"));
    assert_eq!(doc.get("input", "dictionary", ""), "custom.tsv");
    assert!(doc.flag("input", "learning", false));
    assert_eq!(doc.number("appearance", "font_size", 0), 22);
    assert!(!doc.0["candidates"].contains_key("tab_expands"));
    assert!(
        !doc.0["input"].contains_key("escape") && !doc.0["input"].contains_key("escape_clears")
    );
    let preset = Document::parse(&preset(&doc.content(), false).unwrap()).unwrap();
    assert_eq!(preset.get("input", "dictionary", ""), "custom.tsv");
    assert!(preset.flag("input", "learning", false));
    assert_eq!(preset.number("appearance", "font_size", 0), 22);
}
