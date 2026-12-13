//! Win32 popup (`HMENU`) and TSF `ITfMenu` helpers for the taskbar mode icon right-click menu.

use super::menu::{clamp_menu_point, MenuEntry};
use std::cell::Cell;
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::Threading::GetCurrentThreadId,
        UI::{
            Input::KeyboardAndMouse::{GetActiveWindow, GetFocus},
            TextServices::*,
            WindowsAndMessaging::*,
        },
    },
};

/// RAII wrapper ensuring `DestroyMenu` runs on every exit path.
pub(super) struct MenuGuard(pub HMENU);
impl Drop for MenuGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: Popup menu handle created by `CreatePopupMenu` and exclusively owned here.
            unsafe {
                let _ = DestroyMenu(self.0);
            }
        }
    }
}

/// RAII wrapper ensuring a transient fallback owner window is destroyed immediately after tracking.
pub(super) struct HwndGuard(pub HWND);
impl Drop for HwndGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: Transient hidden popup window created on this thread by `CreateWindowExW`.
            unsafe {
                let _ = DestroyWindow(self.0);
            }
        }
    }
}

/// RAII guard preventing nested modal popup menus from rapid right-clicks.
pub(super) struct MenuOpenGuard<'a>(pub &'a Cell<bool>);
impl Drop for MenuOpenGuard<'_> {
    fn drop(&mut self) {
        self.0.set(false);
    }
}

/// Builds a native Win32 `HMENU` matching `entries`.
pub(super) fn build_hmenu_from_entries(entries: &[MenuEntry]) -> Option<MenuGuard> {
    // SAFETY: Creates a fresh popup menu handle owned by `MenuGuard`.
    let raw = unsafe { CreatePopupMenu() }.ok()?;
    if raw.is_invalid() {
        return None;
    }
    let menu = MenuGuard(raw);
    for (idx, entry) in entries.iter().enumerate() {
        let pos = u32::try_from(idx).ok()?;
        match entry {
            MenuEntry::Separator => {
                let mii = MENUITEMINFOW {
                    cbSize: std::mem::size_of::<MENUITEMINFOW>() as u32,
                    fMask: MIIM_FTYPE,
                    fType: MFT_SEPARATOR,
                    ..Default::default()
                };
                // SAFETY: `menu.0` is a valid `HMENU` and `mii.cbSize` is initialized.
                unsafe {
                    InsertMenuItemW(menu.0, pos, true, &mii).ok()?;
                }
            }
            MenuEntry::Item {
                id,
                label,
                checked,
                radio,
                enabled,
            } => {
                let mut text: Vec<u16> = label.encode_utf16().chain([0]).collect();
                let f_type = MFT_STRING
                    | if *radio {
                        MFT_RADIOCHECK
                    } else {
                        MENU_ITEM_TYPE(0)
                    };
                let f_state = (if *checked { MFS_CHECKED } else { MFS_UNCHECKED })
                    | (if *enabled { MFS_ENABLED } else { MFS_GRAYED });
                let mii = MENUITEMINFOW {
                    cbSize: std::mem::size_of::<MENUITEMINFOW>() as u32,
                    fMask: MIIM_ID | MIIM_FTYPE | MIIM_STATE | MIIM_STRING,
                    fType: f_type,
                    fState: f_state,
                    wID: *id,
                    dwTypeData: PWSTR(text.as_mut_ptr()),
                    ..Default::default()
                };
                // SAFETY: `menu.0` is valid and `text` remains alive and NUL-terminated across `InsertMenuItemW`.
                unsafe {
                    InsertMenuItemW(menu.0, pos, true, &mii).ok()?;
                }
            }
        }
    }
    Some(menu)
}

