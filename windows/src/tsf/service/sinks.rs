use super::*;

impl Data {
    pub fn layout(self: &Rc<Self>, context: &ITfContext, code: TfLayoutCode) -> Result<()> {
        if code == TF_LC_DESTROY {
            return self.cancel();
        }
        self.update_candidates_view(context, false)
    }
    pub(in crate::tsf) fn refresh_candidates(self: &Rc<Self>, context: &ITfContext) -> Result<()> {
        self.update_candidates_view(context, true)
    }
    /// Draws a panel that was left for after the key (`Candidates::update`).
    pub(in crate::tsf) fn present_panel(self: &Rc<Self>) {
        let context = self.state.borrow().context.clone();
        if let Some(Err(error)) =
            context.map(|context| self.update_candidates_view(&context, false))
        {
            crate::tsf::trace(format_args!("candidate panel: {error}"));
        }
    }
    fn update_candidates_view(self: &Rc<Self>, context: &ITfContext, full: bool) -> Result<()> {
        if self.state.borrow().context.as_ref() != Some(context) || {
            let s = self.state.borrow();
            // The row on its way places the panel (`present_candidates`).
            let held = s.watcher.as_ref().is_some_and(|w| w.row_follows());
            // A panel still to be drawn may show a notice while nothing is being composed.
            let empty = s.snapshot.candidates.is_empty()
                && s.snapshot.preedit.is_empty()
                && !s.candidates.as_ref().is_some_and(|c| c.data.stale());
            empty || held
        } {
            return Ok(());
        }
        let data = self.clone();
        let current = context.clone();
        self.request_current(
            context,
            TF_ES_READ | TF_ES_ASYNCDONTCARE,
            // SAFETY: The captured context owns the read cookie for this layout callback.
            move |cookie| unsafe {
                if data.state.borrow().context.as_ref() != Some(&current) {
                    return Ok(());
                }
                let range = range(selection(&current, cookie)?);
                range.Collapse(cookie, TF_ANCHOR_END)?;
                let (c, state) = {
                    let s = data.state.borrow();
                    (
                        s.candidates.as_ref().map(|c| c.data.clone()),
                        s.snapshot.clone(),
                    )
                };
                if let Some(c) = c {
                    if full {
                        c.update(&current, cookie, &range, state)?;
                    } else {
                        c.reposition(&current, cookie, &range)?;
                    }
                }
                Ok(())
            },
        )
    }
}
impl ITfCompositionSink_Impl for Service_Impl {
    fn OnCompositionTerminated(&self, _: u32, ended: Ref<ITfComposition>) -> Result<()> {
        self.data.diagnostic(
            "composition.terminated",
            None,
            None,
            Some((self.data.state.borrow().composition.as_ref() == ended.as_ref()) as i32),
        );
        self.data.retirement_terminated(ended.as_ref());
        if !self.data.ending.get()
            && self.data.state.borrow().composition.as_ref() == ended.as_ref()
        {
            let mut s = self.data.state.borrow_mut();
            s.composition = None;
            s.clear_written();
            drop(s);
            self.data.cancel()?;
        }
        Ok(())
    }
}
impl ITfThreadFocusSink_Impl for Service_Impl {
    fn OnSetThreadFocus(&self) -> Result<()> {
        self.data
            .diagnostic("thread_focus.gained", None, None, None);
        Ok(())
    }
    fn OnKillThreadFocus(&self) -> Result<()> {
        self.data.diagnostic("thread_focus.lost", None, None, None);
        self.data.cancel()
    }
}
impl ITfThreadMgrEventSink_Impl for Service_Impl {
    fn OnInitDocumentMgr(&self, _: Ref<ITfDocumentMgr>) -> Result<()> {
        Ok(())
    }
    fn OnUninitDocumentMgr(&self, _: Ref<ITfDocumentMgr>) -> Result<()> {
        Ok(())
    }
    fn OnSetFocus(
        &self,
        current: Ref<ITfDocumentMgr>,
        previous: Ref<ITfDocumentMgr>,
    ) -> Result<()> {
        self.data.diagnostic(
            "document_focus",
            None,
            None,
            Some((current.as_ref() != previous.as_ref()) as i32),
        );
        self.data
            .diagnostic_focus(current.as_ref(), previous.as_ref());
        self.data
            .document_focus(current.as_ref(), previous.as_ref())
    }
    fn OnPushContext(&self, context: Ref<ITfContext>) -> Result<()> {
        self.data
            .diagnostic("context.push", context.as_ref(), None, None);
        Ok(())
    }
    fn OnPopContext(&self, context: Ref<ITfContext>) -> Result<()> {
        self.data
            .diagnostic("context.pop", context.as_ref(), None, None);
        if self.data.state.borrow().context.as_ref() == context.as_ref() {
            self.data.cancel()?;
        }
        if let Some(context) = context.as_ref() {
            self.data.forget_retirement(context);
        }
        Ok(())
    }
}
impl ITfTextLayoutSink_Impl for Service_Impl {
    fn OnLayoutChange(
        &self,
        context: Ref<ITfContext>,
        code: TfLayoutCode,
        _: Ref<ITfContextView>,
    ) -> Result<()> {
        if !self.data.editing.get() && !self.data.requesting.get() {
            self.data.layout(context.ok()?, code)?;
        }
        Ok(())
    }
}
impl ITfTextEditSink_Impl for Service_Impl {
    fn OnEndEdit(
        &self,
        context: Ref<ITfContext>,
        cookie: u32,
        record: Ref<ITfEditRecord>,
    ) -> Result<()> {
        self.data
            .diagnostic("edit.notification", context.as_ref(), None, None);
        // SAFETY: TSF lends the record, context and read cookie for this notification only.
        unsafe {
            if self.data.editing.get()
                || self.data.requesting.get()
                || self.data.state.borrow().context.as_ref() != context.as_ref()
            {
                return Ok(());
            }
            let record = record.ok()?;
            // Best effort: the next key checks again before it reads or learns anything.
            let ready =
                self.data.recovery.borrow().is_empty() && self.data.state.borrow().engine.is_open();
            if let Some(context) = context.as_ref().filter(|_| ready) {
                let _ = self.data.update_privacy(context, cookie);
            }
            let selection_changed = record.GetSelectionStatus()?.as_bool();
            self.data.diagnostic(
                "edit.selection_changed",
                context.as_ref(),
                None,
                Some(selection_changed as i32),
            );
            let word_open = self
                .data
                .word_popup
                .borrow()
                .as_ref()
                .is_some_and(|p| p.active())
                || self.data.word_selection.borrow().is_some()
                || self.data.word_lookup.borrow().is_some();
            let spacing_caret = selection_changed && self.data.ascii_spacing_continuation.get();
            let email = self.data.email.pending();
            let text_changed = (word_open || spacing_caret || email)
                && record
                    .GetTextAndPropertyUpdates(TF_GTP_INCL_TEXT, &[])
                    .is_ok_and(|updated| {
                        let mut ranges = [None];
                        let mut count = 0;
                        updated.Next(&mut ranges, &mut count).is_ok() && count != 0
                    });
            if email && (selection_changed || text_changed) {
                if let Err(error) = self.data.english_edit(context.ok()?, cookie, text_changed) {
                    crate::tsf::trace(format_args!("email edit: {error}"));
                }
            }
            // Host typing also moves the caret, but a caret-only move ends the English run.
            if spacing_caret && !text_changed {
                self.data.ascii_spacing_continuation.set(false);
            }
            if selection_changed || text_changed {
                self.data.close_word();
            }
            if !selection_changed {
                return Ok(());
            }
            let context = context.ok()?;
            self.follow_selection(context, cookie)
        }
    }
}

