//! Reading keys: translation to core keys, modifiers held now, and text the keyboard layout gives.
use super::*;

pub fn shift(vk: WPARAM) -> bool {
    [16, 160, 161].contains(&vk.0)
}
/// Keypad characters are literal, except 1–9 when selecting an open candidate or when Caps Lock English is active.
pub fn numpad_literal(vk: WPARAM, key: ShanjieKey, s: &Snapshot) -> bool {
    (0x60..=0x6f).contains(&vk.0)
        && key.modifiers & 30 == 0
        && !((0x61..=0x69).contains(&vk.0)
            && !s.candidates.is_empty()
            && (!s.prediction || s.selected.is_some()))
}
pub(in crate::tsf) fn translate(vk: WPARAM, flags: LPARAM) -> Option<ShanjieKey> {
    let mut key = ShanjieKey {
        kind: 0,
        ch: 0,
        modifiers: 0,
    };
    // SAFETY: `key` is a live, exclusive output slot.
    if unsafe { crate::bridge::sj_translate(vk.0, flags.0, &mut key) } {
        Some(key)
    } else {
        None
    }
}
/// Page Up／Page Down (`Some(forward)`). They never reach the core's key table: an open list pages, otherwise the App gets them.
pub(super) fn page_key(vk: WPARAM) -> Option<bool> {
    match vk.0 as u16 {
        v if v == VK_PRIOR.0 => Some(false),
        v if v == VK_NEXT.0 => Some(true),
        _ => None,
    }
}
pub(in crate::tsf) fn ascii_key(vk: WPARAM, flags: LPARAM) -> Result<Option<char>> {
    let mut keyboard = [0u8; 256];
    let mut text = [0u16; 4];
    // SAFETY: the buffers are live locals of the lengths the calls expect.
    let length = unsafe {
        GetKeyboardState(&mut keyboard)?;
        ToUnicodeEx(
            vk.0 as u32,
            ((flags.0 >> 16) & 255) as u32,
            &keyboard,
            &mut text,
            4,
            Some(GetKeyboardLayout(0)),
        )
    };
    Ok((length == 1 && (32..=126).contains(&text[0])).then(|| text[0] as u8 as char))
}
pub(in crate::tsf) fn held(key: VIRTUAL_KEY) -> bool {
    // SAFETY: GetKeyState takes no pointers.
    unsafe { GetKeyState(key.0 as i32) as u16 & 0x8000 != 0 }
}
pub(super) fn system_shortcut(key: WPARAM) -> bool {
    key.0 == VK_LWIN.0 as usize || key.0 == VK_RWIN.0 as usize || held(VK_LWIN) || held(VK_RWIN)
}
pub(super) fn plain_shortcut(vk: WPARAM, modifier: VIRTUAL_KEY, other: VIRTUAL_KEY) -> bool {
    vk.0 == 32 && held(modifier) && !held(other) && !held(VK_MENU)
}
pub(super) fn physical_shift(vk: WPARAM, flags: LPARAM) -> u32 {
    if vk.0 == 16 {
        // SAFETY: MapVirtualKeyW takes no pointers.
        unsafe { MapVirtualKeyW(((flags.0 >> 16) & 255) as u32, MAPVK_VSC_TO_VK_EX) }
    } else {
        vk.0 as u32
    }
}
pub(super) fn other_held(physical: u32) -> bool {
    (1..=254).any(|vk| vk != physical && vk != 16 && held(VIRTUAL_KEY(vk as u16)))
}
