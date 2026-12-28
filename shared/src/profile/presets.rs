//! Operation presets: the built-in templates and files shared between users or versions.
//! A shared file records its `[profile] schema` and, since #302, the `[preset] app_version` that wrote it.
use super::{Document, Result, HALF_PUNCT_ALL_MASK, RERANK_LEVELS, SCHEMA};

/// Personal choices a preset never carries: they stay with the user when loading one.
pub(super) const PERSONAL: [(&str, &[&str]); 3] = [
    (
        "engine",
        &[
            "ranking",
            "chat_apps",
            "demote",
            "acg_pack",
            "quote_pack",
            "it_pack",
            "beauty_pack",
            "meme_pack",
            "medical_pack",
            "legal_pack",
            "astro_pack",
            "acgmeme_pack",
            "model_id",
            "model_revision",
            "rerank",
            "rerank_level",
            "fuzzy_en_eng",
            "fuzzy_zh_z",
            "fuzzy_ch_c",
            "fuzzy_sh_s",
            "fuzzy_adjacent",
            "fuzzy_one_sym",
            "tone3_sandhi",
        ],
    ),
    (
        "input",
        &[
            "dictionary",
            "english_writings",
            "email_mixed",
            "email_english",
            "raw_preedit",
            "learning",
            "context",
            "chinese",
            "full_width",
            "cjk_spacing",
            "english_overwrite",
            "root_lookup_reverse",
            "root_lookup_forward",
            "root_lookup_quick",
            "simplified_output",
        ],
    ),
    (
        "appearance",
        &[
            "theme",
            "font_size",
            "font_family",
            "mode_indicator",
            "glass_tint",
            "accent",
            "accent_color",
            "pure_black",
            "animation",
        ],
    ),
];
const CHOICES: [(&str, &str, &[&str]); 6] = [
    ("profile", "interaction", &["windows", "shanjie"]),
    ("engine", "ranking", &["auto", "chat", "formal"]),
    ("engine", "rerank_level", &RERANK_LEVELS),
    ("punctuation", "style", &["apple", "mcbopomofo"]),
    (
        "punctuation",
        "windows_style",
        &["windows", "apple", "mcbopomofo"],
    ),
    ("candidates", "layout", &["horizontal", "vertical"]),
];
/// A preset over the current profile: the personal keys stay the user's.
pub fn merge_preset(previous: &Document, mut preset: Document) -> String {
    for (section, keys) in PERSONAL {
        for key in keys {
            match previous.0.get(section).and_then(|s| s.get(*key)) {
                Some(value) => preset.set(section, key, value),
                None => preset.remove(section, key),
            }
        }
    }
    preset.migrate();
    preset.content()
}
pub fn preset(content: &str, windows: bool) -> Result<String> {
    let preset = Document::parse(if windows {
        include_str!("../../../profiles/windows.ini")
    } else {
        include_str!("../../../profiles/upstream.ini")
    })?;
    Ok(merge_preset(&Document::parse(content)?, preset))
}
/// Validates someone else's preset file: only known operation keys with valid values survive.
fn shared_preset(text: &str) -> Result<Document> {
    let mut source = Document::parse(text)?;
    source.migrate();
    let windows = source.get("profile", "interaction", "windows") == "windows";
    let defaults = Document::parse(if windows {
        include_str!("../../../profiles/windows.ini")
    } else {
        include_str!("../../../profiles/upstream.ini")
    })?;
    let mut out = defaults.clone();
    for (section, fields) in &defaults.0 {
        for (key, default) in fields {
            if PERSONAL
                .iter()
                .any(|(s, k)| s == section && k.contains(&key.as_str()))
            {
                continue;
            }
            let Some(value) = source.0.get(section).and_then(|s| s.get(key)) else {
                continue;
            };
            let valid = match CHOICES.iter().find(|(s, k, _)| s == section && k == key) {
                Some((_, _, allowed)) => allowed.contains(&value.as_str()),
                None if section == "shortcuts" && key == "add_word_interval" => value
                    .parse::<u32>()
                    .is_ok_and(|v| (200..=1000).contains(&v)),
                None if section == "shortcuts"
                    && (key == "shift_side" || key == "add_word_side") =>
                {
                    value.parse::<u32>().is_ok_and(|v| v <= 2)
                }
                None if section == "punctuation"
                    && matches!(key.as_str(), "half_punct_mask" | "windows_full_punct_mask") =>
                {
                    value.parse::<u32>().is_ok_and(|v| v <= HALF_PUNCT_ALL_MASK)
                }
                None if default == "0" || default == "1" => value == "0" || value == "1",
                None => default.parse::<u32>().is_ok() && value.parse::<u8>().is_ok(),
            };
            if !valid {
                return Err(format!("操作預設的 [{section}] {key}={value} 無效").into());
            }
            out.set(section, key, value);
        }
    }
    if let Some(name) = source.0.get("preset").and_then(|s| s.get("name")) {
        out.set(
            "preset",
            "name",
            name.chars()
                .filter(|c| !c.is_control())
                .take(40)
                .collect::<String>(),
        );
    }
    Ok(out)
}
/// Loads a shared preset into the current profile while keeping personal choices. A file from a newer format is
/// refused: `migrate` cannot know what its keys mean, and reading the familiar ones alone could set them wrong.
pub fn import_preset(content: &str, preset: &str) -> Result<String> {
    let source = Document::parse(preset)?;
    if source.number("profile", "schema", 1) > SCHEMA {
        let version = source.get("preset", "app_version", "");
        let from = if version.is_empty() {
            "較新的輕羽注音".to_owned()
        } else {
            format!("輕羽注音 {version}")
        };
        return Err(format!("這份操作預設來自{from}，請先更新再匯入。").into());
    }
    Ok(merge_preset(
        &Document::parse(content)?,
        shared_preset(preset)?,
    ))
}
/// Writes only the operation keys, so a shared file never carries dictionaries or looks. `app_version` is the
/// version writing it, kept beside the format's schema so a later version can tell where the file came from.
pub fn export_preset(content: &str, name: &str, app_version: &str) -> Result<String> {
    let mut doc = shared_preset(content)?;
    for (section, keys) in PERSONAL {
        for key in keys {
            doc.remove(section, key);
        }
    }
    doc.0.remove("appearance");
    doc.set(
        "preset",
        "name",
        name.chars()
            .filter(|c| !c.is_control())
            .take(40)
            .collect::<String>(),
    );
    let version: String = app_version
        .chars()
        .filter(|c| c.is_ascii_graphic())
        .take(40)
        .collect();
    if !version.is_empty() {
        doc.set("preset", "app_version", version);
    }
    Ok(doc.content())
}
#[cfg(test)]
mod tests {
    use super::*;

