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

/// Builds a native Win32 `HMENU` matching `entries`, submenus included.
pub(super) fn build_hmenu_from_entries(entries: &[MenuEntry]) -> Option<MenuGuard> {
    // SAFETY: Creates a fresh popup menu handle owned by `MenuGuard`.
    let raw = unsafe { CreatePopupMenu() }.ok()?;
    if raw.is_invalid() {
        return None;
    }
    let menu = MenuGuard(raw);
    for (idx, entry) in entries.iter().enumerate() {
        let pos = u32::try_from(idx).ok()?;
        let mut mii = MENUITEMINFOW {
            cbSize: std::mem::size_of::<MENUITEMINFOW>() as u32,
            ..Default::default()
        };
        let mut text: Vec<u16> = Vec::new();
        let mut submenu = None;
        match entry {
            MenuEntry::Separator => {
                mii.fMask = MIIM_FTYPE;
                mii.fType = MFT_SEPARATOR;
            }
            MenuEntry::Item {
                id,
                label,
                checked,
                radio,
                enabled,
            } => {
                text = label.encode_utf16().chain([0]).collect();
                mii.fMask = MIIM_ID | MIIM_FTYPE | MIIM_STATE | MIIM_STRING;
                mii.fType = MFT_STRING
                    | if *radio {
                        MFT_RADIOCHECK
                    } else {
                        MENU_ITEM_TYPE(0)
                    };
                mii.fState = (if *checked { MFS_CHECKED } else { MFS_UNCHECKED })
                    | (if *enabled { MFS_ENABLED } else { MFS_GRAYED });
                mii.wID = *id;
            }
            MenuEntry::Submenu {
                label,
                enabled,
                items,
            } => {
                let child = build_hmenu_from_entries(items)?;
                text = label.encode_utf16().chain([0]).collect();
                mii.fMask = MIIM_FTYPE | MIIM_STATE | MIIM_STRING | MIIM_SUBMENU;
                mii.fType = MFT_STRING;
                mii.fState = if *enabled { MFS_ENABLED } else { MFS_GRAYED };
                mii.hSubMenu = child.0;
                submenu = Some(child);
            }
        }
        if !text.is_empty() {
            mii.dwTypeData = PWSTR(text.as_mut_ptr());
        }
        // SAFETY: `menu.0` is valid, `mii.cbSize` is initialized, and `text` stays alive and
        // NUL-terminated across `InsertMenuItemW`.
        unsafe {
            InsertMenuItemW(menu.0, pos, true, &mii).ok()?;
        }
        // The parent now owns the submenu and destroys it along with itself.
        if let Some(mut child) = submenu {
            child.0 = HMENU::default();
        }
    }
    Some(menu)
}

