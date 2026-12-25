use super::{punctuation, Document, ShanjieKey, Snapshot};

#[derive(Clone, Default)]
pub struct Special {
    pub mode: u32,
    digits: String,
}

impl Special {
    pub fn starts(k: ShanjieKey, p: &Document) -> bool {
        k.kind == 1
            && k.ch == 96
            && k.modifiers == 0
            && (p.flag(
                "shortcuts",
                "backquote_symbols",
                p.get("profile", "interaction", "windows") == "windows",
            ) || p.flag("shortcuts", "code_input", true))
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub(super) fn view(&self) -> Snapshot {
        let mut s = Snapshot {
            handled: true,
            ..Default::default()
        };
        if self.mode != 0 {
            s.preedit = format!(
                "`{}{}",
                match self.mode {
                    2 => "U",
                    3 => "B",
                    _ => "",
                },
                self.digits
            );
            s.cursor = s.preedit.encode_utf16().count() as u32;
        }
        s
    }

    pub fn key(&mut self, k: ShanjieKey, p: &Document) -> Snapshot {
        if self.mode == 0 {
            self.mode = 1;
            return self.view();
        }
        if k.kind == 6 {
            self.clear();
            return self.view();
        }
        if self.mode == 1 && k.kind == 3 {
            self.clear();
            return Snapshot {
                handled: true,
                commit: "`".into(),
                ..Default::default()
            };
        }
        if k.kind == 4 {
            if !self.digits.is_empty() {
                self.digits.pop();
            } else if self.mode != 1 {
                self.mode = 1;
            } else {
                self.clear();
            }
            return self.view();
        }
        let ch = char::from_u32(k.ch).unwrap_or('\0');
        if self.mode == 1 && k.kind == 1 && k.modifiers & 30 == 0 {
            let lower = ch.to_ascii_lowercase();
            if p.flag("shortcuts", "code_input", true) && lower == 'u' {
                self.mode = 2;
                return self.view();
            }
            if p.flag(
                "shortcuts",
                "backquote_symbols",
                p.get("profile", "interaction", "windows") == "windows",
            ) {
                let mut text = punctuation(k).to_string();
                if text.is_empty() && k.modifiers & 1 == 0 && ch.is_ascii_digit() {
                    if let Some(full) = char::from_u32(ch as u32 + 0xfee0) {
                        text.push(full);
                    }
                }
                if !text.is_empty() {
                    self.clear();
                    return Snapshot {
                        handled: true,
                        // A mapped backquote mark returns to normal composition;
                        // Unicode codes still commit directly.
                        cursor: text.encode_utf16().count() as u32,
                        preedit: text,
                        ..Default::default()
                    };
                }
            }
        }
        if self.mode == 2 && k.kind == 1 && k.modifiers & 30 == 0 && ch.is_ascii_hexdigit() {
            if self.digits.len() < 6 {
                self.digits.push(ch);
            }
            return self.view();
        }
        if [2, 3].contains(&k.kind) && !self.digits.is_empty() {
            let code = u32::from_str_radix(&self.digits, 16).unwrap();
            let text = char::from_u32(code)
                .filter(|c| *c != '\0')
                .map(|c| c.to_string())
                .unwrap_or_default();
            if !text.is_empty() {
                self.clear();
                return Snapshot {
                    handled: true,
                    commit: text,
                    ..Default::default()
                };
            }
        }
        self.view()
    }
}
