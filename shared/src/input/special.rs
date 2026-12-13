use super::{
    candidate_digit, page_target, punctuation, Document, ShanjieKey, Snapshot, CANDIDATE_PAGE_SIZE,
    GRID_COLUMNS, HORIZONTAL_COLUMNS,
};

const SYMBOLS: &str =
    "，。？！；：、（）「」『』【】《》〈〉—…～·「」＋－×÷＝≠≤≥±∞√％‰℃℉°′″→←↑↓★☆○●□■△▲◎※〒＄€£¥";

#[derive(Clone, Default)]
pub struct Special {
    pub mode: u32,
    digits: String,
    selected: usize,
    // Snapshot layout: 0 collapsed, 1 column-first, 9 row-first.
    columns: u32,
    top_row: usize,
}

impl Special {
    pub fn starts(k: ShanjieKey, p: &Document) -> bool {
        k.kind == 1
            && ((k.ch == 96
                && k.modifiers == 0
                && (p.flag(
                    "shortcuts",
                    "backquote_symbols",
                    p.get("profile", "interaction", "windows") == "windows",
                ) || p.flag("shortcuts", "code_input", true)))
                || Self::symbol_keyboard(k, p))
    }

    /// Ctrl+Alt+comma, in either input mode; Caps Lock does not change the shortcut.
    pub fn symbol_keyboard(k: ShanjieKey, p: &Document) -> bool {
        p.flag("shortcuts", "symbol_keyboard", true)
            && k.kind == 1
            && k.ch == 44
            && k.modifiers & !16 == 6
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Whether the symbol grid is open for Page Up／Page Down.
    pub fn grid(&self) -> bool {
        self.mode == 4
    }

    fn page_size(&self) -> usize {
        match self.columns {
            0 => CANDIDATE_PAGE_SIZE,
            1 => GRID_COLUMNS * CANDIDATE_PAGE_SIZE,
            _ => shanjie_core::engine::GRID_ROWS * HORIZONTAL_COLUMNS,
        }
    }

    fn first(&self) -> usize {
        if self.columns > 1 {
            self.top_row * HORIZONTAL_COLUMNS
        } else {
            let size = self.page_size();
            self.selected / size * size
        }
    }

    pub fn page(&mut self, forward: bool, wrap: bool) -> Snapshot {
        let total = SYMBOLS.chars().count();
        if self.columns > 1 {
            let rows = shanjie_core::engine::GRID_ROWS;
            if !forward {
                self.top_row = self.top_row.saturating_sub(rows);
                self.selected = self.first();
            } else if self.first() + self.page_size() < total {
                self.top_row += rows;
                self.selected = self.first();
            }
        } else if let Some(start) =
            page_target(self.selected, total, self.page_size(), forward, wrap)
                .filter(|_| self.grid())
        {
            self.selected = start;
        }
        self.view()
    }

    pub(super) fn view(&self) -> Snapshot {
        let mut s = Snapshot {
            handled: true,
            ..Default::default()
        };
        if self.mode == 4 {
            s.preedit = "符號".into();
            s.cursor = 2;
            s.columns = self.columns;
            s.first = self.first() as u32;
            s.total = SYMBOLS.chars().count() as u32;
            s.candidates = SYMBOLS
                .chars()
                .skip(s.first as usize)
                .take(self.page_size())
                .map(|c| c.to_string())
                .collect();
            s.selected = Some(self.selected - s.first as usize);
        } else if self.mode != 0 {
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

    pub fn pick(&mut self, index: usize) -> Snapshot {
        let s = self.view();
        if self.mode == 4 {
            if let Some(word) = s.candidates.get(index) {
                let out = Snapshot {
                    handled: true,
                    commit: word.clone(),
                    ..Default::default()
                };
                self.clear();
                return out;
            }
        }
        s
    }

    fn symbol_key(&mut self, k: ShanjieKey, p: &Document) -> Snapshot {
        if k.modifiers & !16 == 0 {
            let active = self.selected - self.first();
            let vertical = p.vertical_candidates();
            let expand = if vertical { 8 } else { 10 }; // Right for a column, Down for a row.
            let total = SYMBOLS.chars().count();
            match k.kind {
                1 => {
                    if let Some(index) = candidate_digit(k.ch) {
                        return self
                            .pick(active / CANDIDATE_PAGE_SIZE * CANDIDATE_PAGE_SIZE + index);
                    }
                }
                3 => return self.pick(active),
                kind if self.columns == 0 && (kind == expand || kind == 13) => {
                    self.columns = if vertical {
                        1
                    } else {
                        HORIZONTAL_COLUMNS as u32
                    };
                    self.top_row = self.selected / HORIZONTAL_COLUMNS;
                }
                7 | 8 if self.columns == 1 => {
                    if let Some(next) =
                        page_target(self.selected, total, CANDIDATE_PAGE_SIZE, k.kind == 8, true)
                    {
                        self.selected = (next + self.selected % CANDIDATE_PAGE_SIZE).min(total - 1);
                    }
                }
                9 if self.columns > 1 && self.selected < HORIZONTAL_COLUMNS => self.columns = 0,
                9 if self.columns > 1 => self.selected -= HORIZONTAL_COLUMNS,
                2 | 10 if self.columns > 1 => {
                    if self.selected / HORIZONTAL_COLUMNS < (total - 1) / HORIZONTAL_COLUMNS {
                        self.selected = (self.selected + HORIZONTAL_COLUMNS).min(total - 1);
                    } else if k.kind == 2 {
                        self.selected %= HORIZONTAL_COLUMNS;
                    }
                }
                10 if self.columns == 1 => self.selected = (self.selected + 1) % total,
                9 if self.columns == 1 => self.selected = (self.selected + total - 1) % total,
                10 | 8 => self.selected = (self.selected + 1).min(total - 1),
                9 | 7 => self.selected = self.selected.saturating_sub(1),
                2 => return self.page(true, true),
                4 => self.clear(),
                _ => {}
            }
            if self.columns > 1 {
                let row = self.selected / HORIZONTAL_COLUMNS;
                self.top_row = self.top_row.clamp(
                    (row + 1).saturating_sub(shanjie_core::engine::GRID_ROWS),
                    row,
                );
            }
        }
        self.view()
    }

    pub fn key(&mut self, k: ShanjieKey, p: &Document) -> Snapshot {
        if self.mode == 0 {
            self.mode = if k.ch == 44 { 4 } else { 1 };
            return self.view();
        }
        if k.kind == 6 {
            self.clear();
            return self.view();
        }
        if self.mode == 4 {
            return self.symbol_key(k, p);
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
                        // Unicode, Big5 and the symbol grid still commit directly.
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
