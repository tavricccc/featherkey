mod english;
mod store;
use super::{
    candidates::CandidateAction,
    service::{output, range, selection, Data},
};
use crate::engine::Snapshot;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
use windows::{
    core::*,
    Win32::{
        Foundation::WPARAM,
        UI::{Input::KeyboardAndMouse::*, TextServices::*},
    },
};

#[derive(Default)]
pub(super) struct Email {
    store: RefCell<Option<store::Store>>,
    prefix: RefCell<String>,
    expected: Cell<Option<char>>,
    row: RefCell<Option<Row>>,
    blocked: Cell<bool>,
}

struct Row {
    chinese: bool,
    prefix: String,
    address: String,
    entered: bool,
}

impl Email {
    pub(super) fn refresh(&self) {
        let mut store = self.store.borrow_mut();
        if store.is_none() {
            match store::Store::start() {
                Ok(worker) => *store = Some(worker),
                Err(e) => crate::tsf::trace(format_args!("email worker: {:?}", e.kind())),
            }
        }
        if let Some(worker) = store.as_ref() {
            worker.queue(None)
        }
    }
    fn learn(&self, text: &str) {
        if let Some(worker) = self.store.borrow().as_ref() {
            worker.queue(Some(text.trim()));
        }
    }
    fn suggest(&self, prefix: &str, chinese: bool) {
        let address = self.store.borrow().as_ref().and_then(|s| s.find(prefix));
        *self.row.borrow_mut() = address.map(|address| Row {
            chinese,
            prefix: prefix.into(),
            address,
            entered: false,
        });
    }
    pub(super) fn active(&self) -> bool {
        self.row.borrow().is_some()
    }
    pub(super) fn pending(&self) -> bool {
        self.expected.get().is_some() || !self.prefix.borrow().is_empty()
    }
    pub(super) fn reset(&self) {
        self.row.take();
        self.prefix.borrow_mut().clear();
        self.expected.set(None);
    }
    pub(super) fn reload(&self) {
        self.reset();
        self.store.take();
    }
}

impl Data {
    pub(super) fn email_enabled(&self, chinese: bool) -> bool {
        let s = self.state.borrow();
        let p = &s.prefs;
        p.flag(
            "input",
            if chinese {
                "email_mixed"
            } else {
                "email_english"
            },
            false,
        ) && !s.full_width
            && !s.shift_ascii
            && s.special.mode == 0
            && !p.zhuyin_only()
            && (!chinese || p.raw_key_mixing())
            && p.flag("input", "learning", true)
            && self.email_host
    }

    pub(super) fn email_key(&self, context: &ITfContext, vk: WPARAM) -> bool {
        matches!(vk.0, 9 | 27)
            && self.email.active()
            && self.state.borrow().context.as_ref() == Some(context)
            && !super::keys::held(VK_SHIFT)
            && !super::keys::held(VK_CONTROL)
            && !super::keys::held(VK_MENU)
    }

    pub(super) fn close_email(&self) {
        let shown = self.email.active();
        self.email.reset();
        if shown {
            let panel = self
                .state
                .borrow()
                .candidates
                .as_ref()
                .map(|c| c.data.clone());
            if let Some(panel) = panel {
                panel.close()
            }
        }
    }

    pub(super) fn mixed_email(&self, out: &Snapshot) {
        self.email.row.take();
        if !self.email_enabled(true) || !self.chinese() {
            return;
        }
        if !self.state.borrow().engine.privacy_allowed() {
            self.email.blocked.set(true)
        }
        if self.email.blocked.get() {
            if out.preedit.is_empty() {
                self.email.blocked.set(false)
            }
            return;
        }
        if !out.commit.is_empty() {
            self.email.learn(&out.commit)
        }
        let text = &out.preedit;
        if text.is_empty()
            || text.len() > 254
            || !text.chars().all(store::part)
            || out.cursor as usize != text.len()
            || out.selected.is_some()
            || out.reading_hint
            || (!out.prediction && !out.candidates.is_empty())
        {
            return;
        }
        if text.len() == 1 || self.email.store.borrow().is_none() {
            self.email.refresh()
        }
        self.email.suggest(text, true);
    }