/// Populates a TSF `ITfMenu` with `entries`.
pub(super) fn populate_tsf_menu(menu: &ITfMenu, entries: &[MenuEntry]) -> Result<()> {
    for entry in entries {
        match entry {
            MenuEntry::Separator => {
                // SAFETY: Live `ITfMenu`; separator takes empty text and null submenu pointer.
                unsafe {
                    menu.AddMenuItem(
                        0,
                        TF_LBMENUF_SEPARATOR,
                        HBITMAP::default(),
                        HBITMAP::default(),
                        &[],
                        std::ptr::null_mut(),
                    )?;
                }
            }
            MenuEntry::Item {
                id,
                label,
                checked,
                radio,
                enabled,
            } => {
                let mut flags = 0u32;
                if *checked {
                    flags |= if *radio {
                        TF_LBMENUF_RADIOCHECKED
                    } else {
                        TF_LBMENUF_CHECKED
                    };
                }
                if !*enabled {
                    flags |= TF_LBMENUF_GRAYED;
                }
                let text: Vec<u16> = label.encode_utf16().collect();
                // SAFETY: Live `ITfMenu` and valid UTF-16 slice (length passed by slice).
                unsafe {
                    menu.AddMenuItem(
                        *id,
                        flags,
                        HBITMAP::default(),
                        HBITMAP::default(),
                        &text,
                        std::ptr::null_mut(),
                    )?;
                }
            }
        }
    }
    Ok(())
}

fn is_current_thread_window(hwnd: HWND) -> bool {
    if hwnd.is_invalid() {
        return false;
    }
    // SAFETY: Read-only window validity and thread-ownership query.
    unsafe {
        IsWindow(Some(hwnd)).as_bool()
            && GetWindowThreadProcessId(hwnd, None) == GetCurrentThreadId()
    }
}

fn resolve_popup_owner(preferred: Option<HWND>) -> Option<(HWND, Option<HwndGuard>)> {
    if let Some(hwnd) = preferred.filter(|&h| is_current_thread_window(h)) {
        return Some((hwnd, None));
    }
    // SAFETY: Thread-local focus window query.
    let focus = unsafe { GetFocus() };
    if is_current_thread_window(focus) {
        return Some((focus, None));
    }
    // SAFETY: Thread-local active window query.
    let active = unsafe { GetActiveWindow() };
    if is_current_thread_window(active) {
        return Some((active, None));
    }
    // SAFETY: Transient 0x0 hidden popup window on the current thread; destroyed by `HwndGuard`.
    let transient = unsafe {
        CreateWindowExW(
            WS_EX_TOOLWINDOW,
            w!("STATIC"),
            PCWSTR::null(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            None,
            None,
        )
    }
    .ok()?;
    if transient.is_invalid() {
        return None;
    }
    Some((transient, Some(HwndGuard(transient))))
}

fn clamp_to_monitor_work_area(pt: POINT) -> (i32, i32) {
    // SAFETY: Read-only monitor lookup.
    let mon = unsafe { MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST) };
    if mon.is_invalid() {
        return (pt.x, pt.y);
    }
    let mut mi = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `mon` is valid and `mi.cbSize` is initialized.
    if unsafe { GetMonitorInfoW(mon, &mut mi) }.as_bool() {
        clamp_menu_point(
            pt.x,
            pt.y,
            mi.rcWork.left,
            mi.rcWork.top,
            mi.rcWork.right,
            mi.rcWork.bottom,
        )
    } else {
        (pt.x, pt.y)
    }
}

