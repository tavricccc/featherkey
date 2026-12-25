//! The symbol and emoji panel: search by Zhuyin or English, or pick from a page, and the entry is typed into the
//! focused app. The app keeps focus; the text service hands the panel its keys while `armed`, and the panel closes
//! when another app or another place in this one is clicked.
mod fonts;
mod frame;
mod layout;
mod model;
mod paint;
mod pictures;
#[cfg(test)]
mod tests;
mod watch;
mod window;

pub(crate) use model::Key;
use model::{Hit, Model, Outcome, COLUMNS, ROWS};
pub(crate) use pictures::Kept;
use shanjie_shell::{
    appearance::Animation,
    panel::{self, EntryRef, Side},
};
use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::Rc,
    time::Instant,
};
use windows::{
    core::*,
    Win32::{Foundation::*, UI::WindowsAndMessaging::*},
};

/// What the panel needs from the text service.
pub(crate) struct Options {
    pub owner: Option<HWND>,
    /// The caret, or the point the panel was opened from, in screen pixels.
    pub near: RECT,
    pub side: Side,
    pub palette: crate::candidate::Palette,
    pub animation: Animation,
    /// Where the recently used list is kept; without it the list lasts as long as the panel.
    pub recent_file: Option<PathBuf>,
    /// Whether what is picked may be remembered; a private field's is not.
    pub remember: bool,
    /// Emoji pictures of earlier panels.
    pub kept: Kept,
    pub pick: Box<dyn Fn(&'static str)>,
}

struct State {
    model: RefCell<Model>,
    painter: paint::Painter,
    scale: Cell<f32>,
    hover: Cell<Option<Hit>>,
    pressed: Cell<Option<Hit>>,
    wheel: Cell<i32>,
    animated: bool,
    opened: Cell<Option<Instant>>,
    /// Where the highlight glides from and since when.
    glide: Cell<Option<(Instant, (f32, f32))>>,
    buffer: RefCell<Option<crate::candidate::buffer::Buffer>>,
    /// The panel is done, though its window goes only with the next message.
    closing: Cell<bool>,
    recent_file: Option<PathBuf>,
    pick: Box<dyn Fn(&'static str)>,
    _count: crate::tsf::Count,
}

impl State {
    /// Where the highlight rests, unless the chosen entry is scrolled away.
    fn resting(&self) -> Option<(f32, f32)> {
        let model = self.model.borrow();
        let place = model.selected.checked_sub(model.top * COLUMNS)?;
        (place < COLUMNS * ROWS && !model.shown.is_empty()).then(|| {
            let (left, top, ..) = layout::cell(place);
            (left, top)
        })
    }

    fn highlight(&self) -> Option<(f32, f32)> {
        let to = self.resting()?;
        let Some((start, from)) = self.glide.get() else {
            return Some(to);
        };
        let Some(t) = frame::glide(start) else {
            return Some(to);
        };
        Some((from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t))
    }

    /// Applies a change of the model and what follows from it.
    fn act(&self, window: HWND, change: impl FnOnce(&mut Model) -> Outcome) {
        let (from, before) = (self.highlight(), self.page_shown());
        let outcome = change(&mut self.model.borrow_mut());
        match outcome {
            Outcome::Nothing => return,
            Outcome::Insert { entry, close } => {
                // The text goes in before the panel closes: the edit needs this app's focus, which closing keeps.
                (self.pick)(entry.text);
                if close {
                    self.close(window);
                }
            }
            Outcome::Close => self.close(window),
            Outcome::Redraw => {}
        }
        let moved = self.resting() != from && before == self.page_shown();
        self.glide.set(
            from.filter(|_| self.animated && moved)
                .map(|from| (Instant::now(), from)),
        );
        frame::redraw(self, window);
    }

    fn close(&self, window: HWND) {
        self.closing.set(true);
        watch::close(window);
    }

    /// Identifies the entries on screen: the highlight only glides among the same ones.
    fn page_shown(&self) -> (Side, usize, String, usize) {
        let model = self.model.borrow();
        (model.side, model.page, model.query.clone(), model.top)
    }

    fn save(&self) {
        let model = self.model.borrow();
        let Some(file) = self.recent_file.as_ref().filter(|_| model.recent_changed) else {
            return;
        };
        if let Err(error) = std::fs::write(file, panel::format_recent(&model.recent)) {
            crate::runtime_log::io("symbols.save", &error);
        }
    }
}

fn load_recent(file: Option<&PathBuf>) -> Vec<EntryRef> {
    match file.map(std::fs::read_to_string) {
        Some(Ok(text)) => panel::parse_recent(&text),
        Some(Err(error)) if error.kind() != std::io::ErrorKind::NotFound => {
            crate::runtime_log::io("symbols.load", &error);
            Vec::new()
        }
        _ => Vec::new(),
    }
}

pub(crate) struct SymbolPanel {
    window: HWND,
    state: Rc<State>,
}

impl SymbolPanel {
    /// Opens the panel; `pick` runs on this thread with the text of each chosen entry.
    ///
    /// # Safety
    /// Call on a thread with a message loop; the panel lives on that thread.
    pub(crate) unsafe fn open(options: Options) -> Result<Self> {
        let fonts = Rc::new(fonts::Fonts::new()?);
        let known = fonts.clone();
        let recent = load_recent(options.recent_file.as_ref());
        let animated = crate::candidate::animation::animated(options.animation);
        let state = Rc::new(State {
            model: RefCell::new(Model::new(
                options.side,
                recent,
                Box::new(move |entry| known.drawable(entry)),
            )),
            painter: paint::Painter::new(fonts, options.palette, options.kept)?,
            scale: Cell::new(1.0),
            hover: Cell::new(None),
            pressed: Cell::new(None),
            wheel: Cell::new(0),
            animated,
            opened: Cell::new(animated.then(Instant::now)),
            glide: Cell::new(None),
            buffer: RefCell::new(None),
            closing: Cell::new(false),
            recent_file: options.recent_file.filter(|_| options.remember),
            pick: options.pick,
            _count: crate::tsf::Count::new(),
        });
        let window = window::create(state.clone(), options.owner, options.near)?;
        Ok(Self { window, state })
    }

    pub(crate) fn alive(&self) -> bool {
        !self.state.closing.get() && self.window_exists()
    }

    fn window_exists(&self) -> bool {
        // SAFETY: Read-only window validity query.
        unsafe { IsWindow(Some(self.window)).as_bool() }
    }

    /// Whether the keyboard belongs to the panel.
    fn armed(&self) -> bool {
        self.alive() && self.state.model.borrow().armed
    }

    /// Whether the panel takes the key: every search key while it has the keyboard, and Esc as long as it is open.
    pub(crate) fn takes(&self, key: Key) -> bool {
        self.armed() || (self.alive() && key == Key::Escape)
    }

    pub(crate) fn key(&self, key: Key) {
        self.state.act(self.window, |model| model.key(key));
    }

    /// The panel's shortcut while it is open: shows the other side, or closes the side already shown.
    pub(crate) fn toggle(&self, side: Side) {
        self.state.act(self.window, |model| {
            if model.side == side {
                return Outcome::Close;
            }
            model.show_side(side);
            model.armed = true;
            Outcome::Redraw
        });
    }
}

impl Drop for SymbolPanel {
    fn drop(&mut self) {
        if self.window_exists() {
            // SAFETY: The panel window belongs to this thread.
            unsafe {
                let _ = DestroyWindow(self.window);
            }
        }
    }
}
