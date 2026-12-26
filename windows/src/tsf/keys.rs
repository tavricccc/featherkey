use super::service::{compartment, output, pick_associated, Data, ModeSwitch, Service_Impl, State};
use crate::{
    engine::Snapshot,
    input::{self, Special},
};
use shanjie_core::ffi::ShanjieKey;
use std::rc::Rc;
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        UI::{Input::KeyboardAndMouse::*, TextServices::*},
    },
};
fn pages(s: &State) -> bool {
    let mut modifiers = unsafe { crate::bridge::key_modifiers() };
    if !s.prefs.flag("input", "caps_lock_english", false) {
        modifiers &= !16;
    }
    if s.special.mode != 0 { false }
    else { input::pages_candidates(&if s.associated.active() { s.associated.view() } else { s.snapshot.clone() }, modifiers) }
}
mod preserved;
mod sink;
mod state;
#[cfg(test)]
mod tests;
pub use state::{numpad_literal, shift};
use state::{other_held, page_key, physical_shift, plain_shortcut, system_shortcut};
pub(super) use state::{ascii_key, held, translate};

pub(super) enum KeyAction {
    Pass,
    Ime,
    English(char),
    ComposedAscii(ShanjieKey),
    CommitSymbol(char),
}

impl KeyAction {
    fn ime(handled: bool) -> Self {
        if handled { Self::Ime } else { Self::Pass }
    }
}


