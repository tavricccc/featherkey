//! Symbol panel geometry in 96-DPI pixels: a header, the page list on the left, the symbol grid and a status line.
use shanjie_shell::symbols::PAGE_CAPACITY;

pub(super) const PAD: i32 = 12;
pub(super) const HEADER: i32 = 44;
pub(super) const LIST_WIDTH: i32 = 128;
pub(super) const ROW: i32 = 30;
pub(super) const GAP: i32 = 10;
pub(super) const COLUMNS: i32 = 10;
pub(super) const CELL: i32 = 40;
pub(super) const STATUS: i32 = 32;
/// The recent page plus every catalog page.
pub(super) const PAGES: i32 = shanjie_shell::symbols::CATEGORIES.len() as i32 + 1;
const GRID_LEFT: i32 = PAD + LIST_WIDTH + GAP;
const BODY: i32 = PAGES * ROW;
pub(super) const WIDTH: i32 = GRID_LEFT + COLUMNS * CELL + PAD;
pub(super) const HEIGHT: i32 = HEADER + BODY + STATUS + PAD / 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Hit {
    Close,
    Page(usize),
    Symbol(usize),
}

/// `(left, top, right, bottom)`.
pub(super) type Rect = (i32, i32, i32, i32);

pub(super) fn close() -> Rect {
    (
        WIDTH - PAD - 32,
        (HEADER - 32) / 2,
        WIDTH - PAD,
        (HEADER + 32) / 2,
    )
}

pub(super) fn title() -> Rect {
    (PAD + 4, 0, WIDTH / 2, HEADER)
}

pub(super) fn page(index: usize) -> Rect {
    let top = HEADER + index as i32 * ROW;
    (PAD, top, PAD + LIST_WIDTH, top + ROW - 2)
}

pub(super) fn symbol(index: usize) -> Rect {
    let (row, column) = (index as i32 / COLUMNS, index as i32 % COLUMNS);
    let (left, top) = (GRID_LEFT + column * CELL, HEADER + row * CELL);
    (left, top, left + CELL, top + CELL)
}

pub(super) fn grid() -> Rect {
    (GRID_LEFT, HEADER, GRID_LEFT + COLUMNS * CELL, HEADER + BODY)
}

pub(super) fn status() -> Rect {
    (
        GRID_LEFT,
        HEADER + BODY,
        WIDTH - PAD,
        HEADER + BODY + STATUS,
    )
}

fn inside((left, top, right, bottom): Rect, x: i32, y: i32) -> bool {
    x >= left && x < right && y >= top && y < bottom
}

/// What lies under a 96-DPI point when the shown page has `symbols` entries.
pub(super) fn hit(x: i32, y: i32, symbols: usize) -> Option<Hit> {
    if inside(close(), x, y) {
        return Some(Hit::Close);
    }
    if let Some(index) = (0..PAGES as usize).find(|&i| inside(page(i), x, y)) {
        return Some(Hit::Page(index));
    }
    (0..symbols.min(PAGE_CAPACITY))
        .find(|&i| inside(symbol(i), x, y))
        .map(Hit::Symbol)
}

/// The header drags the panel, except under the close button.
pub(super) fn drags(x: i32, y: i32) -> bool {
    (0..HEADER).contains(&y) && !inside(close(), x, y)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn center((left, top, right, bottom): Rect) -> (i32, i32) {
        ((left + right) / 2, (top + bottom) / 2)
    }

    #[test]
    fn every_target_is_hit_at_its_center_and_the_full_grid_fits_the_body() {
        let (x, y) = center(close());
        assert_eq!(hit(x, y, 0), Some(Hit::Close));
        assert!(!drags(x, y) && drags(PAD + 20, HEADER / 2));
        for index in 0..PAGES as usize {
            let (x, y) = center(page(index));
            assert_eq!(hit(x, y, PAGE_CAPACITY), Some(Hit::Page(index)));
        }
        for index in 0..PAGE_CAPACITY {
            let (x, y) = center(symbol(index));
            assert_eq!(hit(x, y, PAGE_CAPACITY), Some(Hit::Symbol(index)));
            assert_eq!(hit(x, y, index), None, "cells past the page are empty");
        }
        assert!(
            symbol(PAGE_CAPACITY - 1).3 <= grid().3,
            "a full page needs no scrolling"
        );
        assert!(status().3 <= HEIGHT);
    }
}
