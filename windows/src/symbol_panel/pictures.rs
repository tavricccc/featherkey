//! Emoji pictures. Direct2D needs milliseconds for each, so a screenful is drawn on worker threads while the panel is
//! already open, and kept for the next time it opens.
use super::fonts::{Fonts, Style};
use crate::candidate::raster::{Canvas, Pen, Text};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError},
    thread::JoinHandle,
};
use windows::{
    core::{ComObject, Result},
    Win32::{
        Foundation::{HWND, LPARAM, WPARAM},
        Graphics::Direct2D::Common::D2D1_COLOR_F,
        UI::WindowsAndMessaging::{PostMessageW, WM_APP},
    },
};

/// Posted to the panel's window when pictures are ready to be collected.
pub(super) const READY: u32 = WM_APP + 2;
const WORKERS: usize = 3;
/// Pictures kept, about six screens.
const KEPT: usize = 400;
/// The square a picture is drawn in, in DIPs; the widest emoji fit.
pub(super) const SQUARE: f32 = 30.0;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct Picture {
    text: &'static str,
    style: Style,
    scale: u32,
    /// The text colour: older emoji fonts draw outlines in it.
    ink: [u32; 4],
}

impl Picture {
    pub fn new(text: &'static str, style: Style, scale: f32, ink: D2D1_COLOR_F) -> Self {
        Self {
            text,
            style,
            scale: scale.to_bits(),
            ink: [ink.r, ink.g, ink.b, ink.a].map(f32::to_bits),
        }
    }

    /// The width and height of the square picture, in pixels.
    pub fn side(&self) -> i32 {
        (SQUARE * f32::from_bits(self.scale)).ceil() as i32
    }

    fn draw(&self, fonts: &Fonts, text: &ComObject<Text>) -> Result<Vec<u32>> {
        let side = self.side();
        let mut pixels = vec![0; (side * side) as usize];
        let mut canvas = Canvas::new(&mut pixels, side as usize, side, side);
        let [r, g, b, a] = self.ink.map(f32::from_bits);
        let color = D2D1_COLOR_F { r, g, b, a };
        let mut pen = Pen {
            clip: canvas.bounds(),
            color,
            effect: color,
            scale: f32::from_bits(self.scale),
            origin: (0.0, 0.0),
            canvas: &mut canvas,
        };
        let piece = fonts.piece(self.style, self.text)?;
        let (x, y) = ((SQUARE - piece.width) / 2.0, SQUARE / 2.0 - piece.middle);
        Text::draw(text, &piece.layout, &mut pen, x, y)?;
        Ok(pixels)
    }
}

/// Finished pictures, which outlive the panel.
#[derive(Clone, Default)]
pub(crate) struct Kept(Rc<RefCell<Drawn>>);

#[derive(Default)]
struct Drawn {
    /// The pixels of each, and the frame it was last in.
    pictures: HashMap<Picture, (u64, Vec<u32>)>,
    frame: u64,
}

#[derive(Default)]
struct Jobs {
    /// Last one first.
    wanted: Vec<Picture>,
    drawing: Vec<Picture>,
    done: Vec<(Picture, Vec<u32>)>,
    stop: bool,
}

#[derive(Default)]
struct Shared(Mutex<Jobs>, Condvar);

impl Shared {
    fn jobs(&self) -> MutexGuard<'_, Jobs> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub(super) struct Pictures {
    kept: Kept,
    shared: Arc<Shared>,
    workers: RefCell<Vec<JoinHandle<()>>>,
    /// What the frame being drawn has no picture for.
    missing: RefCell<Vec<Picture>>,
    started: Cell<bool>,
}

impl Pictures {
    pub fn new(kept: Kept) -> Self {
        Self {
            kept,
            shared: Default::default(),
            workers: Default::default(),
            missing: Default::default(),
            started: Cell::new(false),
        }
    }

    /// Hands the picture to `blend`, or notes that it is missing.
    pub fn show(&self, picture: Picture, blend: impl FnOnce(&[u32])) {
        let mut kept = self.kept.0.borrow_mut();
        let frame = kept.frame;
        match kept.pictures.get_mut(&picture) {
            Some((last, pixels)) => {
                *last = frame;
                blend(pixels);
            }
            None => self.missing.borrow_mut().push(picture),
        }
    }

