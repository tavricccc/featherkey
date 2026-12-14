//! Opens the symbol panel and types the symbols it hands back into the focused document.
use super::service::Data;
use crate::symbol_panel::SymbolPanel;
use std::rc::Rc;
use windows::Win32::{
    Foundation::POINT,
    UI::{TextServices::*, WindowsAndMessaging::GetCursorPos},
};

const RECENT_FILE: &str = "recent-symbols.txt";

impl Data {
    pub(super) fn open_symbols(self: &Rc<Self>) {
        if let Some(panel) = self.symbol_panel.borrow().as_ref().filter(|p| p.alive()) {
            panel.raise();
            return;
        }
        let prefs = self.menu_prefs();
        let theme = prefs.number("appearance", "theme", 0);
        let appearance = crate::appearance::Appearance::from_document(&prefs);
        // A remote profile belongs to the broker; keep the recent list for this session only.
        let recent_file = (!crate::profile::uses_remote_profile())
            .then(|| crate::profile::folder().join(RECENT_FILE));
        let data = Rc::downgrade(self);
        let pick = Box::new(move |symbol| {
            if let Some(data) = data.upgrade() {
                data.insert_symbol(symbol);
            }
        });
        let mut near = POINT::default();
        let opened = crate::candidate::Palette::with(theme, appearance).and_then(|palette| {
            // SAFETY: Runs on this TSF thread, which pumps messages for the panel it owns.
            unsafe {
                let _ = GetCursorPos(&mut near);
                SymbolPanel::open(self.popup_owner_hwnd(), near, &palette, recent_file, pick)
            }
        });
        match opened {
            Ok(panel) => *self.symbol_panel.borrow_mut() = Some(panel),
            Err(error) => {
                crate::runtime_log::io("symbols.open", &std::io::Error::other(error.to_string()))
            }
        }
    }

    pub(super) fn close_symbols(&self) {
        let panel = self.symbol_panel.borrow_mut().take();
        drop(panel);
    }

    /// Commits any composition and the symbol, as typing the symbol would.
    fn insert_symbol(self: &Rc<Self>, symbol: char) {
        let thread = self.state.try_borrow().ok().and_then(|s| s.thread.clone());
        // SAFETY: Querying focus/top context on the owning TSF STA thread with no RefCell borrow held.
        let Some(context) = thread.and_then(|t| unsafe { t.GetFocus().ok()?.GetTop().ok() }) else {
            return;
        };
        if self.watch(&context).is_err() {
            return;
        }
        let data = self.clone();
        let target = context.clone();
        let _ = self.request(
            &context,
            TF_ES_READWRITE | TF_ES_ASYNCDONTCARE,
            move |cookie| data.commit_ascii(&target, cookie, symbol).map(|_| ()),
        );
    }
}