/// Shows the native Win32 popup menu and returns the selected command ID, if any.
pub(super) fn track_popup_menu(
    entries: &[MenuEntry],
    pt: POINT,
    preferred_owner: Option<HWND>,
) -> Option<u32> {
    let menu = build_hmenu_from_entries(entries)?;
    let (owner, transient_owner) = resolve_popup_owner(preferred_owner)?;
    let (x, y) = clamp_to_monitor_work_area(pt);
    let flags = (TPM_NONOTIFY | TPM_RETURNCMD | TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_LEFTBUTTON).0;
    // SAFETY: KB135788 foreground + `WM_NULL` pattern around `TrackPopupMenuEx`;
    // callers must not hold any `RefCell` borrow across this modal loop.
    let cmd_id = unsafe {
        let _ = SetForegroundWindow(owner);
        let ret = TrackPopupMenuEx(menu.0, flags, x, y, owner, None);
        let _ = PostMessageW(Some(owner), WM_NULL, WPARAM(0), LPARAM(0));
        ret.0
    };
    drop(menu);
    drop(transient_owner);
    (cmd_id > 0).then_some(cmd_id as u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tsf::mode::menu::{build_menu_spec, LearningPause, MenuCmd, MenuInputs};
    use shanjie_shell::profile::Document;
    use std::cell::RefCell;

    #[implement(ITfMenu)]
    struct RecordedMenu(RefCell<Vec<(u32, u32, String)>>);

    impl ITfMenu_Impl for RecordedMenu_Impl {
        fn AddMenuItem(
            &self,
            uid: u32,
            dwflags: u32,
            _hbmp: HBITMAP,
            _hbmpmask: HBITMAP,
            pch: &PCWSTR,
            cch: u32,
            _ppmenu: OutRef<'_, ITfMenu>,
        ) -> Result<()> {
            let text = if cch == 0 || pch.0.is_null() {
                String::new()
            } else {
                // SAFETY: `pch` points to `cch` UTF-16 code units provided by `populate_tsf_menu`.
                String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(pch.0, cch as usize) })
            };
            self.0.borrow_mut().push((uid, dwflags, text));
            Ok(())
        }
    }

    #[test]
    fn hmenu_and_tsf_menu_preserve_radio_check_disabled_and_separator_flags() {
        let mut doc = Document::parse(include_str!("../../../../profiles/windows.ini")).unwrap();
        doc.migrate();
        let inp = MenuInputs {
            chinese: true,
            full_width: false,
            app_name: Some("notepad.exe".into()),
            learning_pause: LearningPause::None,
            learning_unavailable: false,
            can_edit_profile: true,
            can_open_settings: true,
        };
        let entries = build_menu_spec(&doc, &inp);

        let hmenu = build_hmenu_from_entries(&entries).expect("popup menu created");
        // SAFETY: Valid HMENU owned by `hmenu`.
        unsafe {
            assert_eq!(GetMenuItemCount(Some(hmenu.0)), entries.len() as i32);
            for (idx, entry) in entries.iter().enumerate() {
                let mut buf = [0u16; 128];
                let mut mii = MENUITEMINFOW {
                    cbSize: std::mem::size_of::<MENUITEMINFOW>() as u32,
                    fMask: MIIM_ID | MIIM_FTYPE | MIIM_STATE | MIIM_STRING,
                    dwTypeData: PWSTR(buf.as_mut_ptr()),
                    cch: buf.len() as u32,
                    ..Default::default()
                };
                GetMenuItemInfoW(hmenu.0, idx as u32, true, &mut mii).unwrap();
                match entry {
                    MenuEntry::Separator => assert_ne!(mii.fType.0 & MFT_SEPARATOR.0, 0),
                    MenuEntry::Item {
                        id,
                        label,
                        checked,
                        radio,
                        enabled,
                    } => {
                        assert_eq!(mii.wID, *id);
                        assert_eq!(String::from_utf16_lossy(&buf[..mii.cch as usize]), *label);
                        assert_eq!(mii.fState.0 & MFS_CHECKED.0 != 0, *checked);
                        assert_eq!(mii.fType.0 & MFT_RADIOCHECK.0 != 0, *radio);
                        assert_eq!(mii.fState.0 & MFS_GRAYED.0 != 0, !*enabled);
                    }
                }
            }
        }

        let recorder: ITfMenu = RecordedMenu(RefCell::new(Vec::new())).into();
        populate_tsf_menu(&recorder, &entries).unwrap();
        // SAFETY: `recorder` was constructed from `RecordedMenu` on this thread immediately above.
        let impl_ref: &RecordedMenu = unsafe { recorder.as_impl() };
        let recorded = impl_ref.0.borrow();
        assert_eq!(recorded.len(), entries.len());
        assert_eq!(
            recorded[0],
            (
                MenuCmd::ModeChinese.id(),
                TF_LBMENUF_RADIOCHECKED,
                "中文".into()
            )
        );
        assert_eq!(recorded[1], (MenuCmd::ModeEnglish.id(), 0, "英文".into()));
        assert_eq!(recorded[2], (0, TF_LBMENUF_SEPARATOR, String::new()));
    }
}
