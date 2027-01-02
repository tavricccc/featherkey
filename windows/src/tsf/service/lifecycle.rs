use super::*;

impl Data {
    pub fn cancel(self: &Rc<Self>) -> Result<()> {
        self.diagnostic("cancel.enter", None, None, None);
        self.close_email();
        self.clear_handoff();
        self.watch_rerank(false);
        self.watch_prediction(false, false);
        let updating = self.profile_update.borrow_mut().take().is_some();
        self.close_word();
        self.generation.set(self.generation.get().wrapping_add(1));
        self.recovery.borrow_mut().clear();
        if let Some(watcher) = self.state.borrow().watcher.as_ref() {
            watcher.stop_retry();
        }
        self.mode_revision.set(self.mode_revision.get() + 1);
        // SAFETY: The indicator belongs to this service thread.
        unsafe {
            self.indicator.borrow_mut().hide();
        }
        let (context, composition, final_text) = {
            let mut s = self.state.borrow_mut();
            if let Some(context) = s.context.as_ref() {
                // SAFETY: The stored sink cookies were obtained from this context and are checked before use.
                unsafe {
                    if let Ok(source) = context.cast::<ITfSource>() {
                        if s.layout_sink != TF_INVALID_COOKIE {
                            let _ = source.UnadviseSink(s.layout_sink);
                        }
                        if s.text_sink != TF_INVALID_COOKIE {
                            let _ = source.UnadviseSink(s.text_sink);
                        }
                    }
                }
            }
            s.layout_sink = TF_INVALID_COOKIE;
            s.text_sink = TF_INVALID_COOKIE;
            let final_text = if s.snapshot.preedit.is_empty() {
                String::new()
            } else if s.special.mode != 0 {
                let final_text = s.snapshot.preedit.clone();
                let _ = s.engine.reset(true);
                final_text
            } else {
                s.engine
                    .reset(false)
                    .map(|o| o.commit)
                    .unwrap_or_else(|| s.snapshot.preedit.clone())
            };
            if updating || s.engine.recovery_pending() {
                s.retire_core();
            }
            let final_text = s.emitted(&final_text);
            (s.context.clone(), s.composition.take(), final_text)
        };
        let pending = self.later.borrow_mut().take();
        match (context, composition, pending) {
            (Some(context), Some(composition), _) => self.retire(context, composition, final_text),
            // A partial commit ended the composition before the rest was drawn: send the rest as text.
            (_, None, Some((context, ..))) if !final_text.is_empty() => {
                let text: Vec<u16> = final_text.encode_utf16().collect();
                let target = context.clone();
                // SAFETY: The write cookie belongs to the captured context for the duration of this edit session.
                let _ = self.request(
                    &context,
                    TF_ES_READWRITE | TF_ES_ASYNCDONTCARE,
                    move |cookie| unsafe {
                        target
                            .cast::<ITfInsertAtSelection>()?
                            .InsertTextAtSelection(cookie, INSERT_TEXT_AT_SELECTION_FLAGS(0), &text)
                            .map(|_| ())
                    },
                );
            }
            _ => {}
        }
        self.clear_input_state();
        Ok(())
    }
    fn clear_input_state(&self) {
        let mut s = self.state.borrow_mut();
        s.context = None;
        s.shift_tap = false;
        s.shift_used = false;
        s.shift_ascii = false;
        s.special.clear();
        s.associated.clear();
        s.association_caret = None;
        s.raw_reading.clear();
        s.clear_written();
        s.spacing_prev = None;
        self.ascii_spacing_continuation.set(false);
        s.snapshot = Snapshot::default();
        if let Some(c) = s.candidates.as_ref() {
            c.data.close();
        }
    }
    pub fn deactivate(self: &Rc<Self>) -> Result<()> {
        self.diagnostic("deactivate", None, None, None);
        #[cfg(feature = "rerank-timing")]
        crate::rerank_timing::flush("tip");
        self.rebuild.borrow_mut().reset();
        let cancelled = self.cancel();
        self.close_symbols();
        self.retire_before_deactivate();
        self.preserve_symbol_key(false);
        // Unadvising TSF and destroying the last native window can synchronously
        // call OnPopContext. Detach ownership before any external cleanup.
        let (thread, client, sinks, bar, button, mode_sink, candidates, watcher, observer) = {
            let mut s = self.state.borrow_mut();
            let sinks = [s.thread_sink, s.focus_sink];
            s.thread_sink = TF_INVALID_COOKIE;
            s.focus_sink = TF_INVALID_COOKIE;
            let client = std::mem::replace(&mut s.client, 0);
            s.park_engine();
            (
                s.thread.take(),
                client,
                sinks,
                s.bar.take(),
                s.button.take(),
                s.mode_sink.take(),
                s.candidates.take(),
                s.watcher.take(),
                s.observer.take(),
            )
        };
        if let Some(thread) = thread {
            // SAFETY: The detached manager owns these client and sink IDs.
            unsafe {
                if let Ok(keys) = thread.cast::<ITfKeystrokeMgr>() {
                    let _ = keys.UnadviseKeyEventSink(client);
                }
                if let Ok(source) = thread.cast::<ITfSource>() {
                    for cookie in sinks {
                        if cookie != TF_INVALID_COOKIE {
                            let _ = source.UnadviseSink(cookie);
                        }
                    }
                }
            }
        }
        if let Some((source, cookie)) = mode_sink {
            // SAFETY: Each cookie is paired with the source on which it was registered.
            unsafe {
                let _ = source.UnadviseSink(cookie);
            }
        }
        if let (Some(bar), Some(button)) = (&bar, &button) {
            // SAFETY: Both retained interfaces come from this service's language bar.
            unsafe {
                let _ = bar.RemoveItem(button);
            }
        }
        if let Some(c) = candidates {
            c.data.release();
        }
        drop((watcher, observer, button, bar));
        cancelled
    }
    pub fn watch(self: &Rc<Self>, context: &ITfContext) -> Result<()> {
        self.diagnostic("watch", Some(context), None, None);
        if self.state.borrow().context.as_ref() == Some(context) {
            return Ok(());
        }
        self.cancel()?;
        let source: ITfSource = context.cast()?;
        let layout = self.owner().cast::<ITfTextLayoutSink>()?;
        let text = self.owner().cast::<ITfTextEditSink>()?;
        // SAFETY: Keep the source and both sink interfaces live until TSF has acquired its own references.
        unsafe {
            let layout_cookie = source.AdviseSink(&ITfTextLayoutSink::IID, &layout)?;
            let mut s = self.state.borrow_mut();
            s.context = Some(context.clone());
            s.layout_sink = layout_cookie;
            let text_cookie = source.AdviseSink(&ITfTextEditSink::IID, &text)?;
            s.text_sink = text_cookie;
        }
        Ok(())
    }
}
pub(super) unsafe extern "C" fn changed(context: *mut c_void, kind: u32) {
    let weak = &*(context as *const std::rc::Weak<Data>);
    if let Some(data) = weak.upgrade() {
        match kind {
            1 => {
                let _ = data.restart();
            }
            2 => data.retry_pending(),
            4 => data.open_word_popup(),
            5 => data.expire_handoff(),
            6 => {
                let _ = data.read_word();
            }
            7 => data.fallback_word(),
            8 => data.poll_word(),
            9 => data.word_closed(),
            10 => data.poll_rerank(),
            11 => {
                let _ = data.poll_rebuild();
            }
            12 => data.poll_prediction(false),
            15 => data.poll_prediction(true),
            13 => data.compose_pending(),
            14 => data.toggle_panel(shanjie_shell::panel::Side::Emoji, None),
            _ => {
                let _ = data.refresh();
            }
        }
    }
}
