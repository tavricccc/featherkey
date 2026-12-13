use super::*;

fn windows_doc() -> Document {
    let mut doc = Document::parse(include_str!("../../../../profiles/windows.ini")).unwrap();
    doc.migrate();
    doc
}

fn base_inputs() -> MenuInputs {
    MenuInputs {
        chinese: true,
        full_width: false,
        app_name: Some("notepad.exe".into()),
        learning_pause: LearningPause::None,
        learning_unavailable: false,
        can_edit_profile: true,
        can_open_settings: true,
    }
}

fn find_item(entries: &[MenuEntry], label: &str) -> Option<(u32, bool, bool, bool)> {
    entries.iter().find_map(|entry| match entry {
        MenuEntry::Item {
            id,
            label: text,
            checked,
            radio,
            enabled,
        } if *text == label => Some((*id, *checked, *radio, *enabled)),
        _ => None,
    })
}

fn assert_clean_separators(entries: &[MenuEntry]) {
    assert!(!matches!(entries.first(), Some(MenuEntry::Separator)));
    assert!(!matches!(entries.last(), Some(MenuEntry::Separator)));
    for pair in entries.windows(2) {
        assert!(
            !matches!(pair, [MenuEntry::Separator, MenuEntry::Separator]),
            "consecutive separators in {entries:?}"
        );
    }
}

#[test]
fn menu_cmd_from_id_accepts_only_closed_command_set() {
    let valid = [
        (101, MenuCmd::ModeChinese),
        (102, MenuCmd::ModeEnglish),
        (103, MenuCmd::WidthHalf),
        (104, MenuCmd::WidthFull),
        (105, MenuCmd::ToggleDemote),
        (106, MenuCmd::TogglePrediction),
        (107, MenuCmd::ToggleAbbreviation),
        (108, MenuCmd::ToggleRerank),
        (109, MenuCmd::ToggleThisAppChat),
        (110, MenuCmd::OpenSettings),
    ];
    for (id, cmd) in valid {
        assert_eq!(cmd.id(), id);
        assert_eq!(MenuCmd::from_id(id), Some(cmd));
    }
    for invalid in [
        0,
        1,
        100,
        111,
        ID_STATUS_LEARNING_PAUSED,
        ID_HEADER_LOADED_PACKS,
        ID_STATUS_CANNOT_SAVE,
        ID_PACK_BASE,
        ID_PACK_BASE + 6,
        u32::MAX,
    ] {
        assert_eq!(
            MenuCmd::from_id(invalid),
            None,
            "id {invalid} must be rejected"
        );
    }
}

#[test]
fn default_windows_menu_reflects_modes_features_packs_and_app_ranking() {
    let doc = windows_doc();
    let entries = build_menu_spec(&doc, &base_inputs());
    assert_clean_separators(&entries);
    assert_eq!(find_item(&entries, "中文"), Some((101, true, true, true)));
    assert_eq!(find_item(&entries, "英文"), Some((102, false, true, true)));
    assert_eq!(find_item(&entries, "半形"), Some((103, true, true, true)));
    assert_eq!(find_item(&entries, "全形"), Some((104, false, true, true)));
    assert_eq!(
        find_item(&entries, "避免敏感詞排在第一名"),
        Some((105, true, false, true))
    );
    assert_eq!(
        find_item(&entries, "即時預測"),
        Some((106, false, false, true))
    );
    assert_eq!(
        find_item(&entries, "可省略韻母"),
        Some((107, false, false, true))
    );
    assert_eq!(
        find_item(&entries, "語意校正"),
        Some((108, true, false, true))
    );
    assert_eq!(
        find_item(&entries, "已開啟的詞包"),
        Some((ID_HEADER_LOADED_PACKS, false, false, false))
    );
    for enabled_pack in [
        "動漫與遊戲詞",
        "資訊與 AI 詞",
        "美妝與保養詞",
        "迷因與直播用語",
    ] {
        assert!(matches!(
            find_item(&entries, enabled_pack),
            Some((_, false, false, false))
        ));
    }
    for disabled_pack in ["經典台詞", "醫學與藥品詞", "法律與法規詞"] {
        assert_eq!(find_item(&entries, disabled_pack), None);
    }
    assert_eq!(
        find_item(&entries, "這個 App 用聊天設定"),
        Some((109, false, false, true))
    );
    assert_eq!(
        find_item(&entries, "輕羽注音設定…"),
        Some((110, false, false, true))
    );
    // Privacy: executable name never appears in any menu label.
    for entry in &entries {
        if let MenuEntry::Item { label, .. } = entry {
            assert!(!label.to_ascii_lowercase().contains("notepad"));
        }
    }
}

#[test]
fn disabling_all_packs_hides_pack_header_without_duplicate_separators() {
    let mut doc = windows_doc();
    for (key, _, _) in PACK_MENU_ORDER {
        doc.set("engine", key, 0);
    }
    for app_name in [Some("notepad.exe".to_owned()), None] {
        let mut inp = base_inputs();
        inp.app_name = app_name;
        let entries = build_menu_spec(&doc, &inp);
        assert_clean_separators(&entries);
        assert_eq!(find_item(&entries, "已開啟的詞包"), None);
        for (_, _, name) in PACK_MENU_ORDER {
            assert_eq!(find_item(&entries, name), None);
        }
    }
}

