//! Pure menu specification and profile mutations for the taskbar mode icon right-click menu.

use shanjie_shell::profile::{Document, MixingChoice, TextOutput, CHAT_APPS};

/// Non-clickable status menu IDs (outside `MenuCmd`, ignored by `MenuCmd::from_id`).
const ID_STATUS_LEARNING_PAUSED: u32 = 201;
const ID_STATUS_CANNOT_SAVE: u32 = 203;
const ID_OUTPUT_BASE: u32 = 120;
const ID_KEYBOARD_BASE: u32 = 130;
const ID_MIXING_BASE: u32 = 140;

/// `[input] keyboard` values in the settings page's order, with its labels.
pub const KEYBOARD_MENU: [&str; 7] = [
    "跟隨已安裝的 Windows 配置",
    "標準注音",
    "倚天注音",
    "漢語拼音",
    "臺灣拼音（通用拼音）",
    "雙拼",
    "漢語拼音（無聲調連打）",
];
const OUTPUTS: [(TextOutput, &str); 3] = [
    (TextOutput::Default, "預設"),
    (TextOutput::Zhuyin, "純注音輸出"),
    (TextOutput::Simplified, "簡體中文輸出"),
];
const MIXINGS: [(MixingChoice, &str); 3] = [
    (MixingChoice::Off, "關閉"),
    (MixingChoice::RawKeys, "原鍵混打"),
    (MixingChoice::Upstream, "自動判斷"),
];

/// Closed command set of the taskbar mode button right-click menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuCmd {
    ModeChinese,
    ModeEnglish,
    WidthHalf,
    WidthFull,
    ToggleThisAppChat,
    OpenSettings,
    AddWord,
    CheckUpdate,
    Symbols,
    ToggleRootForward,
    ToggleRootReverse,
    Output(TextOutput),
    Keyboard(u32),
    Mixing(MixingChoice),
}

impl MenuCmd {
    pub fn id(self) -> u32 {
        match self {
            Self::ModeChinese => 101,
            Self::ModeEnglish => 102,
            Self::WidthHalf => 103,
            Self::WidthFull => 104,
            Self::ToggleThisAppChat => 109,
            Self::OpenSettings => 110,
            Self::AddWord => 111,
            Self::CheckUpdate => 112,
            Self::Symbols => 115,
            Self::ToggleRootForward => 113,
            Self::ToggleRootReverse => 114,
            Self::Output(output) => {
                ID_OUTPUT_BASE + OUTPUTS.iter().position(|(o, _)| *o == output).unwrap_or(0) as u32
            }
            Self::Keyboard(keyboard) => ID_KEYBOARD_BASE + keyboard,
            Self::Mixing(choice) => {
                ID_MIXING_BASE + MIXINGS.iter().position(|(c, _)| *c == choice).unwrap_or(0) as u32
            }
        }
    }

    pub fn from_id(id: u32) -> Option<Self> {
        Some(match id {
            101 => Self::ModeChinese,
            102 => Self::ModeEnglish,
            103 => Self::WidthHalf,
            104 => Self::WidthFull,
            109 => Self::ToggleThisAppChat,
            110 => Self::OpenSettings,
            111 => Self::AddWord,
            112 => Self::CheckUpdate,
            115 => Self::Symbols,
            113 => Self::ToggleRootForward,
            114 => Self::ToggleRootReverse,
            _ if (ID_OUTPUT_BASE..ID_OUTPUT_BASE + 3).contains(&id) => {
                Self::Output(OUTPUTS[(id - ID_OUTPUT_BASE) as usize].0)
            }
            _ if (ID_KEYBOARD_BASE..ID_KEYBOARD_BASE + KEYBOARD_MENU.len() as u32)
                .contains(&id) =>
            {
                Self::Keyboard(id - ID_KEYBOARD_BASE)
            }
            _ if (ID_MIXING_BASE..ID_MIXING_BASE + 3).contains(&id) => {
                Self::Mixing(MIXINGS[(id - ID_MIXING_BASE) as usize].0)
            }
            _ => return None,
        })
    }

    /// Whether the command edits the saved profile (refused for a remote or elevated profile).
    pub fn edits_profile(self) -> bool {
        matches!(
            self,
            Self::ToggleThisAppChat
                | Self::ToggleRootForward
                | Self::ToggleRootReverse
                | Self::Output(_)
                | Self::Keyboard(_)
                | Self::Mixing(_)
        )
    }
}

/// Static learning-pause reason (never embeds app name or file path).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LearningPause {
    None,
    SecureInput,
    ThisApp,
}

/// Snapshot of runtime state used to construct the right-click shortcut menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuInputs {
    pub chinese: bool,
    pub full_width: bool,
    pub app_name: Option<String>,
    pub learning_pause: LearningPause,
    pub learning_unavailable: bool,
    pub can_edit_profile: bool,
    pub can_open_settings: bool,
    /// `installation::available()`: bit 0 Standard, bit 1 Eten.
    pub installed_keyboards: u32,
}

