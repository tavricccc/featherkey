//! What closes the open panel: another app coming to the foreground, or a click elsewhere in this one.
use std::cell::Cell;
use windows::Win32::{
    Foundation::*,
    System::Threading::{GetCurrentProcessId, GetCurrentThreadId},
    UI::{
        Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK},
        WindowsAndMessaging::*,
    },
};

/// Posted to the panel's window to destroy it.
pub(super) const CLOSE: u32 = WM_APP + 1;

/// The hooks that close the open panel; they carry no context, so they find it here.
#[derive(Clone, Copy)]
struct Open {
    window: HWND,
    foreground: HWINEVENTHOOK,
    mouse: HHOOK,
}

thread_local! {
    static OPEN: Cell<Option<Open>> = const { Cell::new(None) };
}

/// Closes the panel once the current message is done.
pub(super) fn close(window: HWND) {
    // SAFETY: Posts to this thread's own panel window.
    unsafe {
        let _ = PostMessageW(Some(window), CLOSE, WPARAM(0), LPARAM(0));
    }
}

/// Closes the panel when another app comes to the foreground or this app is clicked elsewhere.
pub(super) unsafe fn watch(window: HWND) {
    let foreground = SetWinEventHook(
        EVENT_SYSTEM_FOREGROUND,
        EVENT_SYSTEM_FOREGROUND,
        None,
        Some(foreground),
        0,
        0,
        WINEVENT_OUTOFCONTEXT,
    );
    let mouse =
        SetWindowsHookExW(WH_MOUSE, Some(clicked), None, GetCurrentThreadId()).unwrap_or_default();
    OPEN.set(Some(Open {
        window,
        foreground,
        mouse,
    }));
}

pub(super) unsafe fn unwatch(window: HWND) {
    if let Some(open) = OPEN.get().filter(|open| open.window == window) {
        OPEN.set(None);
        let _ = UnhookWinEvent(open.foreground);
        if !open.mouse.is_invalid() {
            let _ = UnhookWindowsHookEx(open.mouse);
        }
    }
}

unsafe extern "system" fn foreground(
    _: HWINEVENTHOOK,
    _: u32,
    window: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    let Some(open) = OPEN.get().filter(|_| !window.is_invalid()) else {
        return;
    };
    let mut process = 0;
    GetWindowThreadProcessId(window, Some(&mut process));
    if process != GetCurrentProcessId() {
        close(open.window);
    }
}

unsafe extern "system" fn clicked(code: i32, message: WPARAM, data: LPARAM) -> LRESULT {
    let down = matches!(
        message.0 as u32,
        WM_LBUTTONDOWN
            | WM_RBUTTONDOWN
            | WM_MBUTTONDOWN
            | WM_NCLBUTTONDOWN
            | WM_NCRBUTTONDOWN
            | WM_NCMBUTTONDOWN
    );
    if code == HC_ACTION as i32 && down {
        if let Some(open) = OPEN.get() {
            // SAFETY: For HC_ACTION Windows passes a MOUSEHOOKSTRUCT that lives through this call.
            if (*(data.0 as *const MOUSEHOOKSTRUCT)).hwnd != open.window {
                close(open.window);
            }
        }
    }
    CallNextHookEx(None, code, message, data)
}
