//! The typing modes a profile chooses and which of them its keyboard actually runs: English mixing and text output.
//! The settings page (ui/ViewModels/SettingsViewModel*.cs) offers the same choices with the same availability.
use super::Document;

/// `[input] keyboard` of Double Pinyin (core layout 2).
pub const SHUANGPIN_KEYBOARD: u32 = 5;

/// 中英混打方式, one choice stored in two keys (`mixed_input` wins when both are on, as `migrate` stores it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MixingChoice {
    Off,
    RawKeys,
    Upstream,
}

/// 輸出模式, one choice stored in `[input] zhuyin_only` and `[input] simplified_output`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextOutput {
    Default,
    Zhuyin,
    Simplified,
}

impl Document {
    fn zhuyin_keyboard(&self) -> bool {
        self.number("input", "keyboard", 0) < 3
    }

    /// The choice in effect; Double Pinyin has no raw-key mixing, so a stored raw-key choice runs upstream English there.
    pub fn mixing_choice(&self) -> MixingChoice {
        let shuangpin = self.number("input", "keyboard", 0) == SHUANGPIN_KEYBOARD;
        if self.flag("input", "mixed_input", false) && !shuangpin {
            MixingChoice::RawKeys
        } else if self.flag("input", "upstream_english", false)
            || self.flag("input", "mixed_input", false)
        {
            MixingChoice::Upstream
        } else {
            MixingChoice::Off
        }
    }

    pub fn set_mixing_choice(&mut self, choice: MixingChoice) {
        self.set(
            "input",
            "mixed_input",
            u32::from(choice == MixingChoice::RawKeys),
        );
        self.set(
            "input",
            "upstream_english",
            u32::from(choice == MixingChoice::Upstream),
        );
    }

    /// Whether `choice` can be picked on the profile's keyboard. Raw-key mixing is Zhuyin's; upstream English runs on
    /// Standard Zhuyin and Double Pinyin; nothing mixes beside the abbreviation composer or on the other Pinyin keyboards.
    pub fn mixing_choice_available(&self, choice: MixingChoice) -> bool {
        let keyboard = self.number("input", "keyboard", 0);
        let shuangpin = keyboard == SHUANGPIN_KEYBOARD;
        if self.abbreviation() || !(self.zhuyin_keyboard() || shuangpin) {
            return false;
        }
        match choice {
            MixingChoice::Off => true,
            MixingChoice::RawKeys => self.zhuyin_keyboard(),
            MixingChoice::Upstream => keyboard < 2 || shuangpin,
        }
    }

    /// The output mode in effect: a stored pure-Zhuyin choice reads as the default on a Pinyin keyboard.
    pub fn text_output(&self) -> TextOutput {
        if self.zhuyin_keyboard() && self.flag("input", "zhuyin_only", false) {
            TextOutput::Zhuyin
        } else if self.flag("input", "simplified_output", false) {
            TextOutput::Simplified
        } else {
            TextOutput::Default
        }
    }

    pub fn set_text_output(&mut self, output: TextOutput) {
        self.set(
            "input",
            "zhuyin_only",
            u32::from(output == TextOutput::Zhuyin),
        );
        self.set(
            "input",
            "simplified_output",
            u32::from(output == TextOutput::Simplified),
        );
    }

    /// Pure Zhuyin output is a Zhuyin keyboard's mode; the other two work everywhere.
    pub fn text_output_available(&self, output: TextOutput) -> bool {
        output != TextOutput::Zhuyin || self.zhuyin_keyboard()
    }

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

    #[test]
    fn mixing_choice_round_trips_and_follows_the_keyboard() {
        use MixingChoice::*;
        let mut d = doc(1, 0, 0);
        for choice in [RawKeys, Upstream, Off] {
            d.set_mixing_choice(choice);
            assert_eq!(d.mixing_choice(), choice);
        }
        // Both stored on reads as raw-key mixing, as the settings page shows it.
        assert_eq!(doc(1, 1, 1).mixing_choice(), RawKeys);
        assert_eq!(doc(SHUANGPIN_KEYBOARD, 1, 0).mixing_choice(), Upstream);
        let available = |keyboard| {
            let d = doc(keyboard, 0, 0);
            [Off, RawKeys, Upstream].map(|c| d.mixing_choice_available(c))
        };
        assert_eq!(available(1), [true, true, true]);
        assert_eq!(
            available(2),
            [true, true, false],
            "Eten keeps raw-key mixing only"
        );
        assert_eq!(available(SHUANGPIN_KEYBOARD), [true, false, true]);
        for keyboard in [3, 4, 6] {
            assert_eq!(available(keyboard), [false; 3], "keyboard={keyboard}");
        }
        let mut abbreviated = doc(1, 0, 1);
        abbreviated.set("engine", "abbreviation", 1);
        assert!(!abbreviated.mixing_choice_available(Off));
    }

    #[test]
    fn text_output_is_one_choice_and_pure_zhuyin_needs_a_zhuyin_keyboard() {
        use TextOutput::*;
        let mut d = doc(1, 0, 0);
        for output in [Zhuyin, Simplified, Default] {
            d.set_text_output(output);
            assert_eq!(d.text_output(), output);
        }
        d.set_text_output(Zhuyin);
        d.set("input", "keyboard", 3);
        assert_eq!(
            d.text_output(),
            Default,
            "a stored pure-Zhuyin choice is inactive on Pinyin"
        );
        assert!(!d.text_output_available(Zhuyin) && d.text_output_available(Simplified));
    }
}
