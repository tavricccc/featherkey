//! What the panel shows and how keys and clicks change it, without any window.
use shanjie_shell::panel::{self, EntryRef, Side};

pub(super) const COLUMNS: usize = 10;
pub(super) const ROWS: usize = 6;
/// The longest search, in keys.
const LONGEST_SEARCH: usize = 40;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Key {
    /// The key's unshifted character, for the search.
    Type(char),
    Erase,
    Escape,
    /// Types the selected entry; the panel stays open for the next one unless `close`.
    Pick {
        close: bool,
    },
    Left,
    Right,
    Up,
    Down,
    /// A screenful up or down.
    Screen {
        down: bool,
    },
    /// The next or previous page.
    Page {
        forward: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Hit {
    Search,
    Side(Side),
    /// 0 is the recently used page.
    Page(usize),
    Entry(usize),
}

pub(super) enum Outcome {
    Nothing,
    Redraw,
    Insert { entry: EntryRef, close: bool },
    Close,
}

pub(super) struct Model {
    pub side: Side,
    pub page: usize,
    /// The typed keys, and how the box shows them.
    pub query: String,
    pub label: String,
    /// An entry was typed since the search last changed: the next key starts another search.
    used: bool,
    pub shown: Vec<EntryRef>,
    pub selected: usize,
    /// First row on screen.
    pub top: usize,
    /// Whether keys go to the panel; clicking an entry hands them back to the app.
    pub armed: bool,
    pub recent: Vec<EntryRef>,
    pub recent_changed: bool,
    drawable: Box<dyn Fn(EntryRef) -> bool>,
}

impl Model {
    /// `drawable` tells which entries this computer's fonts can show.
    pub fn new(side: Side, recent: Vec<EntryRef>, drawable: Box<dyn Fn(EntryRef) -> bool>) -> Self {
        let mut model = Self {
            side,
            page: 0,
            query: String::new(),
            label: String::new(),
            used: false,
            shown: Vec::new(),
            selected: 0,
            top: 0,
            armed: true,
            recent,
            recent_changed: false,
            drawable,
        };
        model.show_side(side);
        model
    }

    /// Shows the side's recently used page, or its first page before anything was used.
    pub fn show_side(&mut self, side: Side) {
        self.side = side;
        let used = self.recent.iter().any(|e| e.side == side);
        self.show_page(if used { 0 } else { 1 });
    }

    fn show_page(&mut self, page: usize) {
        self.page = page;
        self.query.clear();
        self.refresh();
    }

    fn refresh(&mut self) {
        self.used = false;
        let side = self.side;
        let mut entries = if !self.query.is_empty() {
            let found = panel::search(&self.query, side);
            self.label = found.label;
            found.entries
        } else {
            self.label.clear();
            match self.page {
                0 => self
                    .recent
                    .iter()
                    .copied()
                    .filter(|e| e.side == side)
                    .collect(),
                page => side.entries(page - 1),
            }
        };
        entries.retain(|e| (self.drawable)(e));
        self.shown = entries;
        self.selected = 0;
        self.top = 0;
    }

    pub fn page_count(&self) -> usize {
        self.side.page_names().len() + 1
    }

    pub fn rows(&self) -> usize {
        self.shown.len().div_ceil(COLUMNS)
    }

    pub fn chosen(&self) -> Option<EntryRef> {
        self.shown.get(self.selected).copied()
    }

    fn select(&mut self, index: usize) -> Outcome {
        self.selected = index.min(self.shown.len().saturating_sub(1));
        let row = self.selected / COLUMNS;
        self.top = self.top.clamp((row + 1).saturating_sub(ROWS), row);
        Outcome::Redraw
    }

    /// Scrolls by whole rows; the selection stays with its entry.
    pub fn scroll(&mut self, rows: i32) -> bool {
        let last = self.rows().saturating_sub(ROWS);
        let top = self.top.saturating_add_signed(rows as isize).min(last);
        std::mem::replace(&mut self.top, top) != top
    }

    pub fn key(&mut self, key: Key) -> Outcome {
        let at = self.selected;
        match key {
            Key::Type(c) => {
                if self.used && c != ' ' {
                    self.query.clear();
                }
                if self.query.len() < LONGEST_SEARCH && !(self.query.is_empty() && c == ' ') {
                    self.query.push(c);
                    self.refresh();
                }
                Outcome::Redraw
            }
            Key::Erase => {
                self.query.pop();
                self.refresh();
                Outcome::Redraw
            }
            Key::Escape if self.armed && !self.used && !self.query.is_empty() => {
                self.show_page(self.page);
                Outcome::Redraw
            }
            Key::Escape => Outcome::Close,
            Key::Pick { close } => self.insert(at, close),
            Key::Left => self.select(at.saturating_sub(1)),
            Key::Right => self.select(at + 1),
            Key::Up if at < COLUMNS => Outcome::Nothing,
            Key::Up => self.select(at - COLUMNS),
            Key::Down if at / COLUMNS + 1 >= self.rows() => Outcome::Nothing,
            Key::Down => self.select(at + COLUMNS),
            Key::Screen { down: false } => self.select(at.saturating_sub(COLUMNS * ROWS)),
            Key::Screen { down: true } => self.select(at + COLUMNS * ROWS),
            Key::Page { forward } => {
                let (count, step) = (self.page_count(), if forward { 1 } else { -1 });
                self.show_page((self.page as isize + step).rem_euclid(count as isize) as usize);
                Outcome::Redraw
            }
        }
    }

    pub fn click(&mut self, hit: Hit) -> Outcome {
        match hit {
            Hit::Search => self.armed = true,
            Hit::Side(side) if side != self.side => self.show_side(side),
            Hit::Side(_) => return Outcome::Nothing,
            Hit::Page(page) => self.show_page(page),
            Hit::Entry(index) => {
                self.armed = false;
                self.selected = index;
                return self.insert(index, false);
            }
        }
        Outcome::Redraw
    }

    /// The recently used page keeps its order until it is shown again, so it does not move under repeated clicks.
    fn insert(&mut self, index: usize, close: bool) -> Outcome {
        let Some(&entry) = self.shown.get(index) else {
            return Outcome::Nothing;
        };
        panel::remember(&mut self.recent, entry);
        self.recent_changed = true;
        self.used = true;
        Outcome::Insert { entry, close }
    }
}
