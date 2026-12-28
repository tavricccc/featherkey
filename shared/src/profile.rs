use std::collections::BTreeMap;

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
pub const SCHEMA: u32 = 13;

/// The model bundle the package ships: always upstream's current released set, whatever it is called.
pub const BUILTIN: &str = "builtin";
/// `[engine] rerank_level`, in the order of the core's level codes.
pub const RERANK_LEVELS: [&str; 3] = ["conservative", "standard", "aggressive"];
/// `[engine] fuzzy_*`, in the order of shanjie_engine_set_fuzzy's bits.
pub const FUZZY_KEYS: [&str; 6] = ["fuzzy_en_eng", "fuzzy_zh_z", "fuzzy_ch_c", "fuzzy_sh_s", "fuzzy_adjacent", "fuzzy_one_sym"];
/// Chat programs for `[engine] ranking=auto` (upstream Shell.chatApps, by Windows executable name); `[engine] chat_apps`
/// replaces the list.
pub const CHAT_APPS: &str = "discord.exe;line.exe;slack.exe;telegram.exe;whatsapp.exe;whatsapp.root.exe;messenger.exe";
/// Settings that change how the core is built: a change to any of them opens a new engine.
pub const REBUILD: [(&str, &str); 35] = [
    ("engine", "ranking"), ("engine", "chat_apps"),
    ("engine", "model_id"), ("engine", "model_revision"),
    ("engine", "acg_pack"), ("engine", "it_pack"), ("engine", "beauty_pack"), ("engine", "meme_pack"),
    ("engine", "quote_pack"), ("engine", "medical_pack"), ("engine", "legal_pack"), ("engine", "astro_pack"), ("engine", "acgmeme_pack"),
    ("engine", "rerank"), ("engine", "rerank_level"),
    ("engine", FUZZY_KEYS[0]), ("engine", FUZZY_KEYS[1]), ("engine", FUZZY_KEYS[2]),
    ("engine", FUZZY_KEYS[3]), ("engine", FUZZY_KEYS[4]), ("engine", FUZZY_KEYS[5]),
    ("engine", "tone3_sandhi"), ("engine", "abbreviation"),
    ("input", "english_key_order"),
    // The key scheme is set when the engine opens.
    ("profile", "interaction"),
    ("input", "learning"), ("input", "dictionary"), ("input", "english_writings"), ("input", "context"),
    ("input", "mixed_input"), ("input", "upstream_english"), ("input", "english_overwrite"),
    ("input", "english_reversal_guard"), ("input", "space_inputs_zhuyin"), ("input", "zhuyin_only"),
];

mod migrate;
#[cfg(test)]
use migrate::REMOVED_KEYS;
mod modes;
pub use modes::{MixingChoice, TextOutput};

