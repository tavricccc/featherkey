//! Opens the symbol and emoji panel, hands it its keys and types what it picks into the focused document.
use super::keys::{held, translate, KeyAction};
use super::service::{physical, range, selection, Data};
use crate::symbol_panel::{Key, Options, SymbolPanel};
use shanjie_shell::panel::Side;
use std::rc::Rc;
use windows::{
    core::Result,
    Win32::{
        Foundation::{LPARAM, POINT, RECT, WPARAM},
        UI::{Input::KeyboardAndMouse::*, TextServices::*, WindowsAndMessaging::GetCursorPos},
    },
};

const RECENT_FILE: &str = "recent-symbols.txt";

/// The panel's meaning of a key without Ctrl, Alt or Win.
fn panel_key(vk: WPARAM, shift: bool) -> Option<Key> {
    Some(match VIRTUAL_KEY(vk.0 as u16) {
        VK_BACK => Key::Erase,
        VK_ESCAPE => Key::Escape,
        VK_RETURN => Key::Pick { close: shift },
        VK_LEFT => Key::Left,
        VK_RIGHT => Key::Right,
        VK_UP => Key::Up,
        VK_DOWN => Key::Down,
        VK_PRIOR => Key::Screen { down: false },
        VK_NEXT => Key::Screen { down: true },
        VK_TAB => Key::Page { forward: !shift },
        _ => {
            // SAFETY: Reads the active keyboard layout's unshifted character; no key state changes.
            let c = unsafe { MapVirtualKeyW(vk.0 as u32, MAPVK_VK_TO_CHAR) };
            let c = char::from_u32(c).filter(|c| (' '..='~').contains(c))?;
            Key::Type(c.to_ascii_lowercase())
        }
    })
}

impl Data {
    fn panel(&self) -> Option<Rc<SymbolPanel>> {
        let panel = self.symbol_panel.borrow().clone();
        panel.filter(|p| p.alive())
    }

    fn panel_input(&self, vk: WPARAM) -> Option<(Rc<SymbolPanel>, Key)> {
        let panel = self.panel()?;
        if [VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN]
            .into_iter()
            .any(held)
        {
            return None;
        }
        let key = panel_key(vk, held(VK_SHIFT))?;
        panel.takes(key).then_some((panel, key))
    }

    /// Whether the open panel takes this key instead of the document.
    pub(super) fn panel_takes(&self, vk: WPARAM) -> bool {
        self.panel_input(vk).is_some()
    }

    /// Runs the panel's keys and its shortcut; false leaves the key to the document.
    pub(super) fn panel_key_down(
        self: &Rc<Self>,
        context: &ITfContext,
        vk: WPARAM,
        flags: LPARAM,
    ) -> Result<bool> {
        // No borrow is held while the panel runs: picking an entry edits the document from inside this call.
        if let Some((panel, key)) = self.panel_input(vk) {
            panel.key(key);
            return Ok(true);
        }
        let shortcut = translate(vk, flags)
            .is_some_and(|key| crate::input::symbol_shortcut(key, &self.state.borrow().prefs));
        if !shortcut || !matches!(self.key_action(context, vk, flags)?, KeyAction::Ime) {
            return Ok(false);
        }
        let repeated = flags.0 & (1 << 30) != 0;
        if !repeated {
            self.toggle_panel(Side::Symbols, None);
        }
        Ok(true)
    }

    /// Opens the panel at the mouse, for the menu.
    pub(super) fn open_symbols(self: &Rc<Self>) {
        let mut at = POINT::default();
        // SAFETY: Writes the cursor position to a live local.
        let _ = unsafe { GetCursorPos(&mut at) };
        self.toggle_panel(Side::Symbols, Some(at));
    }

