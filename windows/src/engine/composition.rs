//! What the composition and the candidate window mark, read from the core output.
use super::*;

/// The bold underline in the composition, `[start, end)` in UTF-16 units.
/// An active candidate marks the entire span it can replace. During ordinary editing,
/// a whole-composition span marks the character at the caret instead.
pub(super) fn composition_highlight(
    preedit: &str,
    cursor_utf16: u32,
    engine_start: u32,
    engine_len: u32,
    selecting_candidate: bool,
) -> Option<[u32; 2]> {
    if preedit.is_empty() {
        return None;
    }
    let whole = preedit.encode_utf16().count() as u32;
    if cursor_utf16 >= whole && !selecting_candidate {
        return None;
    }
    let end = engine_start.saturating_add(engine_len);
    if engine_len != 0
        && end <= whole
        && (selecting_candidate || engine_start != 0 || engine_len != whole)
    {
        return Some([engine_start, end]);
    }
    let mut passed = 0u32;
    for ch in preedit.chars() {
        let len = ch.len_utf16() as u32;
        if passed == cursor_utf16 {
            return Some([cursor_utf16, cursor_utf16 + len]);
        }
        if passed > cursor_utf16 {
            return None;
        }
        passed += len;
    }
    None
}
pub(super) fn active_segment(
    r: &ShanjieOutput,
    preedit: &str,
    selecting_candidate: bool,
) -> Option<[u32; 2]> {
    composition_highlight(
        preedit,
        r.cursor_utf16,
        r.active_span_utf16_start,
        r.active_span_utf16_len,
        selecting_candidate,
    )
}
/// The candidate window's grid shape: upstream reports the vertical 3-column window as `candidate_columns` 3
/// with `candidate_vertical` 1; the window draws that column by column, which it marks as 1.
pub(super) fn grid_columns(r: &ShanjieOutput) -> u32 {
    if r.candidate_vertical == 1 && r.candidate_columns > 0 {
        1
    } else {
        r.candidate_columns
    }
}
