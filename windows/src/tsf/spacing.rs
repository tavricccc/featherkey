//! The text before the cursor, and the spaces 中英文之間自動加空格 puts by it.
use super::service::{range, selection, Data};
use std::rc::Rc;
use windows::{
    core::*,
    Win32::{Foundation::E_INVALIDARG, UI::TextServices::*},
};

pub(super) fn left_context(context: &ITfContext, cookie: u32) -> Result<String> {
    // SAFETY: the caller holds an edit session on `context` with `cookie`; `text` and `count` outlive the call.
    unsafe {
        let left = range(selection(context, cookie)?);
        left.Collapse(cookie, TF_ANCHOR_START)?;
        let mut moved = 0;
        // Read the upstream shell's 256 UTF-16 units, then pass only
        // the current line and the core's last 64 Unicode scalars.
        left.ShiftStart(cookie, -256, &mut moved, std::ptr::null())?;
        let mut text = [0u16; 256];
        let mut count = 0;
        left.GetText(cookie, 0, &mut text, &mut count)?;
        let mut units = &text[..count as usize];
        if units.first().is_some_and(|u| (0xdc00..=0xdfff).contains(u)) {
            units = &units[1..];
        }
        if units.last().is_some_and(|u| (0xd800..=0xdbff).contains(u)) {
            units = &units[..units.len() - 1];
        }
        let text = String::from_utf16(units).map_err(|_| Error::from_hresult(E_INVALIDARG))?;
        let line = text
            .rsplit([
                '\r', '\n', '\u{000b}', '\u{000c}', '\u{0085}', '\u{2028}', '\u{2029}', '\0',
            ])
            .next()
            .unwrap_or_default();
        Ok(line
            .chars()
            .rev()
            .take(64)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect())
    }
}

impl Data {
    pub(super) fn insert_english_spacing(self: &Rc<Self>, context: &ITfContext, ch: char) -> bool {
        if self.watch(context).is_err() {
            return false;
        }
        let inserted = Rc::new(std::cell::Cell::new(false));
        let result = inserted.clone();
        let target = context.clone();
        let data = self.clone();
        // Optional formatting must either complete synchronously or leave the original key to the host.
        let _ = self.request(context, TF_ES_SYNC | TF_ES_READWRITE, move |cookie| {
            // SAFETY: the edit session running this closure granted `cookie` for `target`.
            if unsafe { super::privacy::private_scope(&target, cookie)? } {
                return Ok(());
            }
            let previous = left_context(&target, cookie)?;
            if shanjie_shell::spacing::last(&previous).is_some_and(shanjie_shell::spacing::is_han) {
                // SAFETY: this session was requested with write access to `target`.
                unsafe {
                    target
                        .cast::<ITfInsertAtSelection>()?
                        .InsertTextAtSelection(
                            cookie,
                            INSERT_TEXT_AT_SELECTION_FLAGS(0),
                            &[b' ' as u16, ch as u16],
                        )?;
                }
                result.set(true);
            }
            data.ascii_spacing_continuation.set(true);
            Ok(())
        });
        inserted.get()
    }
    /// Whether the English key will get a CJK space, read before the key is claimed. IMM32 hosts
    /// (MobaXterm, PuTTY) drop a key that OnTestKeyDown claims and OnKeyDown then hands back.
    pub(super) fn english_spacing_applies(self: &Rc<Self>, context: &ITfContext) -> bool {
        let spaced = Rc::new(std::cell::Cell::new(false));
        let result = spaced.clone();
        let target = context.clone();
        let data = self.clone();
        let _ = self.request(context, TF_ES_SYNC | TF_ES_READ, move |cookie| {
            // SAFETY: the edit session running this closure granted `cookie` for `target`.
            if unsafe { super::privacy::private_scope(&target, cookie)? } {
                return Ok(());
            }
            if shanjie_shell::spacing::last(&left_context(&target, cookie)?)
                .is_some_and(shanjie_shell::spacing::is_han)
            {
                result.set(true);
            } else {
                data.ascii_spacing_continuation.set(true);
            }
            Ok(())
        });
        spaced.get()
    }

    /// The text before the cursor for a key typed outside a composition; also renews the character 中英文之間自動加空格
    /// goes by, which the host may have changed since the last commit. `None` when there is nothing to read.
    pub(super) fn idle_left_context(
        &self,
        context: &ITfContext,
        cookie: u32,
        core_context: bool,
    ) -> Option<String> {
        let spacing = {
            let mut s = self.state.borrow_mut();
            if !s.snapshot.preedit.is_empty() {
                return None;
            }
            s.spacing_prev = None;
            let spacing = s.prefs.flag("input", "cjk_spacing", false);
            if !s.engine.privacy_allowed() || !(core_context || spacing) {
                return None;
            }
            spacing
        };
        let value = left_context(context, cookie).unwrap_or_default();
        if spacing {
            self.state.borrow_mut().spacing_prev = shanjie_shell::spacing::last(&value);
        }
        Some(value)
    }
}
