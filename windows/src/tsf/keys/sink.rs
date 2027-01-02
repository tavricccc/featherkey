//! The TSF key sink: what runs before and after the text service handles a key.
use super::*;

impl Data {
    fn ctrl_event(
        self: &Rc<Self>,
        context: Option<&ITfContext>,
        key: WPARAM,
        flags: LPARAM,
        down: bool,
    ) -> Result<()> {
        // The ready coordinator is the single gesture owner. Without it the
        // existing TSF route remains available for editable fields. Any other key only ends
        // a gesture, without looking up that window or the keyboard on every stroke.
        if ![0x11, 0xa2, 0xa3].contains(&key.0) || crate::word_helper::running() {
            self.ctrl_gesture.borrow_mut().reset();
            return Ok(());
        }
        let p = self.state.borrow().prefs.clone();
        if !p.flag("shortcuts", "add_word", true)
            || p.number("shortcuts", "add_word_shortcut", 0) != 0
        {
            return Ok(());
        }
        let physical = if key.0 == 17 {
            if flags.0 & (1 << 24) != 0 {
                0xa3
            } else {
                0xa2
            }
        } else {
            key.0
        };
        let side = p.number("shortcuts", "add_word_side", 0);
        let pure = (side == 0 || physical == if side == 1 { 0xa2 } else { 0xa3 })
            && !(1..=254).any(|vk| ![17, physical].contains(&vk) && held(VIRTUAL_KEY(vk as u16)));
        let fired = self.ctrl_gesture.borrow_mut().observe(
            physical,
            down,
            flags.0 & (1 << 30) != 0,
            crate::tsf::modifiers::control_epoch(),
            pure,
            p.number("shortcuts", "add_word_interval", 450)
                .clamp(200, 1000),
        );
        #[cfg(feature = "input-diagnostics")]
        if crate::input_diagnostics::enabled() {
            crate::input_diagnostics::emit(
                "ctrl.gesture",
                serde_json::json!({
                    "physical_side":if physical==0xa2 {"LEFT"} else {"RIGHT"},
                    "configured_side":side,"down":down,"pure":pure,"fired":fired,
                    "interval":p.number("shortcuts","add_word_interval",450).clamp(200,1000),
                    "observer_epoch":crate::tsf::modifiers::control_epoch(),"has_context":context.is_some(),
                    "message":crate::input_diagnostics::key_metadata(key.0,flags.0)
                }),
            );
        }
        if fired {
            if let Some(context) = context {
                self.show_word(context)?;
            }
        }
        Ok(())
    }
    pub(super) fn add_word_shortcut(&self, vk: WPARAM) -> bool {
        if vk.0 != VK_F12.0 as usize || crate::word_helper::running() {
            return false;
        }
        let s = self.state.borrow();
        s.prefs.flag("shortcuts", "add_word", true)
            && s.prefs.number("shortcuts", "add_word_shortcut", 0) == 1
            && held(VK_CONTROL)
            && held(VK_SHIFT)
            && !held(VK_MENU)
    }
    fn observe_modifier(&self, key: WPARAM, down: bool) {
        if !shift(key) && self.state.borrow().shift_tap {
            self.state.borrow_mut().shift_used = true;
        }
        if !down && !shift(key) {
            self.state.borrow_mut().shift_used = true;
        }
    }
}