/// Only Tab actions that are known to belong to the IME may wait for a write lock.
fn tab_can_defer(s: &State, key: ShanjieKey) -> bool {
    let out = &s.snapshot;
    if s.special.mode != 0 {
        return true;
    }
    if key.modifiers & !1 != 0 || s.associated.active() {
        return false;
    }
    // Upstream scheme 1 (the Windows template) keeps Tab and Shift+Tab in a composition (rules 8m and 21m).
    if s.prefs.get("profile", "interaction", "windows") == "windows" && !s.snapshot.preedit.is_empty() {
        return true;
    }
    if out.prediction && !out.reading_hint && !out.candidates.is_empty() {
        return key.modifiers == 0 || out.selected.is_some();
    }
    // Upstream scheme 0 closes an open list on Tab, sends the composition and passes the key on, so it cannot wait.
    !s.prefs.zhuyin_only() && out.candidates.is_empty() && input::pending(out)
        && out.english_run_utf16_len == 0 && !s.engine.mixed_pending()
}
impl Data {
    pub(super) fn key_action(
        self: &Rc<Self>,
        context: &ITfContext,
        vk: WPARAM,
        flags: LPARAM,
    ) -> Result<KeyAction> {
        if system_shortcut(vk) {
            self.diagnostic("wants.system_shortcut",Some(context),Some(vk),Some(0));
            return Ok(KeyAction::Pass);
        }
        unsafe {
            let status = context.GetStatus()?;
            if status.dwDynamicFlags & TF_SD_READONLY != 0 {
                self.diagnostic("wants.readonly",Some(context),Some(vk),Some(0));
                return Ok(KeyAction::Pass);
            }
            if compartment(context, &GUID_COMPARTMENT_KEYBOARD_DISABLED) {
                self.diagnostic("wants.disabled",Some(context),Some(vk),Some(0));
                return Ok(KeyAction::Pass);
            }
            if compartment(context, &GUID_COMPARTMENT_EMPTYCONTEXT) {
                self.diagnostic("wants.empty_context",Some(context),Some(vk),Some(0));
                return Ok(KeyAction::Pass);
            }
            if vk.0 == VK_ESCAPE.0 as usize && (self.is_retiring(context) || !self.recovery.borrow().is_empty() || self.profile_update.borrow().is_some()) { return Ok(KeyAction::Ime); }
            if self.add_word_shortcut(vk) || self.popup_accepts(vk) || self.panel_takes(vk) { return Ok(KeyAction::Ime); }
            if self.email_key(context, vk) { return Ok(KeyAction::Ime); }
            let s = self.state.borrow();
            let p = &s.prefs;
            let physical = if vk.0 == 16 {
                MapVirtualKeyW(((flags.0 >> 16) & 255) as u32, MAPVK_VSC_TO_VK_EX)
            } else {
                vk.0 as u32
            };
            let side = p.number("shortcuts", "shift_side", 0);
            #[cfg(feature = "input-diagnostics")]
            if shift(vk) {
                self.diagnostic_shift_probe(vk,flags,physical,side,p.flag("shortcuts","shift_toggle",true));
            }
            if p.flag("shortcuts", "shift_toggle", true)
                && shift(vk)
                && (side == 0 || physical == if side == 1 { 160 } else { 161 })
                && !held(VK_CONTROL)
                && !held(VK_MENU)
            {
                return Ok(KeyAction::Ime);
            }
            if (p.flag("shortcuts", "ctrl_space_toggle", false)
                && plain_shortcut(vk, VK_CONTROL, VK_SHIFT))
                || ((s.snapshot.english_run_utf16_len != 0 || p.flag("shortcuts", "shift_space_toggle", true))
                    && plain_shortcut(vk, VK_SHIFT, VK_CONTROL))
            {
                return Ok(KeyAction::Ime);
            }
            let Some(mut key) = translate(vk, flags) else {
                self.ascii_spacing_continuation.set(false);
                if page_key(vk).is_some() && s.context.as_ref() == Some(context) && pages(&s) {
                    return Ok(KeyAction::Ime);
                }
                return Ok(KeyAction::Pass);
            };
            let chinese = s
                .thread
                .as_ref()
                .is_some_and(|t| compartment(t, &GUID_COMPARTMENT_KEYBOARD_OPENCLOSE));
            // The symbol panel opens in either input mode.
            if input::symbol_shortcut(key, p) {
                return Ok(KeyAction::Ime);
            }
            if !chinese && s.shift_ascii && s.context.as_ref() == Some(context) {
                if key.modifiers & 14 != 0 {
                    return Ok(KeyAction::Pass);
                }
                if key.kind == 1 {
                    let Some(ch) = ascii_key(vk, flags)? else { return Ok(KeyAction::Pass); };
                    key.ch = ch as u32;
                } else if key.kind > 12 || key.modifiers & 1 != 0 {
                    return Ok(KeyAction::Pass);
                }
                key.modifiers = 0;
                return Ok(KeyAction::ComposedAscii(key));
            }
            if s.full_width && !chinese && !held(VK_CONTROL) && !held(VK_MENU) {
                return Ok(KeyAction::ime([1, 2].contains(&key.kind)));
            }
            if !chinese {
                if s.full_width || key.kind != 1 || key.modifiers & 14 != 0 {
                    self.ascii_spacing_continuation.set(false);
                    return Ok(KeyAction::Pass);
                }
                if !self.ascii_spacing_host || !p.flag("input", "cjk_spacing", false)
                    || !s.snapshot.preedit.is_empty() || s.composition.is_some()
                    || (s.context.as_ref() == Some(context) && self.ascii_spacing_continuation.get())
                {
                    return Ok(KeyAction::Pass);
                }
                return Ok(ascii_key(vk, flags).ok().flatten().filter(char::is_ascii_alphanumeric)
                    .map_or(KeyAction::Pass, KeyAction::English));
            }
            if !p.flag("input", "caps_lock_english", false) {
                key.modifiers &= !16;
            }
            if s.special.mode == 0 && numpad_literal(vk, key, &s.snapshot) {
                let ch = char::from_u32(key.ch).unwrap();
                if matches!(ch, '/' | '*' | '-' | '+' | '.')
                    && s.snapshot.preedit.is_empty()
                    && p.get("profile", "interaction", "windows") == "windows"
                    && !p.flag("punctuation", "symbols_in_composition", false)
                {
                    // In full-width mode the TIP still types the converted character. An open list (associations
                    // after a commit) must close, so the TIP sends the symbol itself rather than leave the list up.
                    let listed = s.associated.active() || !s.snapshot.candidates.is_empty();
                    return Ok(if s.full_width || listed { KeyAction::CommitSymbol(ch) } else { KeyAction::Pass });
                }
                return Ok(KeyAction::Ime);
            }
            if Special::starts(key, p) {
                return Ok(KeyAction::Ime);
            }
            if key.modifiers & 12 != 0 {
                return Ok(KeyAction::Pass);
            }
            if key.modifiers & 2 != 0 {
                if s.special.mode != 0 {
                    return Ok(KeyAction::Pass);
                }
                return Ok(KeyAction::ime((p.flag("shortcuts", "ctrl_punctuation", true)
                    && input::is_punctuation(key))
                    || (p.flag("shortcuts", "ctrl_backslash", false)
                        && key.kind == 1
                        && key.ch == 92
                        && key.modifiers == 2)
                    || (p.flag("shortcuts", "forget_candidate", false)
                        && p.flag("input", "learning", true)
                        && key.kind == 4
                        && key.modifiers == 3
                        && s.snapshot.selected.is_some())));
            }
            if key.kind == 13 {
                return Ok(KeyAction::ime(s.context.as_ref() == Some(context)
                    && (!s.snapshot.preedit.is_empty() || tab_can_defer(&s, key))));
            }
            if s.associated.handles(key)
                || s.special.mode != 0
                || !s.snapshot.preedit.is_empty()
                || ((2..=13).contains(&key.kind) && !self.recovery.borrow().is_empty())
            {
                return Ok(KeyAction::Ime);
            }
            // Full width types a key the core passes on itself, so it keeps them.
            if !s.full_width && shanjie_shell::input::IdleKeys::from_profile(p).passes(key) {
                return Ok(KeyAction::Pass);
            }
            Ok(KeyAction::ime(key.kind == 1
                && (key.modifiers & 30 == 0
                    || (p.flag("input", "caps_lock_english", false)
                        && key.modifiers & 16 != 0
                        && key.modifiers & 14 == 0)
                    || (p.flag("shortcuts", "ctrl_punctuation", true)
                        && input::is_punctuation(key)))))
        }
    }
    pub(super) fn can_defer_tab(&self, vk: WPARAM, flags: LPARAM) -> bool {
        let s = self.state.borrow();
        let mut key = translate(vk, flags).expect("Tab has a TSF key mapping");
        if !s.prefs.flag("input", "caps_lock_english", false) {
            key.modifiers &= !16;
        }
        tab_can_defer(&s, key)
    }
    pub(super) fn shift_down(&self, vk: WPARAM, flags: LPARAM) {
        if self.state.borrow().shift_tap && self.state.borrow().shift_physical != physical_shift(vk,flags) {
            self.state.borrow_mut().shift_used = true;
        }
        if flags.0 & (1 << 30) == 0 && !self.state.borrow().shift_tap {
            let physical = physical_shift(vk, flags);
            let mut s = self.state.borrow_mut();
            s.shift_tap = true;
            s.shift_used = other_held(physical);
            s.shift_physical = physical;
            s.shift_epoch = super::modifiers::epoch();
        }
    }
    pub(super) fn commit_text(self: &Rc<Self>, context: &ITfContext, cookie: u32, text: &str) -> Result<bool> {
        let mut out = {
            let mut s = self.state.borrow_mut();
            s.associated.clear();
            output(s.engine.reset(false))?
        };
        out.commit.push_str(text);
        out.handled = true;
        self.apply(context, cookie, out, false)?;
        Ok(true)
    }

