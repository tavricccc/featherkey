// Whole-page paging and 3-column expansion for vertical candidate windows under key scheme 0.
impl Engine {
    fn candidate_key_vertical_expand(&mut self, k: Key) -> Result<bool, EngineError> {
        let Some(c) = &mut self.cands else {
            return Ok(false);
        };
        let digit = (matches!(k.kind, KeyKind::Char | KeyKind::Keypad)
            && k.modifiers == 0
            && ('1'..='9').contains(&k.ch))
        .then(|| k.ch as usize - '1' as usize);
        if c.expanded {
            self.candidate_key_vertical_expanded(k, digit)
        } else {
            self.candidate_key_vertical_collapsed(k, digit)
        }
    }

    fn candidate_key_vertical_expanded(
        &mut self,
        k: Key,
        digit: Option<usize>,
    ) -> Result<bool, EngineError> {
        let Some(c) = &mut self.cands else {
            return Ok(false);
        };
        let (len, sel, first) = (c.list.len(), c.sel, c.first);
        let n = (len - first).min(WIN_EXPAND_PAGE);
        let rel = sel - first;
        let (col, row) = (rel / PAGE_SIZE, rel % PAGE_SIZE);
        match (k.kind, digit) {
            (KeyKind::Char | KeyKind::Keypad, Some(d)) => {
                let idx = first + col * PAGE_SIZE + d;
                if idx < first + n {
                    self.choose(idx)?;
                }
            }
            (KeyKind::Down, _) => {
                c.sel = (sel + 1).min(len - 1);
                c.first = (c.sel / WIN_EXPAND_PAGE) * WIN_EXPAND_PAGE;
            }
            (KeyKind::Up, _) => {
                c.sel = sel.saturating_sub(1);
                c.first = (c.sel / WIN_EXPAND_PAGE) * WIN_EXPAND_PAGE;
            }
            (KeyKind::Right, _) => {
                if sel + PAGE_SIZE < first + n {
                    c.sel = sel + PAGE_SIZE;
                } else if first + WIN_EXPAND_PAGE < len {
                    let next_first = first + WIN_EXPAND_PAGE;
                    let next_n = (len - next_first).min(WIN_EXPAND_PAGE);
                    c.first = next_first;
                    c.sel = next_first + row.min(next_n - 1);
                }
            }
            (KeyKind::Left, _) => {
                if col > 0 {
                    c.sel = sel - PAGE_SIZE;
                } else if first >= WIN_EXPAND_PAGE {
                    let prev_first = first - WIN_EXPAND_PAGE;
                    let prev_n = (len - prev_first).min(WIN_EXPAND_PAGE);
                    let last_col = (prev_n - 1) / PAGE_SIZE;
                    c.first = prev_first;
                    c.sel = prev_first + (last_col * PAGE_SIZE + row).min(prev_n - 1);
                } else {
                    c.expanded = false;
                    c.first = (c.sel / PAGE_SIZE) * PAGE_SIZE;
                }
            }
            (KeyKind::Space, _) => {
                c.first = if first + WIN_EXPAND_PAGE < len {
                    first + WIN_EXPAND_PAGE
                } else {
                    0
                };
                c.sel = c.first;
            }
            (KeyKind::PageDown, _) if first + WIN_EXPAND_PAGE < len => {
                c.first = first + WIN_EXPAND_PAGE;
                c.sel = c.first;
            }
            (KeyKind::PageUp, _) if first >= WIN_EXPAND_PAGE => {
                c.first = first - WIN_EXPAND_PAGE;
                c.sel = c.first;
            }
            (KeyKind::PageDown | KeyKind::PageUp, _) => {}
            (KeyKind::Enter, _) => self.choose(sel)?,
            (KeyKind::Esc | KeyKind::Backspace, _) => self.cands = None,
            _ => {
                self.cands = None;
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn candidate_key_vertical_collapsed(
        &mut self,
        k: Key,
        digit: Option<usize>,
    ) -> Result<bool, EngineError> {
        let Some(c) = &mut self.cands else {
            return Ok(false);
        };
        let (len, sel, first) = (c.list.len(), c.sel, c.first);
        match (k.kind, digit) {
            (KeyKind::Char | KeyKind::Keypad, Some(d)) => {
                if first + d < len {
                    self.choose(first + d)?;
                }
            }
            (KeyKind::Right | KeyKind::Left, _) if len > PAGE_SIZE => {
                c.expanded = true;
                c.first = (c.sel / WIN_EXPAND_PAGE) * WIN_EXPAND_PAGE;
            }
            (KeyKind::Right | KeyKind::Left, _) => {}
            (KeyKind::Down, _) => {
                c.sel = (sel + 1).min(len - 1);
                c.first = (c.sel / PAGE_SIZE) * PAGE_SIZE;
            }
            (KeyKind::Up, _) => {
                c.sel = sel.saturating_sub(1);
                c.first = (c.sel / PAGE_SIZE) * PAGE_SIZE;
            }
            (KeyKind::Space, _) => {
                c.first = if first + PAGE_SIZE < len {
                    first + PAGE_SIZE
                } else {
                    0
                };
                c.sel = c.first;
            }
            (KeyKind::PageDown, _) if first + PAGE_SIZE < len => {
                c.first = first + PAGE_SIZE;
                c.sel = c.first;
            }
            (KeyKind::PageUp, _) if first >= PAGE_SIZE => {
                c.first = first - PAGE_SIZE;
                c.sel = c.first;
            }
            (KeyKind::PageDown | KeyKind::PageUp, _) => {}
            (KeyKind::Enter, _) => self.choose(sel)?,
            (KeyKind::Esc | KeyKind::Backspace, _) => self.cands = None,
            _ => {
                self.cands = None;
                return Ok(false);
            }
        }
        Ok(true)
    }
}