/// Populates a TSF `ITfMenu` with `entries`; TSF hands back a child menu for each submenu.
pub(super) fn populate_tsf_menu(menu: &ITfMenu, entries: &[MenuEntry]) -> Result<()> {
    for entry in entries {
        let (id, flags, label) = match entry {
            MenuEntry::Separator => (0, TF_LBMENUF_SEPARATOR, ""),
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
                (*id, flags, *label)
            }
            MenuEntry::Submenu { label, enabled, .. } => {
                let grayed = if *enabled { 0 } else { TF_LBMENUF_GRAYED };
                (0, TF_LBMENUF_SUBMENU | grayed, *label)
            }
        };
        let text: Vec<u16> = label.encode_utf16().collect();
        let mut submenu: Option<ITfMenu> = None;
        let out = if matches!(entry, MenuEntry::Submenu { .. }) {
            &mut submenu as *mut Option<ITfMenu>
        } else {
            std::ptr::null_mut()
        };
        // SAFETY: Live `ITfMenu`, a valid UTF-16 slice, and `out` is null or points at `submenu`.
        unsafe {
            menu.AddMenuItem(
                id,
                flags,
                HBITMAP::default(),
                HBITMAP::default(),
                &text,
                out,
            )?;
        }
        if let (MenuEntry::Submenu { items, .. }, Some(child)) = (entry, submenu.as_ref()) {
            populate_tsf_menu(child, items)?;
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
pub(super) mod tests {
    use super::*;
    use crate::tsf::mode::menu::{build_menu_spec, LearningPause, MenuCmd, MenuInputs};
    use shanjie_shell::profile::Document;
    use std::{cell::RefCell, rc::Rc};

    pub(in crate::tsf::mode) type Recorded = Rc<RefCell<Vec<(u32, u32, String)>>>;

    /// Records every item in order, descending into the submenus TSF would hand back.
    #[implement(ITfMenu)]
    pub(in crate::tsf::mode) struct RecordedMenu(pub Recorded);

    impl ITfMenu_Impl for RecordedMenu_Impl {
        fn AddMenuItem(
            &self,
            uid: u32,
            dwflags: u32,
            _hbmp: HBITMAP,
            _hbmpmask: HBITMAP,
            pch: &PCWSTR,
            cch: u32,
            ppmenu: OutRef<'_, ITfMenu>,
        ) -> Result<()> {
            let text = if cch == 0 || pch.0.is_null() {
                String::new()
            } else {
                // SAFETY: `pch` points to `cch` UTF-16 code units provided by `populate_tsf_menu`.
                String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(pch.0, cch as usize) })
            };
            self.0.borrow_mut().push((uid, dwflags, text));
            if dwflags & TF_LBMENUF_SUBMENU != 0 {
                ppmenu.write(Some(RecordedMenu(self.0.clone()).into()))?;
            }
            Ok(())
        }
    }

    fn flatten(entries: &[MenuEntry]) -> Vec<&MenuEntry> {
        entries
            .iter()
            .flat_map(|entry| {
                let mut all = vec![entry];
                if let MenuEntry::Submenu { items, .. } = entry {
                    all.extend(flatten(items));
                }
                all
            })
            .collect()
    }

    /// SAFETY: `menu` must be a valid HMENU.
    unsafe fn assert_hmenu(menu: HMENU, entries: &[MenuEntry]) {
        assert_eq!(GetMenuItemCount(Some(menu)), entries.len() as i32);
        for (idx, entry) in entries.iter().enumerate() {
            let mut buf = [0u16; 128];
            let mut mii = MENUITEMINFOW {
                cbSize: std::mem::size_of::<MENUITEMINFOW>() as u32,
                fMask: MIIM_ID | MIIM_FTYPE | MIIM_STATE | MIIM_STRING | MIIM_SUBMENU,
                dwTypeData: PWSTR(buf.as_mut_ptr()),
                cch: buf.len() as u32,
                ..Default::default()
            };
            GetMenuItemInfoW(menu, idx as u32, true, &mut mii).unwrap();
            let text = String::from_utf16_lossy(&buf[..mii.cch as usize]);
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
                    assert_eq!(text, *label);
                    assert_eq!(mii.fState.0 & MFS_CHECKED.0 != 0, *checked);
                    assert_eq!(mii.fType.0 & MFT_RADIOCHECK.0 != 0, *radio);
                    assert_eq!(mii.fState.0 & MFS_GRAYED.0 != 0, !*enabled);
                }
                MenuEntry::Submenu {
                    label,
                    enabled,
                    items,
                } => {
                    assert_eq!(text, *label);
                    assert_eq!(mii.fState.0 & MFS_GRAYED.0 != 0, !*enabled);
                    assert!(!mii.hSubMenu.is_invalid());
                    assert_hmenu(mii.hSubMenu, items);
                }
            }
        }
    }

    #[test]
    fn hmenu_and_tsf_menu_preserve_submenus_and_item_flags() {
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
        assert!(entries
            .iter()
            .any(|e| matches!(e, MenuEntry::Submenu { .. })));

        let hmenu = build_hmenu_from_entries(&entries).expect("popup menu created");
        // SAFETY: Valid HMENU owned by `hmenu`.
        unsafe { assert_hmenu(hmenu.0, &entries) };

        let recorded: Recorded = Rc::default();
        let recorder: ITfMenu = RecordedMenu(recorded.clone()).into();
        populate_tsf_menu(&recorder, &entries).unwrap();
        let recorded = recorded.borrow();
        let flat = flatten(&entries);
        assert_eq!(recorded.len(), flat.len());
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
        for (entry, (id, flags, text)) in flat.iter().zip(recorded.iter()) {
            if let MenuEntry::Submenu { label, .. } = entry {
                assert_eq!(
                    (*id, flags & TF_LBMENUF_SUBMENU, text.as_str()),
                    (0, TF_LBMENUF_SUBMENU, *label)
                );
            }
        }
        let output = recorded
            .iter()
            .position(|(_, _, t)| t == "輸出模式")
            .unwrap();
        assert_eq!(
            recorded[output + 1].0,
            MenuCmd::Output(shanjie_shell::profile::TextOutput::Default).id()
        );
    }
}