impl ITfKeyEventSink_Impl for Service_Impl {
    fn OnSetFocus(&self, focused: BOOL) -> Result<()> {
        self.data
            .diagnostic("key_focus", None, None, Some(focused.0));
        if !focused.as_bool() {
            self.data.cancel()?;
        }
        Ok(())
    }
    fn OnTestKeyDown(&self, context: Ref<ITfContext>, key: WPARAM, flags: LPARAM) -> Result<BOOL> {
        self.data
            .diagnostic("test_down.enter", context.as_ref(), Some(key), None);
        self.data.key_handoff(context.as_ref())?;
        self.data.observe_modifier(key, true);
        self.data.ctrl_event(context.as_ref(), key, flags, true)?;
        if !self.data.popup_accepts(key) && ![16, 17, 160, 161, 162, 163].contains(&key.0) {
            self.data.close_word();
        }
        if system_shortcut(key) {
            self.data.close_email();
            self.data.ascii_spacing_continuation.set(false);
            return Ok(false.into());
        }
        self.data.poll_rebuild_before_key();
        let context = context.ok()?;
        self.data.observe_english(context, key, flags);
        let result = self
            .data
            .key_action(context, key, flags)
            .map(|action| match action {
                KeyAction::Pass => false,
                KeyAction::English(_) => self.data.english_spacing_applies(context),
                _ => true,
            });
        self.data.diagnostic(
            "test_down.exit",
            Some(context),
            Some(key),
            Some(match &result {
                Ok(v) => *v as i32,
                Err(e) => e.code().0,
            }),
        );
        if matches!(result, Ok(false)) {
            self.data.cue_mode(Some(context), key, flags);
        }
        Ok(result?.into())
    }
    fn OnTestKeyUp(&self, context: Ref<ITfContext>, key: WPARAM, flags: LPARAM) -> Result<BOOL> {
        self.data
            .diagnostic("test_up.enter", context.as_ref(), Some(key), None);
        self.data.key_handoff(context.as_ref())?;
        self.data.observe_modifier(key, false);
        self.data.ctrl_event(context.as_ref(), key, flags, false)?;
        let result = shift(key) && self.data.state.borrow().shift_tap;
        self.data.diagnostic(
            "test_up.exit",
            context.as_ref(),
            Some(key),
            Some(result as i32),
        );
        Ok(result.into())
    }
    fn OnKeyDown(&self, context: Ref<ITfContext>, key: WPARAM, flags: LPARAM) -> Result<BOOL> {
        self.data
            .diagnostic("down.enter", context.as_ref(), Some(key), None);
        self.data.key_handoff(context.as_ref())?;
        self.data.poll_rebuild_before_key();
        self.data.observe_modifier(key, true);
        self.data.ctrl_event(context.as_ref(), key, flags, true)?;
        if self.data.add_word_shortcut(key) {
            if flags.0 & (1 << 30) == 0 {
                self.data.show_word(context.ok()?)?;
            }
            return Ok(true.into());
        }
        if self.data.popup_accepts(key) {
            let ch = translate(key, flags).and_then(|k| char::from_u32(k.ch));
            if let Some(popup) = self.data.word_popup.borrow().as_ref() {
                popup.key(key.0, ch, held(VK_CONTROL));
            }
            return Ok(true.into());
        }
        if system_shortcut(key) {
            self.data.ascii_spacing_continuation.set(false);
            return Ok(false.into());
        }
        if self.data.panel_key_down(context.ok()?, key, flags)? {
            return Ok(true.into());
        }
        #[cfg(feature = "rerank-timing")]
        let (tip_seq, tip_is_enter) = {
            let seq = crate::rerank_timing::next_tip_key_seq();
            let is_enter = (key.0 == VK_RETURN.0 as usize) as u8;
            crate::rerank_timing::record(
                crate::rerank_timing::ROLE_TIP,
                crate::rerank_timing::EV_KEY_START,
                seq,
                0,
                0,
                0,
                is_enter,
                0,
            );
            (seq, is_enter)
        };
        let result = self.data.dispatch_key(context.ok()?, key, flags);
        self.data.cue_mode(context.as_ref(), key, flags);
        #[cfg(feature = "rerank-timing")]
        {
            let (pending, job_id) = self.data.state.try_borrow().map_or((false, 0), |s| {
                (
                    s.snapshot.rerank,
                    s.engine.current_rerank_job_id().unwrap_or(0),
                )
            });
            let handled_flag = result.as_ref().map_or(0u16, |v| *v as u16);
            crate::rerank_timing::record(
                crate::rerank_timing::ROLE_TIP,
                crate::rerank_timing::EV_KEY_END,
                tip_seq,
                job_id,
                0,
                0,
                tip_is_enter | ((pending as u8) << 1),
                handled_flag,
            );
        }
        self.data.diagnostic(
            "down.exit",
            context.as_ref(),
            Some(key),
            Some(match &result {
                Ok(v) => *v as i32,
                Err(e) => e.code().0,
            }),
        );
        match result {
            Ok(handled) => Ok(handled.into()),
            Err(e) => {
                crate::tsf::trace(format_args!("key: {e}"));
                Ok((key.0 != VK_TAB.0 as usize).into())
            }
        }
    }
    fn OnKeyUp(&self, context: Ref<ITfContext>, key: WPARAM, flags: LPARAM) -> Result<BOOL> {
        self.data
            .diagnostic("up.enter", context.as_ref(), Some(key), None);
        self.data.key_handoff(context.as_ref())?;
        self.data.observe_modifier(key, false);
        self.data.ctrl_event(context.as_ref(), key, flags, false)?;
        if shift(key) && self.data.state.borrow().shift_tap {
            #[cfg(feature = "input-diagnostics")]
            if crate::input_diagnostics::enabled() {
                let s = self.data.state.borrow();
                crate::input_diagnostics::emit(
                    "shift.decision",
                    serde_json::json!({
                    "physical_released":physical_shift(key,flags),"physical_started":s.shift_physical,
                    "used":s.shift_used,"epoch_started":s.shift_epoch,"epoch_now":crate::tsf::modifiers::epoch(),
                    "other_key_held":other_held(s.shift_physical)}),
                );
            }
            let toggle = {
                let mut s = self.data.state.borrow_mut();
                s.shift_tap = false;
                let toggle = !s.shift_used
                    && s.shift_epoch == crate::tsf::modifiers::epoch()
                    && s.shift_physical == physical_shift(key, flags)
                    && !other_held(s.shift_physical);
                s.shift_used = false;
                toggle
            };
            if toggle {
                self.data
                    .diagnostic("shift.toggle", context.as_ref(), Some(key), Some(1));
                self.data
                    .toggle(context.as_ref().cloned(), ModeSwitch::Shift)?;
            } else {
                self.data
                    .diagnostic("shift.cancelled", context.as_ref(), Some(key), Some(0));
            }
            self.data
                .diagnostic("up.exit", context.as_ref(), Some(key), Some(1));
            return Ok(true.into());
        }
        self.data
            .diagnostic("up.exit", context.as_ref(), Some(key), Some(0));
        Ok(false.into())
    }
    fn OnPreservedKey(&self, context: Ref<ITfContext>, id: *const GUID) -> Result<BOOL> {
        self.handle_preserved_key(context, id)
    }
}