#[derive(Clone, Default)]
pub struct Document(pub BTreeMap<String, BTreeMap<String, String>>);
impl Document {
    pub fn model_id(&self) -> String { self.get("engine", "model_id", BUILTIN).to_owned() }
    /// shanjie_engine_set_profile: 0 chat, 1 formal. `auto` (upstream profile-choice section 2.2): the chat profile in a
    /// chat program, formal elsewhere and when the program is unknown.
    pub fn ranking(&self, app: Option<&str>) -> u32 {
        match self.get("engine", "ranking", "auto") {
            "chat" => 0,
            "formal" => 1,
            _ => {
                let chat = app.filter(|a| !a.is_empty()).is_some_and(|app| {
                    self.get("engine", "chat_apps", CHAT_APPS).split([';', ',', ' ', '\n']).any(|name| name.eq_ignore_ascii_case(app))
                });
                (!chat) as u32
            }
        }
    }
    pub fn abbreviation(&self) -> bool {
        !self.zhuyin_only() && self.flag("engine", "abbreviation", false)
    }
    pub fn zhuyin_only(&self) -> bool {
        self.flag("input", "zhuyin_only", false)
    }
    /// Whether the reading panel shows. Raw-key mixing keeps keys in the composition and its Zhuyin hint in the panel, so it
    /// forces the panel on at read time; the stored `[candidates] reading_panel` is left alone for when the mode is off.
    pub fn reading_panel(&self) -> bool {
        self.raw_key_mixing() || self.flag("candidates", "reading_panel", false)
    }
    pub fn fuzzy(&self) -> u32 {
        FUZZY_KEYS.iter().enumerate().fold(0, |flags, (bit, key)| flags | (self.flag("engine", key, false) as u32) << bit)
    }
    pub fn parse(text: &str) -> Result<Self> {
        let mut out = Self::default();
        let mut section = String::new();
        for line in text.trim_start_matches('\u{feff}').lines().map(str::trim) {
            if line.is_empty() || line.starts_with([';', '#']) {
                continue;
            }
            if line.starts_with('[') && line.ends_with(']') {
                section = line[1..line.len() - 1].to_lowercase();
                continue;
            }
            let (key, value) = line
                .split_once('=')
                .ok_or("設定檔格式有誤，請確認 [分類] 與 key=value。")?;
            if section.is_empty() || key.trim().is_empty() {
                return Err("設定必須放在分類之下。".into());
            }
            out.set(&section, key.trim(), value.trim());
        }
        Ok(out)
    }
    pub fn get<'a>(&'a self, section: &str, key: &str, default: &'a str) -> &'a str {
        self.0
            .get(section)
            .and_then(|s| s.get(key))
            .map(String::as_str)
            .unwrap_or(default)
    }
    pub fn flag(&self, s: &str, k: &str, default: bool) -> bool {
        self.get(s, k, if default { "1" } else { "0" }) == "1"
    }
    pub fn number(&self, s: &str, k: &str, default: u32) -> u32 {
        self.0
            .get(s)
            .and_then(|s| s.get(k))
            .map(|v| v.parse().unwrap_or(default))
            .unwrap_or(default)
    }
    pub fn set(&mut self, s: &str, k: &str, value: impl ToString) {
        self.0
            .entry(s.to_lowercase())
            .or_default()
            .insert(k.to_lowercase(), value.to_string());
    }
    pub fn remove(&mut self, s: &str, k: &str) {
        if let Some(section) = self.0.get_mut(s) {
            section.remove(k);
        }
    }
    pub fn content(&self) -> String {
        let mut out = String::new();
        for (s, fields) in &self.0 {
            out += &format!("[{s}]\r\n");
            for (k, v) in fields {
                out += &format!("{k}={v}\r\n");
            }
            out += "\r\n";
        }
        out
    }
}
/// The `set_half_punct` bit of a symbol key, Shift (`shift`) or plain (upstream's HALF_PUNCT_SHIFT and HALF_PUNCT_PLAIN).
pub(crate) fn half_punct_bit(ch: char, shift: bool) -> u32 {
    let keys: &[char] = if shift { &['`', '1', '2', '3', '4', '5', '6', '7', '8', '9', '0', '-', '=', '[', ']', '\\', ';', '\'', ',', '.', '/'] }
        else { &['`', '=', '[', ']', '\\', '\''] };
    keys.iter().position(|&k| k == ch).map_or(0, |i| 1 << (i + if shift { 0 } else { 21 }))
}
/// The 27 symbol keys of upstream's `set_half_punct`.
pub const HALF_PUNCT_ALL_MASK: u32 = (1 << 27) - 1;
pub const HALF_PUNCT_DEFAULT_MASK: u32 = 0x0060_99FF;
impl Document {
    pub fn half_punct_mask(&self) -> u32 {
        if !self.flag("punctuation", "half_punct", false) {
            return 0;
        }
        let mask = self.number("punctuation", "half_punct_mask", HALF_PUNCT_DEFAULT_MASK);
        if mask <= HALF_PUNCT_ALL_MASK { mask } else { HALF_PUNCT_DEFAULT_MASK }
    }
    pub fn windows_chinese_punct(&self) -> bool {
        self.get("profile", "interaction", "windows") != "shanjie"
            && matches!(self.get("punctuation", "windows_style", "windows"), "apple" | "mcbopomofo")
    }
    pub fn windows_full_punct_mask(&self) -> u32 {
        if self.get("profile", "interaction", "windows") != "windows"
            || self.windows_chinese_punct()
            || !self.flag("punctuation", "windows_custom_punct", false)
        {
            return 0;
        }
        let mask = self.number("punctuation", "windows_full_punct_mask", 0);
        if mask <= HALF_PUNCT_ALL_MASK { mask } else { 0 }
    }
    fn mcbopomofo_punctuation(&self) -> bool {
        if self.windows_chinese_punct() {
            self.get("punctuation", "windows_style", "windows") == "mcbopomofo"
        } else {
            self.get("punctuation", "style", "apple") == "mcbopomofo"
        }
    }
    /// Core option bits (the core's WINDOWS_INPUT_OPTIONS), with the shell's bits 26 (McBopomofo punctuation) and
    /// 27 (vertical window), which the engine turns into upstream's own settings.
    pub fn input_options(&self) -> u32 {
        let mut flags = self.flag("input", "standalone_tones", false) as u32;
        flags |= (self.windows_chinese_punct() as u32) << 1;
        flags |= (!self.flag("input", "space_inputs_zhuyin", true) as u32) << 20;
        let windows = self.get("profile", "interaction", "windows") != "shanjie";
        flags |= (self.flag("candidates", "enter_to_cursor", windows) as u32) << 21;
        flags |= (self.flag("input", "punctuation_keeps_reading", false) as u32) << 22;
        flags |= (self.zhuyin_only() as u32) << 25;
        flags |= (self.mcbopomofo_punctuation() as u32) << 26;
        flags |= (self.vertical_candidates() as u32) << 27;
        flags |= (self.flag("punctuation", "symbols_in_composition", false) as u32) << 28;
        flags |= (self.flag("candidates", "reading_item", false) as u32) << 29;
        // The Windows interaction sends the leading words at the composition limit, as Microsoft Bopomofo.
        flags |= (windows as u32) << 30;
        flags
    }
    pub fn vertical_candidates(&self) -> bool {
        self.get("candidates", "layout", if cfg!(windows) { "vertical" } else { "horizontal" }) == "vertical"
    }
}
pub fn dictionary_content(text: &str) -> Result<String> {
    let mut content = String::new();
    // WinUI TextBox returns CR; accept it alongside LF and Windows CRLF.
    for line in text
        .split(['\r', '\n'])
        .map(str::trim)
        .filter(|l| !l.is_empty())
    {
        let f: Vec<_> = line.split_whitespace().collect();
        if !(2..=3).contains(&f.len())
            || f[0].split('-').count() != f[1].chars().count()
            || !f[0].split('-').all(|s| {
                !s.is_empty()
                    && s.chars()
                        .all(|c| ('ㄅ'..='ㄩ').contains(&c) || "ˊˇˋ˙".contains(c))
            })
        {
            return Err("個人詞庫格式有誤：每行填「注音 字詞」，每字讀音以 - 分隔。".into());
        }
        let score = f.get(2).copied().unwrap_or("-0.01");
        let value: f64 = score.parse()?;
        if !value.is_finite() || value > 0.0 {
            return Err("詞庫分數必須是有限的非正數。".into());
        }
        content += &format!("{}\t{}\t{score}\n", f[0], f[1]);
    }
    Ok(content)
}
mod presets;
#[cfg(test)]
use presets::PERSONAL;
pub use presets::{export_preset, import_preset, merge_preset, preset};
#[cfg(test)]
mod tests;
