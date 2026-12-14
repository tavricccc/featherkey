//! Which English mixing mode a profile's keyboard actually runs.
use super::Document;

/// `[input] keyboard` of Double Pinyin (core layout 2).
pub const SHUANGPIN_KEYBOARD: u32 = 5;

impl Document {
    /// The raw-key mixing mode (`[input] mixed_input`): takes effect on Zhuyin keyboards only, whatever the file says.
    pub fn raw_key_mixing(&self) -> bool {
        self.number("input", "keyboard", 0) < 3
            && !self.abbreviation()
            && self.flag("input", "mixed_input", false)
    }

    /// Upstream English as the core receives it. Standard Zhuyin takes `[input] upstream_english` as chosen; Double
    /// Pinyin follows upstream's single English switch, so either mixing mode turns it on there. The Eten and Pinyin
    /// keyboards never use it (a keyboard that follows the TSF profile is resolved to Eten by the caller).
    pub fn upstream_english(&self) -> bool {
        match self.number("input", "keyboard", 0) {
            0 | 1 => !self.abbreviation() && self.flag("input", "upstream_english", false),
            SHUANGPIN_KEYBOARD => {
                self.flag("input", "upstream_english", false)
                    || self.flag("input", "mixed_input", false)
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(keyboard: u32, mixed: u32, upstream: u32) -> Document {
        Document::parse(&format!(
            "[input]\nkeyboard={keyboard}\nmixed_input={mixed}\nupstream_english={upstream}\n"
        ))
        .unwrap()
    }

    #[test]
    fn upstream_english_reaches_double_pinyin_from_either_mixing_mode() {
        // Standard Zhuyin: only the upstream mode; raw-key mixing stays its own mode.
        assert!(doc(0, 0, 1).upstream_english() && doc(1, 0, 1).upstream_english());
        assert!(!doc(1, 1, 0).upstream_english() && !doc(1, 0, 0).upstream_english());
        // Double Pinyin follows upstream's single switch: any mixing mode turns it on, raw-key mixing never runs there.
        for (mixed, upstream, on) in [(0, 0, false), (0, 1, true), (1, 0, true)] {
            let d = doc(SHUANGPIN_KEYBOARD, mixed, upstream);
            assert_eq!(d.upstream_english(), on);
            assert!(!d.raw_key_mixing());
            // The TIP claims an idle Shift+letter only when it opens an English run.
            let shift_c = shanjie_core::ffi::ShanjieKey {
                kind: 1,
                ch: 'c' as u32,
                modifiers: 1,
            };
            assert_eq!(
                crate::input::IdleKeys::from_profile(&d, false).passes(shift_c),
                !on
            );
        }
        // Eten and the other Pinyin keyboards never use it.
        for keyboard in [2, 3, 4, 6] {
            assert!(
                !doc(keyboard, 1, 1).upstream_english(),
                "keyboard={keyboard}"
            );
        }
    }
}