    pub(super) fn key_down(
        self: &Rc<Self>,
        context: &ITfContext,
        cookie: u32,
        vk: WPARAM,
        flags: LPARAM,
    ) -> Result<bool> {
        self.mode_revision.set(self.mode_revision.get() + 1);
        unsafe { self.indicator.borrow_mut().hide(); }
        if self.email_action(context, cookie, vk, None)? { return Ok(true); }
        let symbol = match self.key_action(context, vk, flags)? {
            KeyAction::Ime => None,
            KeyAction::ComposedAscii(key) => {
                let out = output(self.state.borrow_mut().engine.key(key))?;
                let handled = out.handled;
                self.apply(context, cookie, out, false)?;
                return Ok(handled);
            }
            KeyAction::CommitSymbol(ch) => Some(ch),
            _ => return Ok(false),
        };
        let p = self.state.borrow().prefs.clone();
        if p.flag("shortcuts", "ctrl_space_toggle", false)
            && plain_shortcut(vk, VK_CONTROL, VK_SHIFT)
        {
            if flags.0 & (1 << 30) == 0 {
                self.toggle_in_session(context, cookie, !self.chinese(), ModeSwitch::Command)?;
            }
            return Ok(true);
        }
        let english_run = self.state.borrow().snapshot.english_run_utf16_len != 0;
        if plain_shortcut(vk, VK_SHIFT, VK_CONTROL) && english_run {
            let out = output(self.state.borrow_mut().engine.perform(crate::broker::Op::Space))?;
            self.apply(context, cookie, out, false)?;
            return Ok(true);
        }
        if p.flag("shortcuts", "shift_space_toggle", true) && plain_shortcut(vk, VK_SHIFT, VK_CONTROL) {
            if flags.0 & (1 << 30) == 0 {
                let width = self.state.borrow().full_width;
                self.state.borrow_mut().full_width = !width;
                self.set_mode(self.chinese())?;
                let mut out = self.state.borrow().snapshot.clone();
                if !out.preedit.is_empty() {
                    out.commit.clear();
                    out.handled = true;
                    self.apply(context, cookie, out, false)?;
                }
            }
            return Ok(true);
        }
        // The host can also change the open/close compartment directly.
        if self.state.borrow().shift_ascii && self.chinese() {
            let out = {
                let mut s = self.state.borrow_mut();
                let out = output(s.engine.perform(crate::broker::Op::ShiftMode { to_english: false }))?;
                s.shift_ascii = false;
                out
            };
            self.apply(context, cookie, out, false)?;
        }
        if let Some(ch) = symbol {
            return self.commit_text(context, cookie, ch.encode_utf8(&mut [0; 4]));
        }
        if let Some(forward) = page_key(vk) {
            self.page_at(context, cookie, forward)?;
            return Ok(true);
        }
        let mut key = translate(vk, flags).ok_or(E_FAIL)?;
        if !p.flag("input", "caps_lock_english", false) {
            key.modifiers &= !16;
        }
        let root_panel = self.state.borrow().candidates.as_ref().map(|panel| panel.data.clone());
        if let Some(panel) = &root_panel {
            use super::candidates::RootKeyAction;
            match panel.root_key(key)? {
                RootKeyAction::Handled => return Ok(true),
                RootKeyAction::Pick(character) => {
                    self.pick_root_at(context, cookie, character)?;
                    return Ok(true);
                }
                RootKeyAction::Pass => {}
            }
        }
        let state = self.state.borrow().snapshot.clone();
        if self.email_literal(context, cookie, key, &state, (vk, flags))? { return Ok(true); }
        // During code entry a keypad digit is part of the code, handled with the special input below.
        let numpad = self.chinese() && self.state.borrow().special.mode == 0 && numpad_literal(vk, key, &state);
        if numpad || (p.flag("shortcuts", "ctrl_punctuation", true) && input::is_punctuation(key)) {
            let _ = self.idle_left_context(context, cookie, false);
            let mark = if numpad { char::from_u32(key.ch).unwrap().to_string() } else { input::punctuation(key).into() };
            let out = {
                let mut s = self.state.borrow_mut();
                let unfinished = numpad && input::pending(&s.snapshot);
                s.raw_reading.clear();
                s.associated.clear();
                // A keypad character must not drop an unfinished reading: commit it, then the character.
                if unfinished {
                    let mut out = output(s.engine.reset(false))?;
                    out.commit.push_str(&mark);
                    out
                } else {
                    output(s.engine.perform(crate::broker::Op::Punctuation(mark)))?
                }
            };
            self.apply(context, cookie, out, false)?;
            return Ok(true);
        }
        if self.state.borrow().associated.handles(key) {
            let out = {
                let mut s = self.state.borrow_mut();
                if key.kind == 1 {
                    pick_associated(&mut s, input::candidate_digit(key.ch).unwrap() as u32)?
                } else {
                    s.associated.key(key)
                }
            };
            self.apply(context, cookie, out, false)?;
            return Ok(true);
        }
        if self.state.borrow().associated.active() {
            let mut s = self.state.borrow_mut();
            s.associated.clear();
            s.association_caret = None;
            s.snapshot.associated = false;
            s.snapshot.candidates.clear();
            if let Some(c) = &s.candidates {
                c.data.close();
            }
        }
        if self.state.borrow().special.mode != 0 || Special::starts(key, &p) {
            let out = {
                let mut s = self.state.borrow_mut();
                let pending = if s.special.mode == 0 {
                    let pending = output(s.engine.reset(false))?;
                    s.raw_reading.clear();
                    pending
                } else {
                    Snapshot::default()
                };
                let backquote = s.special.mode == 1;
                let mut out = s.special.key(key, &p);
                if backquote && s.special.mode == 0 && !out.preedit.is_empty() {
                    out = output(s.engine.perform(crate::broker::Op::Punctuation(out.preedit)))?;
                }
                out.commit = pending.commit + &out.commit;
                out
            };
            self.apply(context, cookie, out, false)?;
            return Ok(true);
        }
        let selected = !state.candidates.is_empty()
            && state.selected.is_some()
            && key.modifiers == 0
            && (key.kind == 3 || (key.kind == 1 && input::candidate_digit(key.ch).is_some()));
        let up_on_prediction = key.kind == 9 && state.prediction;
        key = input::candidate_key(
            key,
            &state,
            p.get("profile", "interaction", "windows") == "windows",
        );
        let collapse_prediction = up_on_prediction && key.kind == 6;
        if p.flag("shortcuts", "forget_candidate", false)
            && p.flag("input", "learning", true)
            && key.kind == 4
            && key.modifiers == 3
            && state.selected.is_some()
        {
            key.modifiers = 8;
        }
        let english = p.flag("input", "caps_lock_english", false)
            && key.modifiers & 16 != 0
            && key.modifiers & 14 == 0
            && [1, 2].contains(&key.kind);
        let mixed_letter = (p.flag("input", "mixed_input", false) || p.flag("input", "upstream_english", false))
            && key.kind == 1
            && (key.ch as u8).is_ascii_alphabetic()
            && key.modifiers & 14 == 0
            && !english;
        let latin = if mixed_letter {
            let mut keyboard = [0u8; 256];
            let mut text = [0u16; 4];
            unsafe {
                GetKeyboardState(&mut keyboard)?;
                let n = ToUnicodeEx(
                    vk.0 as u32,
                    ((flags.0 >> 16) & 255) as u32,
                    &keyboard,
                    &mut text,
                    4,
                    Some(GetKeyboardLayout(0)),
                );
                (n == 1)
                    .then(|| char::from_u32(text[0] as u32))
                    .flatten()
                    .filter(|ch| ch.is_ascii_alphabetic())
            }
        } else {
            None
        };
        // Shift with a symbol or letter is upstream's (rules 2, 2m and 2n); only English modes send the key as typed.
        if (self.state.borrow().full_width && !self.chinese()) || english {
            let Some(ch) = ascii_key(vk, flags)? else {
                return Ok(false);
            };
            let _ = self.idle_left_context(context, cookie, false);
            return self.commit_text(context, cookie, ch.encode_utf8(&mut [0; 4]));
        }
        {
            let core_context = p.flag("input", "context", true);
            if let Some(value) = self.idle_left_context(context, cookie, core_context).filter(|_| core_context) {
                output(self.state.borrow_mut().engine.perform(crate::broker::Op::Context(value)))?;
            }
            let out = {
                let mut s = self.state.borrow_mut();
                let out = {
                    let mut raw = s.raw_reading.clone();
                    if key.kind == 4 {
                        raw.pop();
                    }
                    if key.kind == 1 && key.modifiers == 0 {
                        raw.push(key.ch as u8 as char);
                    } else if key.kind == 2 && key.modifiers == 0 {
                        raw.push(' ');
                    }
                    if key.modifiers == 0
                        && (vk.0 == VK_LEFT.0 as usize || vk.0 == VK_RIGHT.0 as usize)
                        && s.snapshot.prediction && s.snapshot.selected.is_none()
                        && s.candidates.as_ref().is_some_and(|panel| panel.data.has_root_preview())
                    {
                        key.modifiers = shanjie_core::engine::WINDOWS_KEEP_ROOT_PREDICTIONS;
                    }
                    let out = if let Some(out) = s.engine.key_with_latin(key, latin) {
                        out
                    } else {
                        // Raw-reading fallback is only for invalid phonetic input.
                        // Transport failure or a busy learning writer retains the key.
                        if s.engine.failure() != Some(crate::engine::Failure::Failed) {
                            return Err(E_FAIL.into());
                        }
                        if !p.flag("input", "alphanumeric", true)
                            || raw.is_empty()
                            || !input::pending(&s.snapshot)
                        {
                            return Err(E_FAIL.into());
                        }
                        let mut units: Vec<_> = s.snapshot.preedit.encode_utf16().collect();
                        let end = (s.snapshot.cursor as usize).min(units.len());
                        let mut start = end;
                        while start > 0
                            && ((0x3105..=0x312f).contains(&units[start - 1])
                                || [0x2ca, 0x2c7, 0x2cb, 0x2d9].contains(&units[start - 1]))
                        {
                            start -= 1;
                        }
                        units.splice(start..end, raw.encode_utf16());
                        Snapshot {
                            handled: true,
                            commit: String::from_utf16(&units).unwrap(),
                            ..Default::default()
                        }
                    };
                    s.raw_reading = if input::pending(&out) {
                        raw
                    } else {
                        String::new()
                    };
                    out
                };
                out
            };
            let mut out = out;
            // Upstream scheme 1 passes Shift+letters and symbols on with nothing composed (K8); with
            // symbols_in_composition the core keeps symbol keys instead. Full width still types a
            // passed-through key full-width.
            if !out.handled && out.commit.is_empty() && out.preedit.is_empty() && key.kind == 1 && key.modifiers & 14 == 0
                && self.state.borrow().full_width
            {
                if let Some(ch) = ascii_key(vk, flags)? {
                    out.commit.push(ch);
                    out.handled = true;
                }
            }
            let was_handled = out.handled;
            if let Some(panel) = root_panel.filter(|_| collapse_prediction) {
                panel.collapse_prediction(&out.preedit);
            }
            self.apply(
                context,
                cookie,
                out,
                selected && !state.prediction && key.kind != 3,
            )?;
            Ok(was_handled)
        }
    }
}
