//! The typing modes a profile chooses: English mixing and text output.
//! The settings page (ui/ViewModels/SettingsViewModel*.cs) offers the same choices with the same availability.
use super::Document;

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
    pub fn mixing_choice(&self) -> MixingChoice {
        if self.flag("input", "mixed_input", false) {
            MixingChoice::RawKeys
        } else if self.flag("input", "upstream_english", false) {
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

    /// Mixing choices are available whenever the abbreviation composer is off.
    pub fn mixing_choice_available(&self, _choice: MixingChoice) -> bool {
        !self.abbreviation()
    }

    pub fn text_output(&self) -> TextOutput {
        if self.flag("input", "zhuyin_only", false) {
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

    pub fn raw_key_mixing(&self) -> bool {
        !self.abbreviation() && self.flag("input", "mixed_input", false)
    }

    pub fn upstream_english(&self) -> bool {
        !self.abbreviation() && self.flag("input", "upstream_english", false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(mixed: u32, upstream: u32) -> Document {
        Document::parse(&format!(
            "[input]\nmixed_input={mixed}\nupstream_english={upstream}\n"
        ))
        .unwrap()
    }

    #[test]
    fn mixing_choice_round_trips_and_respects_abbreviation() {
        use MixingChoice::*;
        let mut d = doc(0, 0);
        for choice in [RawKeys, Upstream, Off] {
            d.set_mixing_choice(choice);
            assert_eq!(d.mixing_choice(), choice);
            assert!(d.mixing_choice_available(choice));
        }
        assert!(doc(0, 1).upstream_english() && !doc(1, 0).upstream_english());
        assert!(doc(1, 0).raw_key_mixing() && !doc(0, 1).raw_key_mixing());
        // Both stored on reads as raw-key mixing, as the settings page shows it.
        assert_eq!(doc(1, 1).mixing_choice(), RawKeys);
        let mut abbreviated = doc(0, 1);
        abbreviated.set("engine", "abbreviation", 1);
        assert!(!abbreviated.mixing_choice_available(Off));
        assert!(!abbreviated.upstream_english() && !abbreviated.raw_key_mixing());
    }

    #[test]
    fn text_output_round_trips() {
        use TextOutput::*;
        let mut d = doc(0, 0);
        for output in [Zhuyin, Simplified, Default] {
            d.set_text_output(output);
            assert_eq!(d.text_output(), output);
        }
    }
}
