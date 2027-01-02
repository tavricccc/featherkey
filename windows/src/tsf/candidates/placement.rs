//! When the panel is drawn, and where: at the caret the application reports.
use super::*;

impl Candidates {
    pub(in crate::tsf) fn stale(&self) -> bool {
        self.stale.get()
    }
    pub(super) fn present_later(&self) -> bool {
        let window = self.window.get();
        // SAFETY: The message targets this object's own window.
        let posted = !window.is_invalid()
            && unsafe { PostMessageW(Some(window), PRESENT_MESSAGE, WPARAM(0), LPARAM(0)) }.is_ok();
        self.stale.set(posted);
        posted
    }
    /// Places the panel at the caret and draws the current state.
    pub(super) unsafe fn present(
        &self,
        context: &ITfContext,
        cookie: u32,
        range: &ITfRange,
    ) -> Result<()> {
        self.stale.set(false);
        let Some((owner, rect)) =
            self.resolve_caret(context, cookie, range, self.word_offset.get())?
        else {
            return self.show(false);
        };
        self.view.set(owner);
        self.caret.set(rect);
        let shown = self.show(true);
        if let Err(e) = &shown {
            crate::tsf::trace(format_args!("show: {e}"));
        }
        shown
    }
    /// Repositions an already-open candidate window after `OnLayoutChange` without
    /// re-notifying TSF UI elements or redrawing when the caret and view are unchanged. A panel waiting for
    /// `PRESENT_MESSAGE` is drawn here.
    pub(in crate::tsf) unsafe fn reposition(
        &self,
        context: &ITfContext,
        cookie: u32,
        range: &ITfRange,
    ) -> Result<()> {
        let empty = {
            let state = self.snapshot.borrow();
            state.candidates.is_empty()
                && state.preedit.is_empty()
                && state.english_run_utf16_len == 0
                && self.root_codes.borrow().is_none()
        };
        if empty || !self.native.get() {
            return Ok(());
        }
        if self.stale.get() {
            return self.present(context, cookie, range);
        }
        let Some((owner, rect)) =
            self.resolve_caret(context, cookie, range, self.word_offset.get())?
        else {
            self.show(false)?;
            return Ok(());
        };
        let shown = self.host.borrow().as_ref().is_some_and(|h| h.shown());
        if shown && owner == self.view.get() && rect == self.caret.get() {
            return Ok(());
        }
        self.view.set(owner);
        self.caret.set(rect);
        let shown = self.show(true);
        if let Err(e) = &shown {
            crate::tsf::trace(format_args!("reposition: {e}"));
        }
        shown
    }
    unsafe fn resolve_caret(
        &self,
        context: &ITfContext,
        cookie: u32,
        range: &ITfRange,
        word_offset: Option<i32>,
    ) -> Result<Option<(HWND, RECT)>> {
        let view = context.GetActiveView()?;
        let word_rect = word_offset.and_then(|offset| {
            let anchor = range.Clone().ok()?;
            let mut moved = 0;
            anchor
                .ShiftStart(cookie, offset, &mut moved, std::ptr::null())
                .ok()?;
            if moved != offset {
                return None;
            }
            anchor.Collapse(cookie, TF_ANCHOR_START).ok()?;
            let mut bounds = RECT::default();
            let mut clipped = BOOL::default();
            view.GetTextExt(cookie, &anchor, &mut bounds, &mut clipped)
                .ok()?;
            (bounds.bottom > bounds.top && !clipped.as_bool()).then_some(bounds)
        });
        let (extent, mut rect) = match word_rect {
            Some(bounds) => (Ok(()), bounds),
            None => {
                let mut bounds = RECT::default();
                let mut clipped = BOOL::default();
                let extent = view.GetTextExt(cookie, range, &mut bounds, &mut clipped);
                (extent, bounds)
            }
        };
        if let Err(e) = &extent {
            crate::tsf::trace(format_args!("GetTextExt: {:?}", e.code()));
        }
        let owner = view.GetWnd().unwrap_or_default();
        if extent.is_err() || rect == RECT::default() {
            // WinUI/XAML hosts often report no layout; reuse the last physical caret without converting it again.
            if self.caret.get() != RECT::default() {
                return Ok(Some((owner, self.caret.get())));
            }
            let screen = view.GetScreenExt().unwrap_or_default();
            if screen != RECT::default() {
                rect = RECT {
                    left: screen.left,
                    top: screen.top,
                    right: screen.left,
                    bottom: screen.top,
                };
            } else {
                return Ok(None);
            }
        }
        let _ = crate::tsf::service::physical(owner, &mut rect);
        Ok(Some((owner, rect)))
    }
}
