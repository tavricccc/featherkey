// Windows input switches on top of upstream's set_* calls.
/// The bits `set_windows_input_options` reads; the C ABI rejects any other.
pub const WINDOWS_INPUT_OPTIONS: u32 = 1 | 0x3f << 20 | 1 << 29 | 1 << 30;
impl Engine {
    /// bit 0: standalone tones; bit 20: disable space symbols; bit 21: Enter commits only up to the cursor;
    /// bit 22: punctuation keeps an unfinished reading; bit 23: a lone digit shows as the digit;
    /// bit 24: standalone tones win over upstream digit runs; bit 25: output Zhuyin symbols without conversion;
    /// bit 29: the typed reading is the last candidate; bit 30: key scheme 1 keeps up to 127 units (128 sends the leading
    /// words) instead of upstream's 31. Other bits are reserved and must be 0.
    pub fn set_windows_input_options(&mut self, flags: u32) {
        self.windows_shifted_boundaries = true;
        self.windows_selection_learning = true;
        self.standalone_tones = flags & 1 != 0;
        self.space_inputs_zhuyin = flags & (1 << 20) == 0;
        self.enter_to_cursor = flags & (1 << 21) != 0;
        self.punctuation_keeps_reading = flags & (1 << 22) != 0;
        self.lone_digit_literal = flags & (1 << 23) != 0;
        self.tones_over_digits = flags & (1 << 24) != 0;
        self.zhuyin_only = flags & (1 << 25) != 0;
        self.windows_reading_item = flags & (1 << 29) != 0;
        self.windows_ms_max = if flags & (1 << 30) != 0 { MAX_SYLLABLES - 1 } else { MS_MAX_SYLLABLES };
    }
    pub fn insert_windows_punctuation(&mut self, mark: &str) -> Result<Output,EngineError> {
        self.insert_windows_literal(mark)
    }
}
