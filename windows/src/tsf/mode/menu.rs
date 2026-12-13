//! Pure menu specification and profile mutations for the taskbar mode icon right-click menu.

use shanjie_shell::profile::{Document, CHAT_APPS};

/// Non-clickable status and header menu IDs (outside `MenuCmd`, ignored by `MenuCmd::from_id`).
const ID_STATUS_LEARNING_PAUSED: u32 = 201;
const ID_HEADER_LOADED_PACKS: u32 = 202;
const ID_STATUS_CANNOT_SAVE: u32 = 203;
const ID_PACK_BASE: u32 = 210;

/// Closed command-ID mapping for taskbar mode button right-click menu items.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum MenuCmd {
    ModeChinese = 101,
    ModeEnglish = 102,
    WidthHalf = 103,
    WidthFull = 104,
    ToggleDemote = 105,
    TogglePrediction = 106,
    ToggleAbbreviation = 107,
    ToggleRerank = 108,
    ToggleThisAppChat = 109,
    OpenSettings = 110,
}

impl MenuCmd {
    pub const fn id(self) -> u32 {
        self as u32
    }

    pub const fn from_id(id: u32) -> Option<Self> {
        match id {
            101 => Some(Self::ModeChinese),
            102 => Some(Self::ModeEnglish),
            103 => Some(Self::WidthHalf),
            104 => Some(Self::WidthFull),
            105 => Some(Self::ToggleDemote),
            106 => Some(Self::TogglePrediction),
            107 => Some(Self::ToggleAbbreviation),
            108 => Some(Self::ToggleRerank),
            109 => Some(Self::ToggleThisAppChat),
            110 => Some(Self::OpenSettings),
            _ => None,
        }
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
}

/// Fixed display order of the 7 word packs matching Featherkey's Settings UI labels.
pub const PACK_MENU_ORDER: [(&str, bool, &str); 7] = [
    ("acg_pack", true, "動漫與遊戲詞"),
    ("quote_pack", false, "經典台詞"),
    ("it_pack", true, "資訊與 AI 詞"),
    ("beauty_pack", true, "美妝與保養詞"),
    ("meme_pack", true, "迷因與直播用語"),
    ("medical_pack", false, "醫學與藥品詞"),
    ("legal_pack", false, "法律與法規詞"),
];

fn default_prediction(doc: &Document) -> bool {
    doc.get("profile", "interaction", "windows") != "windows"
}

fn abbreviation_supported(doc: &Document) -> bool {
    doc.number("input", "keyboard", 0) < 3 && !doc.zhuyin_only()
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

fn push_feature_items(items: &mut Vec<MenuEntry>, doc: &Document, edit: bool) {
    let demote = doc.flag("engine", "demote", true);
    let prediction = doc.flag("engine", "prediction", default_prediction(doc));
    let abbr_supported = abbreviation_supported(doc);
    let abbr_active = doc.abbreviation();
    let rerank = doc.flag("engine", "rerank", true);

    items.push(item(
        MenuCmd::ToggleDemote.id(),
        "避免敏感詞排在第一名",
        demote,
        false,
        edit,
    ));
    items.push(item(
        MenuCmd::TogglePrediction.id(),
        "即時預測",
        prediction || abbr_active,
        false,
        edit && !abbr_active,
    ));
    items.push(item(
        MenuCmd::ToggleAbbreviation.id(),
        "可省略韻母",
        doc.flag("engine", "abbreviation", false),
        false,
        edit && abbr_supported,
    ));
    items.push(item(
        MenuCmd::ToggleRerank.id(),
        "語意校正",
        rerank,
        false,
        edit && demote,
    ));
}

fn push_pack_items(items: &mut Vec<MenuEntry>, doc: &Document) {
    let any_pack = PACK_MENU_ORDER
        .iter()
        .any(|&(key, default, _)| doc.flag("engine", key, default));
    if !any_pack {
        return;
    }
    items.push(MenuEntry::Separator);
    items.push(item(
        ID_HEADER_LOADED_PACKS,
        "已開啟的詞包",
        false,
        false,
        false,
    ));
    for (idx, &(key, default, name)) in PACK_MENU_ORDER.iter().enumerate() {
        if doc.flag("engine", key, default) {
            items.push(item(ID_PACK_BASE + idx as u32, name, false, false, false));
        }
    }
}

fn push_app_chat_item(items: &mut Vec<MenuEntry>, doc: &Document, inp: &MenuInputs) {
    let Some(app) = inp.app_name.as_deref().filter(|name| !name.is_empty()) else {
        return;
    };
    let ranking = doc.get("engine", "ranking", "auto");
    let (checked, enabled) = match ranking {
        "chat" => (true, false),
        "formal" => (false, false),
        _ => (doc.ranking(Some(app)) == 0, inp.can_edit_profile),
    };
    items.push(MenuEntry::Separator);
    items.push(item(
        MenuCmd::ToggleThisAppChat.id(),
        "這個 App 用聊天設定",
        checked,
        false,
        enabled,
    ));
}

/// Builds the ordered shortcut menu entries from the current profile and runtime inputs.
pub fn build_menu_spec(doc: &Document, inp: &MenuInputs) -> Vec<MenuEntry> {
    let mut items = Vec::with_capacity(24);
    push_learning_pause(&mut items, doc, inp.learning_pause);
    push_mode_items(&mut items, inp);
    push_feature_items(&mut items, doc, inp.can_edit_profile);
    push_pack_items(&mut items, doc);
    push_app_chat_item(&mut items, doc, inp);
    items.push(MenuEntry::Separator);
    items.push(item(
        MenuCmd::OpenSettings.id(),
        "輕羽注音設定…",
        false,
        false,
        inp.can_open_settings,
    ));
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

/// Applies a persistent profile-editing menu command to `doc`.
/// Enforces the same preconditions as `build_menu_spec`; returns `true` iff `doc` was modified.
pub fn apply_profile_cmd(doc: &mut Document, cmd: MenuCmd, app_name: Option<&str>) -> bool {
    match cmd {
        MenuCmd::ToggleDemote => {
            let next = !doc.flag("engine", "demote", true);
            doc.set("engine", "demote", u32::from(next));
            true
        }
        MenuCmd::TogglePrediction => {
            if doc.abbreviation() {
                return false;
            }
            let next = !doc.flag("engine", "prediction", default_prediction(doc));
            doc.set("engine", "prediction", u32::from(next));
            true
        }
        MenuCmd::ToggleAbbreviation => {
            if !abbreviation_supported(doc) {
                return false;
            }
            let next = !doc.flag("engine", "abbreviation", false);
            doc.set("engine", "abbreviation", u32::from(next));
            true
        }
        MenuCmd::ToggleRerank => {
            if !doc.flag("engine", "demote", true) {
                return false;
            }
            let next = !doc.flag("engine", "rerank", true);
            doc.set("engine", "rerank", u32::from(next));
            true
        }
        MenuCmd::ToggleThisAppChat => {
            if doc.get("engine", "ranking", "auto") != "auto" {
                return false;
            }
            let Some(app) = app_name else {
                return false;
            };
            toggle_chat_app(doc, app)
        }
        MenuCmd::ModeChinese
        | MenuCmd::ModeEnglish
        | MenuCmd::WidthHalf
        | MenuCmd::WidthFull
        | MenuCmd::OpenSettings => false,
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
    let cx = if right >= left {
        if x < left {
            left
        } else if x > right {
            right
        } else {
            x
        }
    } else {
        x
    };
    let cy = if bottom >= top {
        if y < top {
            top
        } else if y > bottom {
            bottom
        } else {
            y
        }
    } else {
        y
    };
    (cx, cy)
}

#[cfg(test)]
#[path = "test_menu.rs"]
mod tests;
