use super::*;

impl Data {
    pub(in crate::tsf) fn candidate_action(
        self: &Rc<Self>,
        action: CandidateAction,
        revision: u64,
    ) -> Result<()> {
        let Some(context) = self.state.borrow().context.clone() else {
            return Ok(());
        };
        let data = self.clone();
        let current = context.clone();
        self.request_current(
            &context,
            TF_ES_READWRITE | TF_ES_ASYNCDONTCARE,
            move |cookie| {
                {
                    let s = data.state.borrow();
                    if s.snapshot.reading_hint
                        || s.candidates
                            .as_ref()
                            .is_none_or(|c| c.data.revision.get() != revision)
                    {
                        return Ok(());
                    }
                }
                data.dispatch_candidate(&current, cookie, action)
            },
        )
    }

    pub(in crate::tsf) fn page_at(
        self: &Rc<Self>,
        context: &ITfContext,
        cookie: u32,
        forward: bool,
    ) -> Result<()> {
        let out = {
            let mut s = self.state.borrow_mut();
            if s.associated.active() {
                s.associated.page(forward, true)
            } else {
                output(s.engine.perform(crate::broker::Op::Page { forward }))?
            }
        };
        self.apply(context, cookie, out, false)
    }
    pub(in crate::tsf) fn step_candidate_at(
        self: &Rc<Self>,
        context: &ITfContext,
        cookie: u32,
        forward: bool,
    ) -> Result<()> {
        let out = {
            let mut s = self.state.borrow_mut();
            let kind = match s.snapshot.selected {
                None if s.snapshot.prediction => KeyKind::Tab,
                Some(selected) => {
                    let position = s.snapshot.first as usize + selected;
                    // Up at the start of an expanded list would collapse it.
                    if (forward && position + 1 >= s.snapshot.total as usize)
                        || (!forward && position == 0)
                    {
                        return Ok(());
                    }
                    // Prediction uses Left/Right; a vertical list (collapsed or in columns) steps with Down/Up.
                    match (s.snapshot.prediction, forward) {
                        (true, false) => KeyKind::Left,
                        (true, true) => KeyKind::Right,
                        (false, false) => KeyKind::Up,
                        (false, true) => KeyKind::Down,
                    }
                }
                None => return Ok(()),
            };
            let key = ShanjieKey {
                kind: kind as u32,
                ch: 0,
                modifiers: 0,
            };
            let State {
                associated, engine, ..
            } = &mut *s;
            if associated.active() {
                associated.key(key)
            } else {
                output(engine.key(key))?
            }
        };
        self.apply(context, cookie, out, false)
    }
    pub(in crate::tsf) fn pick_at(
        self: &Rc<Self>,
        context: &ITfContext,
        cookie: u32,
        index: u32,
    ) -> Result<()> {
        if self.state.borrow().snapshot.prediction_pending {
            return Ok(());
        }
        let out = {
            let mut s = self.state.borrow_mut();
            if s.associated.active() {
                pick_associated(&mut s, index)?
            } else {
                output(s.engine.perform(crate::broker::Op::Pick(index)))?
            }
        };
        let conversion =
            !self.state.borrow().snapshot.prediction && !out.associated && !out.preedit.is_empty();
        self.apply(context, cookie, out, conversion)
    }
    /// Puts the caret after the text just committed and draws the remaining preedit once this
    /// lock is released, unless another edit draws the composition first.
    pub(super) unsafe fn compose_later(
        self: &Rc<Self>,
        context: &ITfContext,
        cookie: u32,
        caret: &ITfRange,
        out: Snapshot,
        selected: bool,
    ) -> Result<()> {
        self.application_written.set(true);
        let selection = TF_SELECTION {
            range: std::mem::ManuallyDrop::new(Some(caret.clone())),
            style: TF_SELECTIONSTYLE {
                ase: TF_AE_NONE,
                fInterimChar: false.into(),
            },
        };
        let mut selections = [selection];
        let moved = context.SetSelection(cookie, &selections);
        drop(std::mem::ManuallyDrop::take(&mut selections[0].range));
        moved?;
        let mut rest = out;
        rest.commit.clear();
        // An edit session requested now would still run inside this lock, so wait for a message.
        *self.later.borrow_mut() = Some((
            context.clone(),
            rest,
            selected,
            self.compose_ticket.get(),
            false,
        ));
        let posted = self
            .state
            .borrow()
            .watcher
            .as_ref()
            .is_some_and(|w| w.compose_later());
        self.diagnostic(
            "composition.later",
            Some(context),
            None,
            Some(posted as i32),
        );
        let unposted = if posted {
            None
        } else {
            self.later.borrow_mut().take()
        };
        match unposted {
            Some((_, rest, ..)) => self.apply(context, cookie, rest, selected),
            None => Ok(()),
        }
    }
    pub(in crate::tsf) fn compose_pending(self: &Rc<Self>) {
        let Some((context, rest, selected, ticket, again)) = self.later.borrow_mut().take() else {
            return;
        };
        if self.compose_ticket.get() != ticket {
            return;
        }
        // IMM32 queues the commit's messages when the key returns, after this message was posted,
        // and the host reads the result string only when it handles them. Go behind them once.
        if !again
            && self
                .state
                .borrow()
                .watcher
                .as_ref()
                .is_some_and(|w| w.compose_later())
        {
            *self.later.borrow_mut() = Some((context, rest, selected, ticket, true));
            return;
        }
        let data = self.clone();
        let target = context.clone();
        let result = self.request_current(
            &context,
            TF_ES_READWRITE | TF_ES_ASYNCDONTCARE,
            move |cookie| {
                if data.compose_ticket.get() != ticket {
                    return Ok(());
                }
                data.apply(&target, cookie, rest, selected)
            },
        );
        if let Err(e) = result {
            crate::tsf::trace(format_args!("later composition: {e}"));
        }
    }
    pub(in crate::tsf) unsafe fn present_candidates(
        &self,
        context: &ITfContext,
        cookie: u32,
        caret: &ITfRange,
        out: Snapshot,
        selected: bool,
        learning_changed: bool,
    ) -> Result<()> {
        let codes = if out.preedit.is_empty() && !out.commit.is_empty() {
            self.root_codes(&out.commit)
        } else {
            None
        };
        let candidates = {
            let mut s = self.state.borrow_mut();
            s.context = Some(context.clone());
            s.snapshot = out.clone();
            if !s.prefs.zhuyin_only()
                && s.prefs.flag("input", "associations", false)
                && selected
                && out.candidates.is_empty()
                && !out.prediction_pending
                && out.cursor != 0
                && !out.preedit.is_empty()
            {
                let before: Vec<_> = out
                    .preedit
                    .encode_utf16()
                    .take(out.cursor as usize)
                    .collect();
                let text = String::from_utf16(&before).unwrap();
                let mut chars: Vec<_> = text.chars().rev().take(2).collect();
                chars.reverse();
                let prefix = CString::new(chars.iter().collect::<String>()).unwrap();
                let mut suggestions = output(s.engine.perform(crate::broker::Op::Associate(
                    prefix.to_str().unwrap().into(),
                )))?;
                if suggestions.candidates.is_empty() && chars.len() == 2 {
                    let last = CString::new(chars[1].to_string()).unwrap();
                    suggestions = output(
                        s.engine
                            .perform(crate::broker::Op::Associate(last.to_str().unwrap().into())),
                    )?;
                }
                s.associated.open(suggestions.candidates, out);
                s.snapshot = s.associated.view();
                s.association_caret = Some(caret.Clone()?);
            }
            // Closing or dimming the panel for the moment until the row arrives would only flicker.
            let held = s.snapshot.prediction_pending
                && s.watcher.as_ref().is_some_and(|w| w.row_follows());
            s.candidates
                .as_ref()
                .filter(|_| !held)
                .map(|c| c.data.clone())
        };
        if let Some(candidates) = candidates {
            candidates.set_root_codes(codes);
            if let Err(error) =
                candidates.update(context, cookie, caret, self.state.borrow().snapshot.clone())
            {
                crate::tsf::trace(format_args!("candidate UI: {error}"));
                candidates.close();
            }
        }
        if learning_changed {
            let button = self.state.borrow().button.clone();
            if let Some(button) = button {
                mode::refresh(&button);
            }
        }
        Ok(())
    }
}
pub fn pick_associated(s: &mut State, index: u32) -> Result<Snapshot> {
    let text = s.associated.pick(index as usize);
    if text.associated {
        return Ok(text);
    }
    let mut out = output(s.engine.reset(false))?;
    let mut units: Vec<_> = out.commit.encode_utf16().collect();
    let at = (s.snapshot.cursor as usize).min(units.len());
    units.splice(at..at, text.commit.encode_utf16());
    out.commit = String::from_utf16(&units).unwrap();
    out.handled = true;
    s.association_caret = None;
    Ok(out)
}
pub(in crate::tsf) unsafe fn physical(owner: HWND, caret: &mut RECT) -> Result<()> {
    if !owner.is_invalid()
        && GetAwarenessFromDpiAwarenessContext(GetWindowDpiAwarenessContext(owner))
            != DPI_AWARENESS_PER_MONITOR_AWARE
    {
        let mut start = POINT {
            x: caret.left,
            y: caret.top,
        };
        let mut end = POINT {
            x: caret.right,
            y: caret.bottom,
        };
        LogicalToPhysicalPointForPerMonitorDPI(Some(owner), &mut start).ok()?;
        LogicalToPhysicalPointForPerMonitorDPI(Some(owner), &mut end).ok()?;
        *caret = RECT {
            left: start.x,
            top: start.y,
            right: end.x,
            bottom: end.y,
        };
    }
    Ok(())
}

