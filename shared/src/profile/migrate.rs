//! Bringing a saved profile up to the current schema: renamed keys, one-time changes of a default, then the template's
//! value for every missing key.
use super::{half_punct_bit, Document, BUILTIN, SCHEMA};

/// What the built-in bundle was called before schema 8, when its id named the model.
const OLD_BUILTIN: &str = "model-v6-classes-v5";

impl Document {
    pub fn migrate(&mut self) {
        let schema = self.number("profile", "schema", 1);
        // A future reader must never turn a newer format back into this one.
        if schema > SCHEMA {
            return;
        }
        let windows = self.get("profile", "interaction", "windows") == "windows";
        self.keep_early_behavior(schema, windows);
        self.split_combined_switches(schema);
        self.align_windows_defaults(schema, windows);
        self.adopt_key_schemes(schema, windows);
        self.turn_on_new_defaults(schema, windows);
        self.fill_from_template(windows);
        self.set("profile", "schema", SCHEMA);
        self.tidy_candidates();
    }
    /// Schemas 3 and 4: what those versions did without writing it down.
    fn keep_early_behavior(&mut self, schema: u32, windows: bool) {
        if schema < 4
            && !self
                .0
                .get("appearance")
                .is_some_and(|s| s.contains_key("font_size"))
        {
            self.set("appearance", "font_size", 18);
        }
        if schema < 3 {
            for (s, k, v) in [
                ("engine", "prediction", false),
                ("input", "associations", windows),
                ("input", "learning", false),
                ("input", "caps_lock_english", windows),
                ("shortcuts", "backquote_symbols", windows),
                ("input", "shift_punctuation", true),
                ("input", "plain_punctuation", true),
                ("input", "standalone_tones", true),
                ("shortcuts", "ctrl_space_toggle", true),
            ] {
                if !self.0.get(s).is_some_and(|s| s.contains_key(k)) {
                    self.set(s, k, u32::from(v));
                }
            }
            for key in [
                "shift_toggle",
                "ctrl_space_toggle",
                "shift_space_toggle",
                "ctrl_punctuation",
            ] {
                if !self.0.get("shortcuts").is_some_and(|s| s.contains_key(key)) {
                    self.set("shortcuts", key, 1);
                }
            }
        }
    }
    /// Schemas 6 to 8: a switch or a model pair that covered several things at once.
    fn split_combined_switches(&mut self, schema: u32) {
        if schema < 6 {
            // One switch used to cover every mark of a row (e.g. 「」 also turned \ into 、).
            for (old, prefix, names) in [
                (
                    "shift_punctuation",
                    "shift",
                    SHIFT_KEYS.map(|(_, n)| n).to_vec(),
                ),
                (
                    "plain_punctuation",
                    "plain",
                    PLAIN_KEYS.map(|(_, n)| n).to_vec(),
                ),
            ] {
                if let Some(value) = self.0.get("input").and_then(|s| s.get(old)).cloned() {
                    for n in names {
                        let key = format!("{prefix}_{n}");
                        if !self
                            .0
                            .get("punctuation")
                            .is_some_and(|s| s.contains_key(&key))
                        {
                            self.set("punctuation", &key, &value);
                        }
                    }
                }
                self.remove("input", old);
            }
        }
        // Missing values in older profiles preserve their pre-update behavior.
        if schema < 7 && self.get("candidates", "enter_to_cursor", "").is_empty() {
            self.set("candidates", "enter_to_cursor", 0);
        }
        if schema < 8 {
            // The class table switch chose between two built-in pairs; the old v4 pair lives on as a user package.
            let id = match self.get("engine", "model_id", "") {
                "" if self.get("engine", "class_table", "") == "4" => "model-v6-classes-v4",
                "" | OLD_BUILTIN => BUILTIN,
                id => id,
            }
            .to_owned();
            self.set("engine", "model_id", id);
            // Earlier versions always kept an unfinished reading behind punctuation; new profiles drop it as upstream.
            if self
                .get("input", "punctuation_keeps_reading", "")
                .is_empty()
            {
                self.set("input", "punctuation_keeps_reading", 1);
            }
            self.remove("engine", "class_table");
            self.remove("engine", "model");
        }
    }
    /// Schemas 9 and 10: Windows habits, aligned once.
    fn align_windows_defaults(&mut self, schema: u32, windows: bool) {
        // Legacy INI files do not distinguish the old default from a manual opt-out.
        // Align Windows once; an explicit opt-out in schema 9 and later is retained.
        if schema < 9 && windows {
            self.set("shortcuts", "backquote_symbols", 1);
        }
        // The typed reading left the candidate list with the ten-item pages; it comes back as the last item once,
        // also wherever the old space-key switch used to offer it. A later opt-out stays.
        if schema < 10 && (windows || !self.flag("input", "space_inputs_zhuyin", true)) {
            self.set("candidates", "reading_item", 1);
        }
    }
    fn adopt_key_schemes(&mut self, schema: u32, windows: bool) {
        if schema < 11 {
            // The keys are upstream's key schemes now (1 for the Windows interaction); their switches go. Upstream's
            // per-key choice of half-width marks is the half_punct mask, so a mark switched off becomes a half-width bit.
            if !windows {
                let mut bits = 0;
                for (prefix, keys, first) in [
                    ("shift", &SHIFT_KEYS[..], true),
                    ("plain", &PLAIN_KEYS[..], false),
                ] {
                    for (ch, n) in keys {
                        if !self.flag("punctuation", &format!("{prefix}_{n}"), true) {
                            bits |= half_punct_bit(*ch, first);
                        }
                    }
                }
                if bits != 0 {
                    let mask = if self.flag("punctuation", "half_punct", false) {
                        self.half_punct_mask()
                    } else {
                        0
                    };
                    self.set("punctuation", "half_punct", 1);
                    self.set("punctuation", "half_punct_mask", mask | bits);
                }
            }
            for (prefix, keys) in [("shift", &SHIFT_KEYS[..]), ("plain", &PLAIN_KEYS[..])] {
                for (_, n) in keys {
                    self.remove("punctuation", &format!("{prefix}_{n}"));
                }
            }
            for (section, key) in REMOVED_KEYS {
                self.remove(section, key);
            }
        }
    }
    /// Defaults that became on: an older saved 0 is turned on once.
    fn turn_on_new_defaults(&mut self, schema: u32, windows: bool) {
        // Earlier Windows templates saved the idle symbol switch as 0, so a saved 0 is not an opt-out yet.
        // Turn it on once; an opt-out saved in schema 12 and later is kept.
        if schema < 12 && windows {
            self.set("punctuation", "symbols_in_composition", 1);
        }
        // Every word pack is on now; the three that shipped off were saved as 0 without anyone choosing it. One
        // switched off in schema 13 or later stays off.
        if schema < 13 {
            for key in ["quote_pack", "medical_pack", "legal_pack"] {
                self.set("engine", key, 1);
            }
        }
    }
    fn fill_from_template(&mut self, windows: bool) {
        let defaults = Self::parse(if windows {
            include_str!("../../../profiles/windows.ini")
        } else {
            include_str!("../../../profiles/upstream.ini")
        })
        .unwrap();
        // An existing profile that only enabled upstream_english (without mixed_input) keeps upstream English
        // rather than picking up the raw-key mixing default.
        let has_mixed = self
            .0
            .get("input")
            .is_some_and(|s| s.contains_key("mixed_input"));
        if !has_mixed && self.flag("input", "upstream_english", false) {
            self.set("input", "mixed_input", 0);
        }
        for (s, fields) in defaults.0 {
            for (k, v) in fields {
                self.0.entry(s.clone()).or_default().entry(k).or_insert(v);
            }
        }
        // The two mixing keys are one choice (中英混打方式): off, upstream English or raw-key mixing. Raw-key mixing wins:
        // both on (兩者並用, 0.9.0 to 0.15.x) is no longer offered and raw-key mixing judged first there, and a profile
        // without the upstream key (older than it, or edited by hand) must not take the template's 1 beside it.
        if self.flag("input", "mixed_input", false) {
            self.set("input", "upstream_english", 0);
        }
    }
    fn tidy_candidates(&mut self) {
        if !matches!(
            self.get("candidates", "layout", ""),
            "horizontal" | "vertical"
        ) {
            self.set(
                "candidates",
                "layout",
                if cfg!(windows) {
                    "vertical"
                } else {
                    "horizontal"
                },
            );
        }
        // `reading` is an old switch from before the panel merged with the candidates; `reading_panel` is not it.
        for key in [
            "big5",
            "reading",
            "tab_expands",
            "right_expands",
            "grid_up_collapses",
        ] {
            self.remove("candidates", key);
        }
        for key in [
            "escape_clears",
            "smart_zhuyin",
            "keyboard",
            "shuangpin_scheme",
            "shuangpin_revision",
            "pinyin_space_converts",
        ] {
            self.remove("input", key);
        }
    }
}
/// Switches of schema 10 and earlier that upstream's key schemes replaced.
pub(super) const REMOVED_KEYS: [(&str, &str); 13] = [
    ("candidates", "anchor"),
    ("candidates", "open"),
    ("candidates", "space_operates"),
    ("candidates", "space_pages"),
    ("candidates", "wrap_pages"),
    ("candidates", "right_action"),
    ("candidates", "right_pages"),
    ("candidates", "up_cycles"),
    ("candidates", "enter_commits"),
    ("candidates", "backspace_deletes"),
    ("input", "space_commits"),
    ("input", "space_after_commit"),
    ("input", "escape"),
];
/// Schema 10 punctuation switches, in the core's old SHIFT_PUNCT order; migrated into the half_punct mask.
const SHIFT_KEYS: [(char, &str); 13] = [
    (',', "comma"),
    ('.', "period"),
    ('/', "slash"),
    ('1', "1"),
    (';', "semicolon"),
    ('[', "lbracket"),
    (']', "rbracket"),
    ('9', "9"),
    ('0', "0"),
    ('`', "backquote"),
    ('\\', "backslash"),
    ('\'', "quote"),
    ('=', "equal"),
];
/// Same order as the core's PLAIN_PUNCT; one `[punctuation] plain_<name>` switch each.
const PLAIN_KEYS: [(char, &str); 6] = [
    ('[', "lbracket"),
    (']', "rbracket"),
    ('\\', "backslash"),
    ('\'', "quote"),
    ('=', "equal"),
    ('`', "backquote"),
];

#[cfg(test)]
mod tests {
    use super::Document;
    #[test]
    fn migration_drops_retired_layout_settings_without_disturbing_other_settings() {
        let old = "[profile]\nschema=13\ninteraction=windows\n[input]\nkeyboard=5\nshuangpin_scheme=2\nshuangpin_revision=7\npinyin_space_converts=1\nlearning=0\ndictionary=custom.tsv\n[appearance]\nfont_size=20\n";
        let mut doc = Document::parse(old).unwrap();
        doc.migrate();
        for key in [
            "keyboard",
            "shuangpin_scheme",
            "shuangpin_revision",
            "pinyin_space_converts",
        ] {
            assert!(
                !doc.0["input"].contains_key(key),
                "retired input.{key} should be removed"
            );
        }
        assert!(!doc.flag("input", "learning", true));
        assert_eq!(doc.get("input", "dictionary", ""), "custom.tsv");
        assert_eq!(doc.number("appearance", "font_size", 0), 20);
        let serialized = doc.content();
        for key in [
            "\nkeyboard=",
            "\nshuangpin_scheme=",
            "\nshuangpin_revision=",
            "\npinyin_space_converts=",
        ] {
            assert!(!serialized.contains(key), "{key}");
        }
    }
}