impl Service_Impl {
    unsafe fn follow_selection(&self, context: &ITfContext, cookie: u32) -> Result<()> {
        let selected = selection(context, cookie)?;
        let anchor = if selected.style.ase == TF_AE_START {
            TF_ANCHOR_START
        } else {
            TF_ANCHOR_END
        };
        let caret = range(selected);
        self.data
            .diagnostic_range("selection.host", &caret, cookie, 0);
        let (composition, association) = {
            let s = self.data.state.borrow();
            (s.composition.clone(), s.association_caret.clone())
        };
        if let Some(composition) = composition {
            caret.Collapse(cookie, anchor)?;
            let range = composition.GetRange()?;
            let before = caret.CompareStart(cookie, &range, TF_ANCHOR_START)?;
            let after = caret.CompareStart(cookie, &range, TF_ANCHOR_END)?;
            if before < 0 || after > 0 {
                return self.data.cancel();
            }
            let left = range.Clone()?;
            left.ShiftEndToRange(cookie, &caret, TF_ANCHOR_START)?;
            let size = self
                .data
                .state
                .borrow()
                .snapshot
                .preedit
                .encode_utf16()
                .count();
            let mut text = vec![0u16; size];
            let mut target = 0;
            left.GetText(cookie, 0, &mut text, &mut target)?;
            self.move_engine_cursor(context, target)?;
        } else if let Some(association) = association {
            let start = caret.CompareStart(cookie, &association, TF_ANCHOR_START)?;
            let end = caret.CompareEnd(cookie, &association, TF_ANCHOR_END)?;
            if start != 0 || end != 0 {
                let mut s = self.data.state.borrow_mut();
                s.associated.clear();
                s.association_caret = None;
                s.snapshot = Snapshot::default();
                if let Some(c) = &s.candidates {
                    c.data.close();
                }
            }
        }
        Ok(())
    }
    fn move_engine_cursor(&self, context: &ITfContext, target: u32) -> Result<()> {
        let sync = {
            let mut s = self.data.state.borrow_mut();
            if target == s.snapshot.cursor
                || s.special.mode != 0
                || crate::input::pending(&s.snapshot)
            {
                return Ok(());
            }
            s.written_cursor = Some(target);
            let old_preedit = s.snapshot.preedit.clone();
            let old_segment = s.written_segment;
            if s.associated.active() {
                s.associated.clear();
                s.association_caret = None;
            } else if !s.snapshot.candidates.is_empty() {
                output(s.engine.key(ShanjieKey {
                    kind: 6,
                    ch: 0,
                    modifiers: 0,
                }))?;
            }
            let mut out = output(s.engine.key(ShanjieKey {
                kind: 11,
                ch: 0,
                modifiers: 0,
            }))?;
            while out.cursor < target {
                let next = output(s.engine.key(ShanjieKey {
                    kind: 8,
                    ch: 0,
                    modifiers: 0,
                }))?;
                if next.cursor <= out.cursor {
                    break;
                }
                out = next;
            }
            let needs_sync = out.cursor != target
                || out.active_segment != old_segment
                || out.preedit != old_preedit;
            s.snapshot = out.clone();
            if let Some(c) = &s.candidates {
                c.data.close();
            }
            needs_sync.then_some(out)
        };
        if let Some(snapshot) = sync {
            let data = self.data.clone();
            let current = context.clone();
            let _ = self.data.request_current(
                context,
                TF_ES_READWRITE | TF_ES_ASYNCDONTCARE,
                move |cookie| data.apply(&current, cookie, snapshot, false),
            );
        }
        Ok(())
    }
}