/// Minimal TSF document writes when updating an active composition. Avoiding redundant `SetText`
/// keeps Chromium/WebView2/Electron and XAML hosts from resetting the caret or discarding layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct CompositionPlan {
    pub set_text: bool,
    pub set_attrs: bool,
    pub set_caret: bool,
}
impl CompositionPlan {
    pub(super) fn compute(
        had_composition: bool,
        has_commit: bool,
        prev: (&str, Option<u32>, Option<[u32; 2]>),
        next: (&str, u32, Option<[u32; 2]>),
    ) -> Self {
        let set_text = !had_composition || has_commit || prev.0 != next.0;
        let set_attrs = set_text || prev.2 != next.2;
        let set_caret = set_text || prev.1 != Some(next.1);
        Self {
            set_text,
            set_attrs,
            set_caret,
        }
    }
    pub(super) const fn attrs_only(self) -> bool {
        self.set_attrs && !self.set_text && !self.set_caret
    }
}

/// Notifies Chromium/Firefox/WebView2 hosts that display attributes changed without rewriting text.
pub(super) unsafe fn announce_attributes(
    composition: Option<&ITfComposition>,
    cookie: u32,
    range: &ITfRange,
) {
    let Some(composition) = composition else {
        return;
    };
    if let Ok(end) = range.Clone() {
        if end.Collapse(cookie, TF_ANCHOR_END).is_ok() {
            let _ = composition.ShiftEnd(cookie, &end);
        }
    }
}