    pub(super) fn show_email(&self, context: &ITfContext, cookie: u32) -> Result<()> {
        if !self.email.active() {
            return Ok(());
        }
        let panel = self
            .state
            .borrow()
            .candidates
            .as_ref()
            .map(|c| c.data.clone());
        let Some(panel) = panel else {
            self.email.row.take();
            return Ok(());
        };
        let view = {
            let row = self.email.row.borrow();
            let Some(row) = row.as_ref() else {
                return Ok(());
            };
            Snapshot {
                prediction: true,
                columns: 1,
                total: 1,
                candidates: vec![row.address.clone()],
                selected: row.entered.then_some(0),
                ..Default::default()
            }
        };
        // SAFETY: the active TSF edit session grants read access to this context and selection.
        unsafe {
            let caret = range(selection(context, cookie)?);
            caret.Collapse(cookie, TF_ANCHOR_END)?;
            if let Err(e) = panel.update(context, cookie, &caret, view) {
                self.close_email();
                return Err(e);
            }
        }
        Ok(())
    }

    pub(super) fn email_action(
        self: &Rc<Self>,
        context: &ITfContext,
        cookie: u32,
        vk: WPARAM,
        click: Option<CandidateAction>,
    ) -> Result<bool> {
        if !self.email.active() || (click.is_none() && !self.email_key(context, vk)) {
            return Ok(false);
        }
        let Some(mut row) = self.email.row.take() else {
            return Ok(false);
        };
        let panel = self
            .state
            .borrow()
            .candidates
            .as_ref()
            .map(|c| c.data.clone());
        if let Some(panel) = panel {
            panel.close()
        }
        if vk.0 == 27
            || self.chinese() != row.chinese
            || !self.email_enabled(row.chinese)
            || !self.state.borrow().engine.privacy_allowed()
        {
            return Ok(true);
        }
        if click.is_some_and(|action| !matches!(action, CandidateAction::Pick(0))) {
            return Ok(true);
        }
        if row.chinese {
            if self.state.borrow().snapshot.preedit != row.prefix {
                return Ok(true);
            }
        } else if !self.english_matches(context, cookie, &row.prefix)? {
            return Ok(true);
        }
        if click.is_none() && !row.entered {
            row.entered = true;
            self.email.row.replace(Some(row));
            self.show_email(context, cookie)?;
            return Ok(true);
        }
        self.email.reset();
        if row.chinese {
            let mut out = output(self.state.borrow_mut().engine.reset(true))?;
            out.handled = true;
            out.commit = row.address;
            self.state.borrow_mut().raw_reading.clear();
            self.apply(context, cookie, out, false)?;
        } else {
            let suffix: Vec<_> = row.address[row.prefix.len()..].encode_utf16().collect();
            // SAFETY: this write session just verified the collapsed selection and prefix.
            unsafe {
                context
                    .cast::<ITfInsertAtSelection>()?
                    .InsertTextAtSelection(cookie, INSERT_TEXT_AT_SELECTION_FLAGS(0), &suffix)?;
            }
            self.application_written.set(true);
        }
        Ok(true)
    }
}

impl Data {
    pub(super) fn email_literal(
        self: &Rc<Self>,
        context: &ITfContext,
        cookie: u32,
        key: shanjie_core::ffi::ShanjieKey,
        state: &Snapshot,
        physical: (WPARAM, windows::Win32::Foundation::LPARAM),
    ) -> Result<bool> {
        if key.kind != 1
            || key.modifiers & 14 != 0
            || state.preedit.is_empty()
            || !self.email_enabled(true)
            || !self.chinese()
            || !self.state.borrow().engine.privacy_allowed()
            || state.selected.is_some()
            || state.reading_hint
            || state.preedit.len() != state.cursor as usize
            || !state.preedit.chars().all(store::part)
            || (!state.preedit.contains('@') && key.modifiers & 1 == 0)
        {
            return Ok(false);
        }
        let Some(ch) = super::keys::ascii_key(physical.0, physical.1)? else {
            return Ok(false);
        };
        if ch != '@' && !(state.preedit.contains('@') && store::part(ch)) {
            return Ok(false);
        }
        let out = output(
            self.state
                .borrow_mut()
                .engine
                .perform(crate::broker::Op::Punctuation(ch.to_string())),
        )?;
        self.apply(context, cookie, out, false)?;
        Ok(true)
    }
}