    const MINE: &str = include_str!("../../../profiles/windows.ini");

    #[test]
    fn shared_files_record_their_version_and_newer_formats_are_refused() {
        let shared = export_preset(MINE, "朋友", "0.18.0-Nightly.3-abc123\n[engine]").unwrap();
        let doc = Document::parse(&shared).unwrap();
        assert_eq!(
            doc.get("preset", "app_version", ""),
            "0.18.0-Nightly.3-abc123[engine]"
        );
        assert_eq!(doc.number("profile", "schema", 0), SCHEMA);
        // The version describes the file; it never lands in the user's own profile.
        assert!(!import_preset(MINE, &shared)
            .unwrap()
            .contains("app_version"));

        let newer = shared.replace(
            &format!("schema={SCHEMA}"),
            &format!("schema={}", SCHEMA + 1),
        );
        let error = import_preset(MINE, &newer).unwrap_err().to_string();
        assert!(error.contains("0.18.0-Nightly.3-abc123"), "{error}");
        let unversioned = format!("[profile]\nschema={}\n", SCHEMA + 1);
        assert!(import_preset(MINE, &unversioned)
            .unwrap_err()
            .to_string()
            .contains("較新"));

        // Files from before the version was recorded still migrate from their schema.
        let old = "[profile]\nschema=10\ninteraction=windows\n[input]\nspace_commits=1\n";
        let imported = Document::parse(&import_preset(MINE, old).unwrap()).unwrap();
        assert_eq!(imported.number("profile", "schema", 0), SCHEMA);
        assert!(!imported
            .0
            .get("input")
            .is_some_and(|s| s.contains_key("space_commits")));
    }
}