#[test]
fn feature_dependencies_and_ranking_modes_grey_items_accurately() {
    let mut doc = windows_doc();
    doc.set("engine", "demote", 0);
    doc.set("engine", "abbreviation", 1);
    let entries = build_menu_spec(&doc, &base_inputs());
    assert_eq!(
        find_item(&entries, "語意校正"),
        Some((108, true, false, false))
    );
    assert_eq!(
        find_item(&entries, "即時預測"),
        Some((106, true, false, false))
    );
    assert_eq!(
        find_item(&entries, "可省略韻母"),
        Some((107, true, false, true))
    );

    doc.set("input", "keyboard", 3);
    let pinyin_entries = build_menu_spec(&doc, &base_inputs());
    assert_eq!(
        find_item(&pinyin_entries, "可省略韻母"),
        Some((107, true, false, false))
    );
    assert_eq!(
        find_item(&pinyin_entries, "即時預測"),
        Some((106, false, false, true))
    );

    for (ranking, checked) in [("chat", true), ("formal", false)] {
        doc.set("engine", "ranking", ranking);
        let entries = build_menu_spec(&doc, &base_inputs());
        assert_eq!(
            find_item(&entries, "這個 App 用聊天設定"),
            Some((109, checked, false, false))
        );
    }

    doc.set("engine", "ranking", "auto");
    let mut discord = base_inputs();
    discord.app_name = Some("Discord.exe".into());
    assert_eq!(
        find_item(&build_menu_spec(&doc, &discord), "這個 App 用聊天設定"),
        Some((109, true, false, true))
    );
}

#[test]
fn permission_and_learning_status_gates_preserve_session_controls() {
    let doc = windows_doc();
    let mut inp = base_inputs();
    inp.can_edit_profile = false;
    inp.can_open_settings = false;
    inp.learning_pause = LearningPause::SecureInput;
    inp.learning_unavailable = true;
    let entries = build_menu_spec(&doc, &inp);
    assert_clean_separators(&entries);
    assert_eq!(
        find_item(&entries, "學習已暫停（安全輸入）"),
        Some((ID_STATUS_LEARNING_PAUSED, false, false, false))
    );
    assert_eq!(
        find_item(&entries, "選字記憶無法存檔"),
        None,
        "hidden while paused"
    );
    assert_eq!(find_item(&entries, "中文"), Some((101, true, true, true)));
    assert_eq!(find_item(&entries, "全形"), Some((104, false, true, true)));
    assert_eq!(
        find_item(&entries, "語意校正"),
        Some((108, true, false, false))
    );
    assert_eq!(
        find_item(&entries, "這個 App 用聊天設定"),
        Some((109, false, false, false))
    );
    assert_eq!(
        find_item(&entries, "輕羽注音設定…"),
        Some((110, false, false, false))
    );

    inp.learning_pause = LearningPause::None;
    let unavail = build_menu_spec(&doc, &inp);
    assert_clean_separators(&unavail);
    assert_eq!(
        find_item(&unavail, "選字記憶無法存檔"),
        Some((ID_STATUS_CANNOT_SAVE, false, false, false))
    );
}

#[test]
fn apply_profile_cmd_enforces_guards_and_toggles_chat_apps() {
    let mut doc = windows_doc();
    assert!(apply_profile_cmd(&mut doc, MenuCmd::ToggleRerank, None));
    assert!(!doc.flag("engine", "rerank", true));
    assert!(apply_profile_cmd(&mut doc, MenuCmd::ToggleDemote, None));
    assert!(!doc.flag("engine", "demote", true));
    assert!(
        !apply_profile_cmd(&mut doc, MenuCmd::ToggleRerank, None),
        "rerank blocked while demote is off"
    );

    assert!(apply_profile_cmd(
        &mut doc,
        MenuCmd::ToggleAbbreviation,
        None
    ));
    assert!(
        !apply_profile_cmd(&mut doc, MenuCmd::TogglePrediction, None),
        "prediction locked while abbreviation is on"
    );

    assert!(apply_profile_cmd(
        &mut doc,
        MenuCmd::ToggleThisAppChat,
        Some("Notepad.exe")
    ));
    assert_eq!(doc.ranking(Some("notepad.exe")), 0);
    assert!(apply_profile_cmd(
        &mut doc,
        MenuCmd::ToggleThisAppChat,
        Some("NOTEPAD.EXE")
    ));
    assert_eq!(doc.ranking(Some("notepad.exe")), 1);
    assert!(
        !doc.0["engine"].contains_key("chat_apps"),
        "default list is removed when restored"
    );

    doc.set("engine", "ranking", "formal");
    assert!(!apply_profile_cmd(
        &mut doc,
        MenuCmd::ToggleThisAppChat,
        Some("notepad.exe")
    ));
}

#[test]
fn clamp_menu_point_bounds_coordinates_to_work_area() {
    assert_eq!(clamp_menu_point(50, 50, 0, 0, 100, 100), (50, 50));
    assert_eq!(clamp_menu_point(-20, 200, 0, 0, 100, 100), (0, 100));
    assert_eq!(clamp_menu_point(500, -10, 10, 20, 100, 80), (100, 20));
}