pub(super) unsafe fn caret_at(range: &ITfRange, cookie: u32, offset: u32) -> Result<ITfRange> {
    let caret = range.Clone()?;
    caret.Collapse(cookie, TF_ANCHOR_START)?;
    let mut moved = 0;
    caret.ShiftEnd(cookie, offset as i32, &mut moved, std::ptr::null())?;
    caret.Collapse(cookie, TF_ANCHOR_END)?;
    Ok(caret)
}

pub(super) unsafe fn set_caret(context: &ITfContext, cookie: u32, caret: &ITfRange) -> Result<()> {
    let mut selections = [TF_SELECTION {
        range: std::mem::ManuallyDrop::new(Some(caret.clone())),
        style: TF_SELECTIONSTYLE {
            ase: TF_AE_NONE,
            fInterimChar: false.into(),
        },
    }];
    let result = context.SetSelection(cookie, &selections);
    drop(std::mem::ManuallyDrop::take(&mut selections[0].range));
    result
}

#[cfg(test)]
mod plan_tests {
    use super::CompositionPlan;

    #[test]
    fn composition_plan_skips_text_rewrite_when_only_caret_or_highlight_changes() {
        let caret_move = CompositionPlan::compute(
            true,
            false,
            ("你好世界", Some(4), None),
            ("你好世界", 2, Some([2, 4])),
        );
        assert!(!caret_move.set_text && caret_move.set_caret && caret_move.set_attrs);
        assert!(!caret_move.attrs_only());

        let highlight_only = CompositionPlan::compute(
            true,
            false,
            ("你好世界", Some(2), Some([2, 4])),
            ("你好世界", 2, Some([2, 3])),
        );
        assert!(!highlight_only.set_text && !highlight_only.set_caret && highlight_only.set_attrs);
        assert!(highlight_only.attrs_only());

        let fresh = CompositionPlan::compute(
            false,
            false,
            ("你好世界", Some(4), None),
            ("你好世界", 4, None),
        );
        assert!(fresh.set_text && fresh.set_caret && fresh.set_attrs);

        let text_edit =
            CompositionPlan::compute(true, false, ("你好", Some(2), None), ("你好嗎", 3, None));
        assert!(text_edit.set_text && text_edit.set_caret && text_edit.set_attrs);
    }
}
