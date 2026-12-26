//! Owned, nonactivating add-word panel rendered with the candidate window's rounded chrome.
use panel::Panel;
use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::Rc,
    sync::atomic::AtomicUsize,
};
use windows::{
    core::*,
    Win32::{Foundation::*, UI::WindowsAndMessaging::*},
};

mod paint;
mod panel;
#[cfg(test)]
mod tests;
mod window;

enum Answer {
    Inspected(
        u64,
        std::result::Result<crate::word_store::Inspection, String>,
    ),
    Saved(std::result::Result<String, String>),
}

const CLOSE: u32 = WM_APP + 201;
const KEY: u32 = WM_APP + 202;
pub(crate) const ROUTE_KEY: u32 = KEY;
const ACTION: u32 = WM_APP + 203;
const THEME: u32 = WM_APP + 204;
const LAYOUT: u32 = WM_APP + 205;
static NEXT_ID: AtomicUsize = AtomicUsize::new(1);

struct Content {
    word: String,
    data: PathBuf,
    theme: u32,
    appearance: crate::appearance::Appearance,
}

struct Control {
    window: Cell<HWND>,
    closing: Cell<bool>,
    window_reference: Cell<bool>,
    id: usize,
    notify: HWND,
    anchor: Cell<RECT>,
    appearance: Cell<crate::appearance::Appearance>,
}

impl Control {
    fn close(&self) {
        if self.closing.replace(true) {
            return;
        }
        // SAFETY: Posts cleanup messages to live handles owned by this thread.
        unsafe {
            if !self.notify.is_invalid() {
                let _ = PostMessageW(
                    Some(self.notify),
                    crate::native::WORD_CLOSED_MESSAGE,
                    WPARAM(self.id),
                    LPARAM(0),
                );
            }
            let hwnd = self.window.get();
            if !hwnd.is_invalid() {
                let _ = RemovePropW(hwnd, w!("Shanjie.AddWord.Active.v1"));
                let _ = PostMessageW(Some(hwnd), CLOSE, WPARAM(0), LPARAM(0));
            }
        }
    }

    fn active(&self) -> bool {
        // SAFETY: Read-only window visibility query.
        !self.closing.get() && unsafe { IsWindowVisible(self.window.get()).as_bool() }
    }
}

pub(crate) struct Popup {
    control: Rc<Control>,
}

struct WindowState {
    panel: RefCell<Panel>,
    control: Rc<Control>,
    _count: crate::tsf::Count,
}

impl Popup {
    pub fn active(&self) -> bool {
        self.control.active()
    }
    pub fn close(&self) {
        self.control.close();
    }
    pub fn id(&self) -> usize {
        self.control.id
    }
    pub fn window(&self) -> HWND {
        self.control.window.get()
    }
    pub fn anchor(&self, rect: RECT) {
        let old = self.control.anchor.get();
        if (old.left, old.top, old.right, old.bottom)
            == (rect.left, rect.top, rect.right, rect.bottom)
        {
            return;
        }
        self.control.anchor.set(rect);
        // SAFETY: Posts a relayout message to our window.
        unsafe {
            let _ = PostMessageW(Some(self.window()), LAYOUT, WPARAM(0), LPARAM(0));
        }
    }
    pub fn contains(&self, hwnd: HWND) -> bool {
        // SAFETY: Read-only ancestor query.
        unsafe { GetAncestor(hwnd, GA_ROOT) == self.control.window.get() }
    }
    pub fn accepts(vk: usize, ctrl: bool, alt: bool, win: bool) -> bool {
        Panel::accepts(vk, ctrl, alt, win)
    }
    pub fn key(&self, vk: usize, ch: Option<char>, ctrl: bool) {
        if vk == 27 {
            self.close();
            return;
        }
        if !self.active() {
            return;
        }
        // SAFETY: Posts a routed key message to our window.
        unsafe {
            let _ = PostMessageW(
                Some(self.control.window.get()),
                KEY,
                WPARAM(vk | ((ctrl as usize) << 16)),
                LPARAM(ch.map_or(0, |c| c as isize + 1)),
            );
        }
    }
    pub fn set_theme(&self, theme: u32) -> Result<()> {
        if self.control.closing.get() {
            return Ok(());
        }
        // SAFETY: Posts a theme update to our window.
        unsafe {
            PostMessageW(
                Some(self.control.window.get()),
                THEME,
                WPARAM(theme as usize),
                LPARAM(0),
            )
        }
    }
    pub fn set_appearance(
        &self,
        theme: u32,
        appearance: crate::appearance::Appearance,
    ) -> Result<()> {
        self.control.appearance.set(appearance);
        self.set_theme(theme)
    }
    /// Opens an add-word popup owned by the TSF host window.
    ///
    /// # Safety
    /// Call on a thread with a message loop; `owner` and `notify` must be valid handles.
    pub unsafe fn open(
        owner: HWND,
        anchor: RECT,
        word: String,
        data: PathBuf,
        theme: u32,
        notify: HWND,
        appearance: crate::appearance::Appearance,
    ) -> Result<Box<Self>> {
        window::open_with(
            owner,
            None,
            anchor,
            Content {
                word,
                data,
                theme,
                appearance,
            },
            notify,
            std::env::var_os("SHANJIE_HEADLESS").is_some(),
        )
    }
    /// Opens an add-word popup owned by the standalone word helper above `source`.
    ///
    /// # Safety
    /// Call on a thread with a message loop; `helper` and `source` must be valid handles.
    pub unsafe fn open_helper(
        helper: HWND,
        source: HWND,
        anchor: RECT,
        word: String,
        data: PathBuf,
        theme: u32,
        appearance: crate::appearance::Appearance,
    ) -> Result<Box<Self>> {
        window::open_with(
            helper,
            Some(source),
            anchor,
            Content {
                word,
                data,
                theme,
                appearance,
            },
            HWND::default(),
            std::env::var_os("SHANJIE_HEADLESS").is_some(),
        )
    }
}

impl Drop for Popup {
    fn drop(&mut self) {
        self.close();
    }
}