    /// After a frame: has the workers draw what it missed, and nothing an earlier one did.
    pub fn request(&self, window: HWND) {
        let mut missing = self.missing.take();
        let mut jobs = self.shared.jobs();
        missing.retain(|p| !jobs.drawing.contains(p) && jobs.done.iter().all(|(d, _)| d != p));
        missing.reverse();
        let work = !missing.is_empty();
        jobs.wanted = missing;
        drop(jobs);
        if work {
            if !self.started.replace(true) {
                self.start(window);
            }
            self.shared.1.notify_all();
        }
    }

    /// Before a frame.
    pub fn begin(&self) {
        self.kept.0.borrow_mut().frame += 1;
        self.missing.borrow_mut().clear();
    }

    /// Takes over what the workers finished.
    pub fn collect(&self) {
        let done = std::mem::take(&mut self.shared.jobs().done);
        let mut kept = self.kept.0.borrow_mut();
        let frame = kept.frame;
        for (picture, pixels) in done {
            kept.pictures.insert(picture, (frame, pixels));
        }
        let excess = kept.pictures.len().saturating_sub(KEPT);
        if excess > 0 {
            let mut used: Vec<_> = kept
                .pictures
                .iter()
                .map(|(p, (last, _))| (*last, *p))
                .collect();
            used.sort_unstable_by_key(|(last, _)| *last);
            for (_, picture) in &used[..excess] {
                kept.pictures.remove(picture);
            }
        }
    }

    fn start(&self, window: HWND) {
        let count = std::thread::available_parallelism().map_or(1, |n| n.get() - 1);
        let window = window.0 as isize;
        let mut workers = self.workers.borrow_mut();
        for _ in 0..count.clamp(1, WORKERS) {
            let shared = self.shared.clone();
            let worker = std::thread::Builder::new()
                .name("Featherkey emoji pictures".into())
                .spawn(move || {
                    if let Err(error) = work(&shared, window) {
                        let error = std::io::Error::other(error.to_string());
                        crate::runtime_log::io("symbols.picture", &error);
                    }
                });
            match worker {
                Ok(worker) => workers.push(worker),
                Err(error) => crate::runtime_log::io("symbols.worker", &error),
            }
        }
    }

    /// Ends the workers; each first finishes the picture it is drawing, a few milliseconds.
    pub fn stop(&self) {
        self.shared.jobs().stop = true;
        self.shared.1.notify_all();
        for worker in self.workers.take() {
            // A worker that panicked has already ended.
            let _ = worker.join();
        }
    }
}

impl Drop for Pictures {
    fn drop(&mut self) {
        self.stop();
    }
}

fn work(shared: &Shared, window: isize) -> Result<()> {
    let fonts = Fonts::new()?;
    let text = Text::new(&fonts.factory)?;
    let mut jobs = shared.jobs();
    loop {
        if jobs.stop {
            return Ok(());
        }
        let Some(picture) = jobs.wanted.pop() else {
            jobs = shared.1.wait(jobs).unwrap_or_else(PoisonError::into_inner);
            continue;
        };
        jobs.drawing.push(picture);
        drop(jobs);
        // One that cannot be drawn stays blank instead of being tried in every frame.
        let pixels = picture.draw(&fonts, &text).unwrap_or_else(|error| {
            let error = std::io::Error::other(error.to_string());
            crate::runtime_log::io("symbols.picture", &error);
            vec![0; (picture.side() * picture.side()) as usize]
        });
        jobs = shared.jobs();
        jobs.drawing.retain(|p| *p != picture);
        let first = jobs.done.is_empty();
        jobs.done.push((picture, pixels));
        if first {
            // SAFETY: Posting to the panel's window from another thread; one that is gone only fails.
            let _ = unsafe { PostMessageW(Some(HWND(window as _)), READY, WPARAM(0), LPARAM(0)) };
        }
    }
}