/// One entry in the taskbar mode icon shortcut menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MenuEntry {
    Separator,
    Item {
        id: u32,
        label: &'static str,
        checked: bool,
        radio: bool,
        enabled: bool,
    },
    Submenu {
        label: &'static str,
        enabled: bool,
        items: Vec<MenuEntry>,
    },
}

fn item(id: u32, label: &'static str, checked: bool, radio: bool, enabled: bool) -> MenuEntry {
    MenuEntry::Item {
        id,
        label,
        checked,
        radio,
        enabled,
    }
}

fn push_learning_pause(items: &mut Vec<MenuEntry>, doc: &Document, pause: LearningPause) {
    if !doc.flag("input", "learning", true) {
        return;
    }
    let label = match pause {
        LearningPause::None => return,
        LearningPause::SecureInput => "學習已暫停（安全輸入）",
        LearningPause::ThisApp => "學習已暫停（此 App）",
    };
    items.push(item(ID_STATUS_LEARNING_PAUSED, label, false, false, false));
    items.push(MenuEntry::Separator);
}

fn push_mode_items(items: &mut Vec<MenuEntry>, inp: &MenuInputs) {
    items.push(item(
        MenuCmd::ModeChinese.id(),
        "中文",
        inp.chinese,
        true,
        true,
    ));
    items.push(item(
        MenuCmd::ModeEnglish.id(),
        "英文",
        !inp.chinese,
        true,
        true,
    ));
    items.push(MenuEntry::Separator);
    items.push(item(
        MenuCmd::WidthHalf.id(),
        "半形",
        !inp.full_width,
        true,
        true,
    ));
    items.push(item(
        MenuCmd::WidthFull.id(),
        "全形",
        inp.full_width,
        true,
        true,
    ));
    items.push(MenuEntry::Separator);
}

/// A keyboard the settings page would accept: Standard and Eten need their TSF profile installed.
fn keyboard_installed(keyboard: u32, installed: u32) -> bool {
    crate::installation::keyboard(keyboard, installed) == keyboard
}

fn push_choice_submenus(items: &mut Vec<MenuEntry>, doc: &Document, inp: &MenuInputs) {
    let edit = inp.can_edit_profile;
    let output = doc.text_output();
    items.push(MenuEntry::Submenu {
        label: "輸出模式",
        enabled: edit,
        items: OUTPUTS
            .iter()
            .map(|&(o, label)| {
                item(
                    MenuCmd::Output(o).id(),
                    label,
                    o == output,
                    true,
                    doc.text_output_available(o),
                )
            })
            .collect(),
    });
    let keyboard = doc.number("input", "keyboard", 0);
    items.push(MenuEntry::Submenu {
        label: "鍵盤配置",
        enabled: edit,
        items: (0..KEYBOARD_MENU.len() as u32)
            .map(|k| {
                let label = KEYBOARD_MENU[k as usize];
                item(
                    MenuCmd::Keyboard(k).id(),
                    label,
                    k == keyboard,
                    true,
                    keyboard_installed(k, inp.installed_keyboards),
                )
            })
            .collect(),
    });
    let mixing = doc.mixing_choice();
    let mixing_enabled = doc.mixing_choice_available(MixingChoice::Off);
    items.push(MenuEntry::Submenu {
        label: "中英混打",
        enabled: edit && mixing_enabled,
        items: MIXINGS
            .iter()
            .map(|&(c, label)| {
                item(
                    MenuCmd::Mixing(c).id(),
                    label,
                    c == mixing,
                    true,
                    doc.mixing_choice_available(c),
                )
            })
            .collect(),
    });
    items.push(MenuEntry::Submenu {
        label: "字根提示",
        enabled: edit,
        items: vec![
            item(
                MenuCmd::ToggleRootForward.id(),
                "輸入字根時提示漢字",
                doc.flag("input", "root_lookup_forward", false),
                false,
                true,
            ),
            item(
                MenuCmd::ToggleRootReverse.id(),
                "送出後顯示字根",
                doc.flag("input", "root_lookup_reverse", false),
                false,
                true,
            ),
        ],
    });
}

fn push_app_chat_item(items: &mut Vec<MenuEntry>, doc: &Document, inp: &MenuInputs) {
    let Some(app) = inp.app_name.as_deref().filter(|name| !name.is_empty()) else {
        return;
    };
    let (checked, enabled) = match doc.get("engine", "ranking", "auto") {
        "chat" => (true, false),
        "formal" => (false, false),
        _ => (doc.ranking(Some(app)) == 0, inp.can_edit_profile),
    };
    items.push(item(
        MenuCmd::ToggleThisAppChat.id(),
        "這個 App 用聊天設定",
        checked,
        false,
        enabled,
    ));
}

