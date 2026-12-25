//! Where everything is, in DIPs from the panel's top-left corner.
use super::model::{Hit, COLUMNS, ROWS};
use shanjie_shell::panel::Side;

/// Left, top, right, bottom.
pub(super) type Area = (f32, f32, f32, f32);

const PAD: f32 = 10.0;
pub(super) const CELL: f32 = 36.0;
const HEAD: f32 = 32.0;
const TABS: f32 = 30.0;
const GAP: f32 = 6.0;
const FOOT: f32 = 26.0;
/// Room for the scroll mark right of the grid.
const SCROLL: f32 = 6.0;
const SIDE_WIDTH: f32 = 52.0;

pub(super) const WIDTH: f32 = 2.0 * PAD + CELL * COLUMNS as f32;
const TABS_TOP: f32 = PAD + HEAD + GAP;
const GRID_TOP: f32 = TABS_TOP + TABS + GAP;
const GRID_BOTTOM: f32 = GRID_TOP + CELL * ROWS as f32;
pub(super) const HEIGHT: f32 = GRID_BOTTOM + FOOT + GAP;

pub(super) const SEARCH: Area = (PAD, PAD, WIDTH - PAD - 2.0 * SIDE_WIDTH - GAP, PAD + HEAD);
pub(super) const GRID: Area = (PAD, GRID_TOP, WIDTH - PAD, GRID_BOTTOM);
pub(super) const STATUS: Area = (
    PAD + GAP,
    GRID_BOTTOM + GAP / 2.0,
    WIDTH - PAD - GAP,
    GRID_BOTTOM + GAP / 2.0 + FOOT,
);

pub(super) fn side(side: Side) -> Area {
    let left = WIDTH - PAD - SIDE_WIDTH * if side == Side::Emoji { 2.0 } else { 1.0 };
    (left, PAD, left + SIDE_WIDTH, PAD + HEAD)
}

pub(super) fn tab(page: usize, count: usize) -> Area {
    let width = (WIDTH - 2.0 * PAD) / count as f32;
    let left = PAD + width * page as f32;
    (left, TABS_TOP, left + width, TABS_TOP + TABS)
}

/// The cell of the entry `place` cells after the first one on screen.
pub(super) fn cell(place: usize) -> Area {
    let (left, top) = (
        PAD + CELL * (place % COLUMNS) as f32,
        GRID_TOP + CELL * (place / COLUMNS) as f32,
    );
    (left, top, left + CELL, top + CELL)
}

/// The scroll mark for `rows` rows scrolled to `top`, when they do not all fit.
pub(super) fn scroll_mark(top: usize, rows: usize) -> Option<Area> {
    (rows > ROWS).then(|| {
        let track = GRID_BOTTOM - GRID_TOP;
        let height = (track * ROWS as f32 / rows as f32).max(24.0);
        let y = GRID_TOP + (track - height) * top as f32 / (rows - ROWS) as f32;
        (WIDTH - SCROLL, y, WIDTH - SCROLL + 3.0, y + height)
    })
}

fn inside((left, top, right, bottom): Area, (x, y): (f32, f32)) -> bool {
    (left..right).contains(&x) && (top..bottom).contains(&y)
}

/// What is at `at`, with `pages` tabs and `count` entries scrolled to row `top`.
pub(super) fn hit(at: (f32, f32), pages: usize, top: usize, count: usize) -> Option<Hit> {
    if inside(SEARCH, at) {
        return Some(Hit::Search);
    }
    if let Some(side) = [Side::Emoji, Side::Symbols]
        .into_iter()
        .find(|&s| inside(side(s), at))
    {
        return Some(Hit::Side(side));
    }
    if let Some(page) = (0..pages).find(|&page| inside(tab(page, pages), at)) {
        return Some(Hit::Page(page));
    }
    (0..COLUMNS * ROWS)
        .find(|&place| inside(cell(place), at))
        .map(|place| top * COLUMNS + place)
        .filter(|&index| index < count)
        .map(Hit::Entry)
}
