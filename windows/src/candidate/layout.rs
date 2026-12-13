use super::*;

impl Host {
    /// Where the candidate row starts: below the reading row and its divider when there is one.
    pub(super) fn top(&self) -> f32 {
        let ratio = self.size as f32 / 16.0;
        if self.reading.is_none() {
            5.0 * ratio
        } else if self.items.is_empty() {
            READING_TOP * ratio + self.reading_height
        } else {
            READING_TOP * ratio + self.reading_height + 3.0 * ratio
        }
    }
    pub(super) fn row_top(&self, index: usize) -> f32 {
        let row = self.cell(index).1;
        self.top() + row as f32 * (self.row + 2.0 * self.size as f32 / 16.0)
    }
    pub(super) fn visible_index(&self, index: usize) -> bool {
        index >= self.start
            && index < self.end
            && (self.state.columns == 0
                || !self.vertical_order()
                || (self.start % COLUMN_ROWS..self.start % COLUMN_ROWS + self.visible_rows)
                    .contains(&(index % COLUMN_ROWS)))
    }
    pub(super) fn vertical_order(&self) -> bool {
        if self.state.columns == 0 {
            self.vertical
        } else {
            self.state.columns == 1
        }
    }
    pub(super) fn horizontal_columns(&self) -> usize {
        if self.state.columns > 1 {
            self.state.columns as usize
        } else {
            crate::input::HORIZONTAL_COLUMNS
        }
    }
    pub(super) fn cell(&self, index: usize) -> (usize, usize) {
        if self.state.columns > 0 || !self.vertical_order() {
            if self.vertical_order() {
                (
                    index / COLUMN_ROWS - self.start / COLUMN_ROWS,
                    index % COLUMN_ROWS - self.start % COLUMN_ROWS,
                )
            } else {
                (
                    (index - self.start) % self.horizontal_columns(),
                    (index - self.start) / self.horizontal_columns(),
                )
            }
        } else {
            (0, index - self.start)
        }
    }
    pub(super) fn height(&self) -> f32 {
        let lines = self.visible_rows;
        let rows = if self.items.is_empty() {
            0.0
        } else {
            lines as f32 * self.row + lines.saturating_sub(1) as f32 * 2.0 * self.size as f32 / 16.0
        };
        // A reading row alone gets the same room below as above, so its text sits in the middle.
        let bottom = if self.items.is_empty() {
            READING_TOP
        } else {
            5.0
        };
        self.top() + rows + bottom * self.size as f32 / 16.0
    }
    pub(super) fn fit_view(&mut self, selected: Option<usize>) -> f32 {
        let ratio = self.size as f32 / 16.0;
        let count = self.items.len();
        if count == 0 {
            self.start = 0;
            self.end = 0;
            self.visible_rows = 0;
            return 0.0;
        }
        let gap = 2.0 * ratio;
        let rows = (self.work_height - self.top() - 5.0 * ratio + gap) / (self.row + gap);
        let vertical = self.vertical_order();
        let logical_columns = if vertical {
            1
        } else {
            self.horizontal_columns()
        };
        (self.start, self.end, self.visible_rows) = grid_window(
            count,
            selected,
            self.start,
            rows.max(1.0) as usize,
            logical_columns,
        );
        if self.state.columns == 0 && vertical {
            self.end = (self.start + self.visible_rows).min(count);
        }
        let columns = if vertical {
            self.end.div_ceil(COLUMN_ROWS) - self.start / COLUMN_ROWS
        } else {
            logical_columns.min(self.end - self.start)
        };
        let minimum = if self.state.columns == 0 && vertical {
            112.0 * ratio
        } else {
            0.0
        };
        let mut widths = vec![minimum; columns];
        // Number, Tab hint and padding keep their width; only the words shrink.
        let mut fixed = vec![0.0f32; columns];
        for i in self.start..self.end {
            if !self.visible_index(i) {
                continue;
            }
            let col = self.cell(i).0;
            let item = &self.items[i];
            widths[col] = widths[col].max(item.natural);
            fixed[col] = fixed[col].max(item.natural - item.word_width);
        }
        let gaps = (columns - 1) as f32 * gap;
        let natural = widths.iter().sum::<f32>();
        let available = (self.work_width - 10.0 * ratio - gaps).max(1.0);
        let fixed_total = fixed.iter().sum::<f32>();
        let column_widths: Vec<f32> = if natural <= available {
            widths
        } else if fixed_total < available {
            let words = (natural - fixed_total).max(1.0);
            let scale = (available - fixed_total) / words;
            widths
                .iter()
                .zip(&fixed)
                .map(|(width, fixed)| fixed + (width - fixed).max(0.0) * scale)
                .collect()
        } else {
            // Not even the numbers fit: shrink everything evenly, as before.
            widths
                .iter()
                .map(|width| width * available / natural)
                .collect()
        };
        for i in self.start..self.end {
            if !self.visible_index(i) {
                continue;
            }
            self.items[i].width = column_widths[self.cell(i).0];
        }
        (column_widths.iter().sum::<f32>() + gaps + 10.0 * ratio).min(self.work_width)
    }
    /// Left edge, top and width of candidate `i` inside the panel.
    pub(super) fn slot(&self, i: usize) -> (f32, f32, f32) {
        let ratio = self.size as f32 / 16.0;
        let mut x = 5.0 * ratio;
        let column = self.cell(i).0;
        for col in 0..column {
            let first = if self.state.columns > 0 && self.vertical_order() {
                (self.start / COLUMN_ROWS + col) * COLUMN_ROWS + self.start % COLUMN_ROWS
            } else {
                self.start + col
            };
            x += self.items[first].width + 2.0 * ratio;
        }
        (x, self.row_top(i), self.items[i].width)
    }
    /// The highlight where it is drawn now: gliding toward the selected candidate or resting on it.
    pub(super) fn highlight(&self) -> Option<(f32, f32, f32)> {
        let selected = self.state.selected.filter(|&i| self.visible_index(i))?;
        let to = self.slot(selected);
        let Some((start, from)) = self.glide else {
            return Some(to);
        };
        let Some(t) = progress(Some(start), GLIDE_MS, GLIDE) else {
            return Some(to);
        };
        let mix = |a: f32, b: f32| a + (b - a) * t;
        Some((mix(from.0, to.0), mix(from.1, to.1), mix(from.2, to.2)))
    }
    pub(super) fn moving(&self) -> bool {
        progress(self.opened, NORMAL_MS as f32, SPRING).is_some()
            || progress(self.glide.map(|g| g.0), GLIDE_MS, GLIDE).is_some()
            || progress(self.morph.map(|m| m.0), MORPH_MS, GLIDE).is_some()
    }
    /// The panel as drawn now: its size in DIPs and its top-left in physical pixels, gliding toward where it rests.
    pub(super) fn view(&self) -> ((f32, f32), (i32, i32)) {
        let Some((start, size, origin)) = self.morph else {
            return (self.panel, self.origin);
        };
        let Some(t) = progress(Some(start), MORPH_MS, GLIDE) else {
            return (self.panel, self.origin);
        };
        let mix = |a: f32, b: f32| a + (b - a) * t;
        let place = |a: i32, b: i32| mix(a as f32, b as f32).round() as i32;
        (
            (mix(size.0, self.panel.0), mix(size.1, self.panel.1)),
            (
                place(origin.0, self.origin.0),
                place(origin.1, self.origin.1),
            ),
        )
    }
    pub(super) unsafe fn animate(&self) {
        if self.opened.is_some() || self.glide.is_some() || self.morph.is_some() {
            SetTimer(Some(self.window), TIMER, 8, None);
        }
    }
    /// The window rectangle (x, y, width, height) for a panel of `panel` DIPs whose top-left is `x, y`, in physical pixels.
    pub(super) fn frame(&self, panel: (f32, f32), x: i32, y: i32) -> (i32, i32, i32, i32) {
        let (side, top) = (
            (SIDE * self.scale).round() as i32,
            (TOP * self.scale).round() as i32,
        );
        let width = (panel.0 * self.scale).ceil() as i32 + 2 * side;
        let height = ((panel.1 + TOP + BOTTOM) * self.scale).ceil() as i32;
        (x - side, y - top, width, height)
    }
}
