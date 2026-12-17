use super::*;
use shanjie_shell::profile::SHUANGPIN_KEYBOARD;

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
        installed_keyboards: 3,
    }
}

/// Finds an item at any depth: `(id, checked, radio, enabled)`.
fn find_item(entries: &[MenuEntry], label: &str) -> Option<(u32, bool, bool, bool)> {
    entries.iter().find_map(|entry| match entry {
        MenuEntry::Item {
            id,
            label: text,
            checked,
            radio,
            enabled,
        } if *text == label => Some((*id, *checked, *radio, *enabled)),
        MenuEntry::Submenu { items, .. } => find_item(items, label),
        _ => None,
    })
}

/// A submenu's enabled state and its items' `(label, checked, enabled)`.
fn submenu(entries: &[MenuEntry], label: &str) -> (bool, Vec<(&'static str, bool, bool)>) {
    entries
        .iter()
        .find_map(|entry| match entry {
            MenuEntry::Submenu {
                label: text,
                enabled,
                items,
            } if *text == label => Some((
                *enabled,
                items
                    .iter()
                    .filter_map(|item| match item {
                        MenuEntry::Item {
                            label,
                            checked,
                            enabled,
                            ..
                        } => Some((*label, *checked, *enabled)),
                        _ => None,
                    })
                    .collect(),
            )),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no submenu {label}"))
}

fn checked(entries: &[MenuEntry], label: &str) -> Vec<&'static str> {
    submenu(entries, label)
        .1
        .into_iter()
        .filter(|item| item.1)
        .map(|item| item.0)
        .collect()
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
fn menu_cmd_ids_round_trip_and_reject_everything_else() {
    let mut commands = vec![
        MenuCmd::ModeChinese,
        MenuCmd::ModeEnglish,
        MenuCmd::WidthHalf,
        MenuCmd::WidthFull,
        MenuCmd::ToggleThisAppChat,
        MenuCmd::OpenSettings,
        MenuCmd::AddWord,
        MenuCmd::CheckUpdate,
        MenuCmd::Symbols,
        MenuCmd::ToggleRootForward,
        MenuCmd::ToggleRootReverse,
    ];
    commands.extend(OUTPUTS.map(|(o, _)| MenuCmd::Output(o)));
    commands.extend((0..KEYBOARD_MENU.len() as u32).map(MenuCmd::Keyboard));
    commands.extend(MIXINGS.map(|(c, _)| MenuCmd::Mixing(c)));
    let mut ids: Vec<u32> = commands.iter().map(|cmd| cmd.id()).collect();
    for cmd in &commands {
        assert_eq!(MenuCmd::from_id(cmd.id()), Some(*cmd));
    }
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), commands.len(), "ids are unique");
    for invalid in [
        0,
        100,
        105,
        108,
        116,
        123,
        137,
        143,
        ID_STATUS_LEARNING_PAUSED,
        ID_STATUS_CANNOT_SAVE,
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
fn default_windows_menu_offers_modes_choices_and_actions() {
    let doc = windows_doc();
    let entries = build_menu_spec(&doc, &base_inputs());
    assert_clean_separators(&entries);
    assert_eq!(find_item(&entries, "中文"), Some((101, true, true, true)));
    assert_eq!(find_item(&entries, "全形"), Some((104, false, true, true)));
    assert_eq!(checked(&entries, "輸出模式"), ["預設"]);
    assert_eq!(checked(&entries, "鍵盤配置"), [KEYBOARD_MENU[0]]);
    assert_eq!(checked(&entries, "中英混打"), ["原鍵混打"]);
    assert_eq!(checked(&entries, "字根提示"), Vec::<&str>::new());
    assert_eq!(
        find_item(&entries, "這個 App 用聊天設定"),
        Some((109, false, false, true))
    );
    assert_eq!(
        find_item(&entries, "符號…"),
        Some((115, false, false, true))
    );
    assert_eq!(
        find_item(&entries, "新增字詞…"),
        Some((111, false, false, true))
    );
    assert_eq!(
        find_item(&entries, "檢查更新…"),
        Some((112, false, false, true))
    );
    assert_eq!(
        find_item(&entries, "輕羽輸入法設定…"),
        Some((110, false, false, true))
    );
    // Engine feature toggles and word packs belong to the settings page now.
    for gone in ["語意校正", "即時預測", "可省略韻母", "已開啟的詞包"] {
        assert_eq!(find_item(&entries, gone), None);
    }
    // Privacy: the executable name never appears in a label.
    assert!(format!("{entries:?}")
        .to_ascii_lowercase()
        .find("notepad")
        .is_none());
}

#[test]
fn choices_follow_the_keyboard_and_installed_profiles() {
    let mut doc = windows_doc();
    let mut inp = base_inputs();
    inp.installed_keyboards = 1;
    let keyboards = submenu(&build_menu_spec(&doc, &inp), "鍵盤配置").1;
    let enabled: Vec<bool> = keyboards.iter().map(|k| k.2).collect();
    assert_eq!(
        enabled,
        [true, true, false, true, true, true, true],
        "Eten needs its TSF profile"
    );

    doc.set("input", "keyboard", 3);
    let pinyin = build_menu_spec(&doc, &base_inputs());
    assert!(
        !submenu(&pinyin, "中英混打").0,
        "Pinyin has no English mixing"
    );
    let outputs = submenu(&pinyin, "輸出模式").1;
    assert_eq!(outputs[1], ("純注音輸出", false, false));

    doc.set("input", "keyboard", SHUANGPIN_KEYBOARD);
    let shuangpin = build_menu_spec(&doc, &base_inputs());
    let (enabled, mixing) = submenu(&shuangpin, "中英混打");
    assert!(enabled);
    assert_eq!(
        mixing,
        [
            ("關閉", false, true),
            ("原鍵混打", false, false),
            ("自動判斷", true, true)
        ]
    );

    doc.set("input", "keyboard", 1);
    doc.set("engine", "abbreviation", 1);
    assert!(!submenu(&build_menu_spec(&doc, &base_inputs()), "中英混打").0);
}

#[test]
fn ranking_modes_lock_the_app_chat_item() {
    let mut doc = windows_doc();
    for (ranking, checked) in [("chat", true), ("formal", false)] {
        doc.set("engine", "ranking", ranking);
        assert_eq!(
            find_item(
                &build_menu_spec(&doc, &base_inputs()),
                "這個 App 用聊天設定"
            ),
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
    discord.app_name = None;
    assert_eq!(
        find_item(&build_menu_spec(&doc, &discord), "這個 App 用聊天設定"),
        None
    );
}

#[test]
fn permission_and_learning_status_gates_preserve_session_controls() {
    let mut doc = windows_doc();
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
    for choice in ["輸出模式", "鍵盤配置", "中英混打", "字根提示"] {
        assert!(
            !submenu(&entries, choice).0,
            "{choice} needs an editable profile"
        );
    }
    assert_eq!(
        find_item(&entries, "這個 App 用聊天設定"),
        Some((109, false, false, false))
    );
    assert_eq!(
        find_item(&entries, "檢查更新…"),
        Some((112, false, false, false))
    );
    assert_eq!(
        find_item(&entries, "輕羽輸入法設定…"),
        Some((110, false, false, false))
    );

    inp.learning_pause = LearningPause::None;
    let unavailable = build_menu_spec(&doc, &inp);
    assert_clean_separators(&unavailable);
    assert_eq!(
        find_item(&unavailable, "選字記憶無法存檔"),
        Some((ID_STATUS_CANNOT_SAVE, false, false, false))
    );

    doc.set("shortcuts", "add_word", 0);
    assert_eq!(
        find_item(&build_menu_spec(&doc, &base_inputs()), "新增字詞…"),
        Some((111, false, false, false)),
        "follows the add-word shortcut switch"
    );
}

#[test]
fn apply_profile_cmd_writes_one_choice_and_refuses_unavailable_ones() {
    let mut doc = windows_doc();
    let apply = |doc: &mut Document, cmd| apply_profile_cmd(doc, cmd, None, 1);
    assert!(apply(&mut doc, MenuCmd::Output(TextOutput::Simplified)));
    assert!(apply(&mut doc, MenuCmd::Output(TextOutput::Zhuyin)));
    assert!(
        doc.flag("input", "zhuyin_only", false) && !doc.flag("input", "simplified_output", true)
    );
    assert!(
        !apply(&mut doc, MenuCmd::Output(TextOutput::Zhuyin)),
        "unchanged"
    );

    assert!(apply(&mut doc, MenuCmd::Mixing(MixingChoice::Upstream)));
    assert!(
        !doc.flag("input", "mixed_input", true) && doc.flag("input", "upstream_english", false)
    );
    assert!(apply(&mut doc, MenuCmd::Mixing(MixingChoice::RawKeys)));
    assert!(
        doc.flag("input", "mixed_input", false) && !doc.flag("input", "upstream_english", true)
    );

    assert!(
        !apply(&mut doc, MenuCmd::Keyboard(2)),
        "Eten is not installed"
    );
    assert_eq!(doc.number("input", "keyboard", 0), 0);
    assert!(apply(&mut doc, MenuCmd::Keyboard(SHUANGPIN_KEYBOARD)));
    assert!(!apply(&mut doc, MenuCmd::Mixing(MixingChoice::RawKeys)));
    assert!(
        !apply(&mut doc, MenuCmd::Output(TextOutput::Zhuyin)),
        "already stored, inactive on Double Pinyin"
    );
    assert!(apply(&mut doc, MenuCmd::Mixing(MixingChoice::Off)));
    assert_eq!(doc.mixing_choice(), MixingChoice::Off);

    assert!(apply(&mut doc, MenuCmd::ToggleRootForward));
    assert!(doc.flag("input", "root_lookup_forward", false));
    assert!(apply(&mut doc, MenuCmd::ToggleRootForward));
    assert!(!doc.flag("input", "root_lookup_forward", true));
    for session in [
        MenuCmd::ModeEnglish,
        MenuCmd::AddWord,
        MenuCmd::CheckUpdate,
        MenuCmd::Symbols,
        MenuCmd::OpenSettings,
    ] {
        assert!(!apply(&mut doc, session));
    }
}

#[test]
fn app_chat_toggle_round_trips_to_the_default_list() {
    let mut doc = windows_doc();
    let cmd = MenuCmd::ToggleThisAppChat;
    assert!(apply_profile_cmd(&mut doc, cmd, Some("Notepad.exe"), 3));
    assert_eq!(doc.ranking(Some("notepad.exe")), 0);
    assert!(apply_profile_cmd(&mut doc, cmd, Some("NOTEPAD.EXE"), 3));
    assert_eq!(doc.ranking(Some("notepad.exe")), 1);
    assert!(
        !doc.0["engine"].contains_key("chat_apps"),
        "default list is removed when restored"
    );
    doc.set("engine", "ranking", "formal");
    assert!(!apply_profile_cmd(&mut doc, cmd, Some("notepad.exe"), 3));
}

#[test]
fn clamp_menu_point_bounds_coordinates_to_work_area() {
    assert_eq!(clamp_menu_point(50, 50, 0, 0, 100, 100), (50, 50));
    assert_eq!(clamp_menu_point(-20, 200, 0, 0, 100, 100), (0, 100));
    assert_eq!(clamp_menu_point(500, -10, 10, 20, 100, 80), (100, 20));
}
