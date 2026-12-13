use super::*;

impl Data {
    pub fn settings(&self) {
        // Resolve the current registration: old hosts may still hold a retired DLL.
        let binary = crate::installer::current_binaries()
            .ok()
            .flatten()
            .unwrap_or_else(|| self.state.borrow().binary.clone());
        let path = binary.join("ui/Featherkey.UI.exe");
        // SAFETY: Both null-terminated path buffers live through the synchronous ShellExecuteW call.
        unsafe {
            let result = ShellExecuteW(
                None,
                w!("open"),
                PCWSTR(crate::wide(&path.to_string_lossy()).as_ptr()),
                None,
                PCWSTR(crate::wide(&path.parent().unwrap().to_string_lossy()).as_ptr()),
                SW_SHOWNORMAL,
            );
            if let Some(error) = crate::runtime_log::shell_execute_error(result.0 as isize) {
                crate::runtime_log::io("settings.launch", &error);
            }
        }
    }
    pub fn set_mode(&self, chinese: bool) -> Result<()> {
        self.ascii_spacing_continuation.set(false);
        self.diagnostic("mode.set.request", None, None, Some(chinese as i32));
        let (thread, client, width, button) = {
            let s = self.state.borrow();
            (
                s.thread.clone().ok_or(E_FAIL)?,
                s.client,
                s.full_width,
                if s.mode_sink.is_none() {
                    s.button.clone()
                } else {
                    None
                },
            )
        };
        // SAFETY: This thread manager and client ID belong to the active TSF service.
        unsafe {
            let manager: ITfCompartmentMgr = thread.cast()?;
            let value = VARIANT::from(
                (if chinese { TF_CONVERSIONMODE_NATIVE } else { 0 }
                    | if width {
                        TF_CONVERSIONMODE_FULLSHAPE
                    } else {
                        0
                    }) as i32,
            );
            manager
                .GetCompartment(&GUID_COMPARTMENT_KEYBOARD_INPUTMODE_CONVERSION)?
                .SetValue(client, &value)?;
            manager
                .GetCompartment(&GUID_COMPARTMENT_KEYBOARD_OPENCLOSE)?
                .SetValue(client, &VARIANT::from(chinese as i32))?;
        }
        if let Some(button) = button {
            mode::refresh(&button);
        }
        self.diagnostic("mode.set.completed", None, None, Some(chinese as i32));
        Ok(())
    }
    pub(in crate::tsf) fn toggle(
        self: &Rc<Self>,
        input: Option<ITfContext>,
        source: ModeSwitch,
    ) -> Result<()> {
        let chinese = !self.chinese();
        let (context, retained_shift) = {
            let s = self.state.borrow();
            let context = s
                .context
                .clone()
                .filter(|_| s.composition.is_some() || !self.recovery.borrow().is_empty());
            let keyboard = s.prefs.number("input", "keyboard", 0);
            let retained_shift = source == ModeSwitch::Shift
                && (s.shift_ascii
                    || (!chinese
                        && s.phonetic_shift()
                        && (keyboard == 1 || keyboard == 0 && s.profile_layout == 0)
                        && !s.prefs.raw_key_mixing()
                        && !s.prefs.flag("input", "upstream_english", false)));
            (context, retained_shift)
        };
        let Some(context) = context else {
            self.clear_mode_candidates();
            self.set_mode(chinese)?;
            return self.notify_mode(input, chinese);
        };
        if retained_shift || !self.recovery.borrow().is_empty() {
            // Retained composition keys must follow the pending mode change.
            return self.dispatch_toggle(&context, source);
        }
        let current = context.clone();
        let data = self.clone();
        self.request_current(
            &context,
            TF_ES_ASYNCDONTCARE | TF_ES_READWRITE,
            move |cookie| {
                data.update_privacy(&current, cookie)?;
                data.toggle_in_session(&current, cookie, chinese, source)
            },
        )
    }
    fn clear_mode_candidates(&self) {
        let mut s = self.state.borrow_mut();
        s.associated.clear();
        if let Some(c) = &s.candidates {
            c.data.close();
        }
    }
    pub(in crate::tsf) fn toggle_in_session(
        self: &Rc<Self>,
        context: &ITfContext,
        cookie: u32,
        chinese: bool,
        source: ModeSwitch,
    ) -> Result<()> {
        self.clear_mode_candidates();
        if self.state.borrow().composition.is_some() {
            let out = {
                let mut s = self.state.borrow_mut();
                let phonetic_shift = source == ModeSwitch::Shift && s.phonetic_shift();
                let mut out = if phonetic_shift {
                    output(s.engine.perform(crate::broker::Op::ShiftMode {
                        to_english: !chinese,
                    }))?
                } else {
                    output(s.engine.reset(false))?
                };
                if !s.pinyin.pending.is_empty() || [1, 2, 3].contains(&s.special.mode) {
                    out.commit = s.snapshot.preedit.clone();
                }
                s.shift_ascii = phonetic_shift && !chinese && !out.preedit.is_empty();
                s.special.clear();
                s.pinyin.clear();
                s.raw_reading.clear();
                out
            };
            self.apply(context, cookie, out, false)?;
        }
        self.set_mode(chinese)?;
        if let Err(error) = self.notify_mode(Some(context.clone()), chinese) {
            crate::tsf::trace(format_args!("mode indicator: {error}"));
        }
        Ok(())
    }
    pub fn notify_mode(self: &Rc<Self>, input: Option<ITfContext>, chinese: bool) -> Result<()> {
        self.mode_cue.borrow_mut().shown(std::time::Instant::now());
        if !self
            .state
            .borrow()
            .prefs
            .flag("appearance", "mode_indicator", true)
        {
            return Ok(());
        }
        let revision = self.mode_revision.get() + 1;
        self.mode_revision.set(revision);
        // SAFETY: Query the retained manager on its TSF thread.
        let input = input.or_else(|| unsafe {
            self.state
                .borrow()
                .thread
                .as_ref()?
                .GetFocus()
                .ok()?
                .GetTop()
                .ok()
        });
        let Some(context) = input else {
            return Ok(());
        };
        let current = context.clone();
        let data = self.clone();
        self.request(
            &context,
            TF_ES_READ | TF_ES_ASYNCDONTCARE,
            // SAFETY: TSF grants read access to the retained context for this callback.
            move |cookie| unsafe {
                if revision != data.mode_revision.get() || data.chinese() != chinese {
                    return Ok(());
                }
                let range = range(selection(&current, cookie)?);
                range.Collapse(cookie, TF_ANCHOR_END)?;
                let view = current.GetActiveView()?;
                let mut caret = RECT::default();
                let mut clipped = BOOL::default();
                view.GetTextExt(cookie, &range, &mut caret, &mut clipped)?;
                if clipped.as_bool() || caret == RECT::default() {
                    return Ok(());
                }
                let owner = view.GetWnd().unwrap_or_default();
                let _ = physical(owner, &mut caret);
                data.indicator.borrow_mut().show(
                    caret,
                    if owner.is_invalid() {
                        96
                    } else {
                        GetDpiForWindow(owner)
                    },
                    chinese,
                )
            },
        )
    }
}