    /// Opens the panel at the caret or at `at`, shows the other side of an open one, or closes it.
    pub(super) fn toggle_panel(self: &Rc<Self>, side: Side, at: Option<POINT>) {
        if let Some(panel) = self.panel() {
            panel.toggle(side);
            return;
        }
        let thread = self.state.try_borrow().ok().and_then(|s| s.thread.clone());
        // SAFETY: Querying focus/top context on the owning TSF STA thread with no RefCell borrow held.
        let Some(context) = thread.and_then(|t| unsafe { t.GetFocus().ok()?.GetTop().ok() }) else {
            return;
        };
        let (data, target) = (self.clone(), context.clone());
        let opened = self.request(&context, TF_ES_READ | TF_ES_ASYNCDONTCARE, move |cookie| {
            // SAFETY: The cookie is valid for this read session on the owning thread.
            let private = unsafe { super::privacy::private_scope(&target, cookie) }.unwrap_or(true);
            let near = at
                .map(|p| RECT {
                    left: p.x,
                    top: p.y,
                    right: p.x,
                    bottom: p.y,
                })
                .or_else(|| caret(&target, cookie));
            data.open_panel(side, near, !private);
            Ok(())
        });
        if let Err(error) = opened {
            crate::runtime_log::io("symbols.request", &std::io::Error::other(error.to_string()));
        }
    }

    fn open_panel(self: &Rc<Self>, side: Side, near: Option<RECT>, remember: bool) {
        let near = near.unwrap_or_else(|| {
            let mut at = POINT::default();
            // SAFETY: Writes the cursor position to a live local.
            let _ = unsafe { GetCursorPos(&mut at) };
            RECT {
                left: at.x,
                top: at.y,
                right: at.x,
                bottom: at.y,
            }
        });
        let prefs = self.menu_prefs();
        let appearance = crate::appearance::Appearance::from_document(&prefs);
        // A remote profile belongs to the broker; keep the recent list for this session only.
        let recent_file = (!crate::profile::uses_remote_profile())
            .then(|| crate::profile::folder().join(RECENT_FILE));
        let data = Rc::downgrade(self);
        let pick = Box::new(move |text| {
            if let Some(data) = data.upgrade() {
                data.insert_symbol(text);
            }
        });
        let theme = prefs.number("appearance", "theme", 0);
        let opened = crate::candidate::Palette::with(theme, appearance).and_then(|palette| {
            // SAFETY: Runs on this TSF thread, which pumps messages for the panel it owns.
            unsafe {
                SymbolPanel::open(Options {
                    owner: self.popup_owner_hwnd(),
                    near,
                    side,
                    palette,
                    animation: appearance.animation,
                    recent_file,
                    remember,
                    kept: self.emoji_pictures.clone(),
                    pick,
                })
            }
        });
        match opened {
            Ok(panel) => {
                let old = self.symbol_panel.borrow_mut().replace(Rc::new(panel));
                drop(old);
            }
            Err(error) => {
                crate::runtime_log::io("symbols.open", &std::io::Error::other(error.to_string()))
            }
        }
    }

    pub(super) fn close_symbols(&self) {
        let panel = self.symbol_panel.borrow_mut().take();
        drop(panel);
    }

    /// Commits any composition and the text, as typing it would.
    fn insert_symbol(self: &Rc<Self>, text: &'static str) {
        let thread = self.state.try_borrow().ok().and_then(|s| s.thread.clone());
        // SAFETY: Querying focus/top context on the owning TSF STA thread with no RefCell borrow held.
        let Some(context) = thread.and_then(|t| unsafe { t.GetFocus().ok()?.GetTop().ok() }) else {
            return;
        };
        let (data, target) = (self.clone(), context.clone());
        // The panel may open before any key of this app has started the engine.
        let inserted = self
            .retry_retirement(&context, false)
            .and_then(|_| self.ensure_engine())
            .and_then(|_| self.watch(&context))
            .and_then(|_| {
                self.request(
                    &context,
                    TF_ES_READWRITE | TF_ES_ASYNCDONTCARE,
                    move |cookie| data.commit_text(&target, cookie, text).map(|_| ()),
                )
            });
        if let Err(error) = inserted {
            crate::runtime_log::io("symbols.insert", &std::io::Error::other(error.to_string()));
        }
    }
}

/// The selection's rectangle in screen pixels, when the app reports one.
fn caret(context: &ITfContext, cookie: u32) -> Option<RECT> {
    // SAFETY: The cookie is valid for the caller's read session; out-parameters are live locals.
    unsafe {
        let selected = range(selection(context, cookie).ok()?);
        let view = context.GetActiveView().ok()?;
        let (mut bounds, mut clipped) = (RECT::default(), Default::default());
        view.GetTextExt(cookie, &selected, &mut bounds, &mut clipped)
            .ok()?;
        let _ = physical(view.GetWnd().unwrap_or_default(), &mut bounds);
        (bounds.bottom > bounds.top).then_some(bounds)
    }
}