fn push_actions(items: &mut Vec<MenuEntry>, doc: &Document, inp: &MenuInputs) {
    items.push(MenuEntry::Separator);
    items.push(item(MenuCmd::Symbols.id(), "符號…", false, false, true));
    items.push(item(
        MenuCmd::AddWord.id(),
        "新增字詞…",
        false,
        false,
        doc.flag("shortcuts", "add_word", true),
    ));
    items.push(item(
        MenuCmd::CheckUpdate.id(),
        "檢查更新…",
        false,
        false,
        inp.can_open_settings,
    ));
    items.push(item(
        MenuCmd::OpenSettings.id(),
        "輕羽輸入法設定…",
        false,
        false,
        inp.can_open_settings,
    ));
}

/// Builds the ordered shortcut menu entries from the current profile and runtime inputs.
pub fn build_menu_spec(doc: &Document, inp: &MenuInputs) -> Vec<MenuEntry> {
    let mut items = Vec::with_capacity(20);
    push_learning_pause(&mut items, doc, inp.learning_pause);
    push_mode_items(&mut items, inp);
    push_choice_submenus(&mut items, doc, inp);
    push_app_chat_item(&mut items, doc, inp);
    push_actions(&mut items, doc, inp);
    if inp.learning_unavailable
        && doc.flag("input", "learning", true)
        && inp.learning_pause == LearningPause::None
    {
        items.push(MenuEntry::Separator);
        items.push(item(
            ID_STATUS_CANNOT_SAVE,
            "選字記憶無法存檔",
            false,
            false,
            false,
        ));
    }
    items
}

/// Toggles `app` in `[engine] chat_apps`, returning `true` when the document changed.
pub fn toggle_chat_app(doc: &mut Document, app: &str) -> bool {
    let trimmed = app.trim();
    if trimmed.is_empty()
        || trimmed
            .chars()
            .any(|c| matches!(c, ';' | ',' | ' ' | '\n' | '\r' | '\t'))
    {
        return false;
    }
    let mut apps: Vec<String> = Vec::new();
    for entry in doc
        .get("engine", "chat_apps", CHAT_APPS)
        .split([';', ',', ' ', '\n', '\r', '\t'])
        .filter(|s| !s.is_empty())
    {
        let lowered = entry.to_ascii_lowercase();
        if !apps.iter().any(|existing| existing == &lowered) {
            apps.push(lowered);
        }
    }
    let target = trimmed.to_ascii_lowercase();
    if let Some(pos) = apps.iter().position(|existing| existing == &target) {
        apps.remove(pos);
    } else {
        apps.push(target);
    }
    let joined = apps.join(";");
    if joined == CHAT_APPS {
        doc.remove("engine", "chat_apps");
    } else {
        doc.set("engine", "chat_apps", joined);
    }
    true
}

fn toggle(doc: &mut Document, section: &str, key: &str) -> bool {
    let next = !doc.flag(section, key, false);
    doc.set(section, key, u32::from(next));
    true
}

/// Applies a persistent profile-editing menu command to `doc`.
/// Enforces the same preconditions as `build_menu_spec`; returns `true` iff `doc` was modified.
pub fn apply_profile_cmd(
    doc: &mut Document,
    cmd: MenuCmd,
    app_name: Option<&str>,
    installed: u32,
) -> bool {
    match cmd {
        MenuCmd::ToggleThisAppChat => {
            if doc.get("engine", "ranking", "auto") != "auto" {
                return false;
            }
            app_name.is_some_and(|app| toggle_chat_app(doc, app))
        }
        MenuCmd::ToggleRootForward => toggle(doc, "input", "root_lookup_forward"),
        MenuCmd::ToggleRootReverse => toggle(doc, "input", "root_lookup_reverse"),
        MenuCmd::Output(output) => {
            if !doc.text_output_available(output) || doc.text_output() == output {
                return false;
            }
            doc.set_text_output(output);
            true
        }
        MenuCmd::Keyboard(keyboard) => {
            if !keyboard_installed(keyboard, installed)
                || doc.number("input", "keyboard", 0) == keyboard
            {
                return false;
            }
            doc.set("input", "keyboard", keyboard);
            true
        }
        MenuCmd::Mixing(choice) => {
            if !doc.mixing_choice_available(choice) || doc.mixing_choice() == choice {
                return false;
            }
            doc.set_mixing_choice(choice);
            true
        }
        MenuCmd::ModeChinese
        | MenuCmd::ModeEnglish
        | MenuCmd::WidthHalf
        | MenuCmd::WidthFull
        | MenuCmd::OpenSettings
        | MenuCmd::AddWord
        | MenuCmd::CheckUpdate
        | MenuCmd::Symbols => false,
    }
}

/// Clamps a screen popup anchor point into the target monitor's work area (`rcWork`).
pub const fn clamp_menu_point(
    x: i32,
    y: i32,
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
) -> (i32, i32) {
    let cx = if right < left || x >= left && x <= right {
        x
    } else if x < left {
        left
    } else {
        right
    };
    let cy = if bottom < top || y >= top && y <= bottom {
        y
    } else if y < top {
        top
    } else {
        bottom
    };
    (cx, cy)
}

#[cfg(test)]
#[path = "test_menu.rs"]
mod tests;
