//! Win+period while Featherkey is the input method of the focused window: the emoji panel opens in place of Windows'.
//! Anywhere else (another input method, an elevated app, the setting off) the keys go on to Windows untouched.
//!
//! A text service cannot reserve a Win combination, so the per-session helper watches for it with a low-level
//! keyboard hook. The hook looks at nothing but this one chord and has a thread of its own, so typing never waits
//! for the helper's other work.
use crate::native::{CHANNEL_CLASS, EMOJI_MESSAGE, EMOJI_OFFER};
use std::{cell::Cell, sync::mpsc, thread::JoinHandle};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        System::{LibraryLoader::GetModuleHandleW, Threading::GetCurrentThreadId},
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};

/// A key code no keyboard has. Pressed while Win is down, it keeps the release of Win from opening the Start menu.
const UNASSIGNED: VIRTUAL_KEY = VIRTUAL_KEY(0xe8);

thread_local! {
    /// The period of the last chord is still down, so its repeats and its release are the panel's as well.
    static TAKEN: Cell<bool> = const { Cell::new(false) };
}

/// The hook while the setting is on.
#[derive(Default)]
pub(crate) struct EmojiKey {
    running: Option<(u32, JoinHandle<()>)>,
}

impl EmojiKey {
    pub(crate) fn enable(&mut self, on: bool) {
        if !on {
            self.stop();
        } else if self
            .running
            .as_ref()
            .is_none_or(|(_, thread)| thread.is_finished())
        {
            self.running = start();
        }
    }

    fn stop(&mut self) {
        if let Some((id, thread)) = self.running.take() {
            // SAFETY: Posts to the hook thread, whose message queue exists once `start` has returned.
            let _ = unsafe { PostThreadMessageW(id, WM_QUIT, WPARAM(0), LPARAM(0)) };
            let _ = thread.join();
        }
    }
}

impl Drop for EmojiKey {
    fn drop(&mut self) {
        self.stop();
    }
}

fn start() -> Option<(u32, JoinHandle<()>)> {
    let (ready, started) = mpsc::channel();
    let thread = std::thread::Builder::new()
        .name("Featherkey emoji key".into())
        .spawn(move || {
            // SAFETY: The hook and its message loop belong to this thread, which removes the hook before it ends.
            unsafe {
                let mut message = MSG::default();
                // Creates the message queue the hook and `stop` need.
                let _ = PeekMessageW(&mut message, None, 0, 0, PM_NOREMOVE);
                let hook = GetModuleHandleW(None).and_then(|module| {
                    SetWindowsHookExW(WH_KEYBOARD_LL, Some(key), Some(HINSTANCE(module.0)), 0)
                });
                let hook = match hook {
                    Ok(hook) => hook,
                    Err(error) => {
                        crate::runtime_log::io(
                            "emoji.hook",
                            &std::io::Error::other(error.to_string()),
                        );
                        return;
                    }
                };
                let _ = ready.send(GetCurrentThreadId());
                while GetMessageW(&mut message, None, 0, 0).0 > 0 {
                    DispatchMessageW(&message);
                }
                let _ = UnhookWindowsHookEx(hook);
            }
        })
        .map_err(|error| crate::runtime_log::io("emoji.thread", &error))
        .ok()?;
    Some((started.recv().ok()?, thread))
}

unsafe extern "system" fn key(code: i32, message: WPARAM, data: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: For HC_ACTION Windows passes a KBDLLHOOKSTRUCT that lives through this call.
        let pressed = (*(data.0 as *const KBDLLHOOKSTRUCT)).vkCode;
        let down = matches!(message.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
        if pressed == VK_OEM_PERIOD.0 as u32 && take(down, || chord() && open_panel()) {
            return LRESULT(1);
        }
    }
    CallNextHookEx(None, code, message, data)
}

/// Whether the period belongs to the panel: from the press that opened it to its release.
fn take(down: bool, opens: impl FnOnce() -> bool) -> bool {
    if !down {
        return TAKEN.replace(false);
    }
    if !TAKEN.get() {
        TAKEN.set(opens());
    }
    TAKEN.get()
}

fn chord() -> bool {
    // SAFETY: Reads the physical key state.
    let held = |key: VIRTUAL_KEY| unsafe { GetAsyncKeyState(key.0 as i32) } as u16 & 0x8000 != 0;
    (held(VK_LWIN) || held(VK_RWIN)) && ![VK_CONTROL, VK_MENU, VK_SHIFT].into_iter().any(held)
}

/// Asks the text service of the focused window to open its panel; false when Featherkey is not active there.
fn open_panel() -> bool {
    let Some(channel) = focused_channel() else {
        return false;
    };
    // SAFETY: Posts a private message to our own window class and synthesizes one key without an effect of its own.
    unsafe {
        if PostMessageW(Some(channel), EMOJI_MESSAGE, WPARAM(0), LPARAM(0)).is_err() {
            return false;
        }
        let press = |flags| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: UNASSIGNED,
                    dwFlags: flags,
                    ..Default::default()
                },
            },
        };
        let keys = [press(KEYBD_EVENT_FLAGS(0)), press(KEYEVENTF_KEYUP)];
        SendInput(&keys, std::mem::size_of::<INPUT>() as i32);
    }
    true
}

/// The control window of the text service active on the focused window's thread. Windows deactivates the service, and
/// the window goes, when that thread switches to another input method.
fn focused_channel() -> Option<HWND> {
    // SAFETY: Read-only window queries; the callback writes to `found`, which outlives the enumeration.
    unsafe {
        let mut info = GUITHREADINFO {
            cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        GetGUIThreadInfo(0, &mut info).ok()?;
        let focused = if info.hwndFocus.is_invalid() {
            info.hwndActive
        } else {
            info.hwndFocus
        };
        let thread = GetWindowThreadProcessId(focused, None);
        if thread == 0 {
            return None;
        }
        let mut found = HWND::default();
        let _ = EnumThreadWindows(
            thread,
            Some(offers),
            LPARAM(&mut found as *mut HWND as isize),
        );
        (!found.is_invalid()).then_some(found)
    }
}

unsafe extern "system" fn offers(window: HWND, found: LPARAM) -> BOOL {
    if GetPropW(window, EMOJI_OFFER).is_invalid() {
        return true.into();
    }
    let mut class = [0u16; 64];
    let length = GetClassNameW(window, &mut class) as usize;
    if class[..length] != *CHANNEL_CLASS.as_wide() {
        return true.into();
    }
    // SAFETY: `focused_channel` passes a pointer to its live local.
    *(found.0 as *mut HWND) = window;
    false.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_accepted_period_is_kept_from_windows_until_its_release() {
        assert!(!take(true, || false), "another input method is active");
        assert!(!take(false, || unreachable!()));
        assert!(take(true, || true));
        assert!(take(true, || unreachable!()), "a repeat asks nobody again");
        assert!(take(false, || unreachable!()));
        assert!(!take(false, || unreachable!()));
    }
}
