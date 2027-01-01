mod measure;
pub(crate) mod buffer;
mod events;
mod layout;
mod render;
mod window;
use buffer::Buffer;
use events::procedure;
pub(crate) mod animation;
mod grid;
mod palette;
pub(crate) mod raster;

use animation::{animated, begin, progress};
use grid::{grid_window, COLUMN_ROWS};
pub(crate) use palette::Palette;
use std::collections::HashMap;

use crate::{
    character_roots::{RootFocus, RootMatches},
    engine::Snapshot,
    glass::tokens::{FAST_MS, GLIDE, NORMAL_MS, SMOOTH, SPRING},
};
use raster::{Backdrop, Canvas, Chrome, Ink, Pen, Rect, Shape, Text};
use std::time::Instant;
use windows::{
    core::{w, Result},
    Win32::{
        Foundation::*,
        Graphics::{
            Direct2D::Common::*, DirectWrite::*, Dwm::*, Gdi::*,
        },
        UI::{
            Controls::WM_MOUSELEAVE,
            HiDpi::*,
            Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT},
            WindowsAndMessaging::*,
        },
    },
};

pub(crate) const PICK_MESSAGE: u32 = WM_APP + 42;
pub(crate) const SCROLL_MESSAGE: u32 = WM_APP + 43;
pub(crate) const PICK_ROOT_MESSAGE: u32 = WM_APP + 44;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Pressed {
    Candidate(usize),
    Root(usize),
}

/// Room around the panel for its shadow, in DIPs.
const SIDE: f32 = 16.0;
const TOP: f32 = 12.0;
const BOTTOM: f32 = 22.0;
/// Opening: a short fade with a slight spring scale (panel entrance, scaled down for a popup that opens on
/// every keystroke); moving the selection glides the highlight.
const OPEN_SCALE: f32 = 0.96;
const GLIDE_MS: f32 = 170.0;
/// A panel already on screen glides to its new size and place (longer candidates, a second row, the caret moving).
const MORPH_MS: f32 = 180.0;
const TIMER: usize = 7;
/// The reading row's inset from the panel edge, in DIPs at the 16px base size.
const READING_SIDE: f32 = 12.0;
const READING_TOP: f32 = 4.0;

/// UTF-16 length of the first `chars` characters of `units`, clamped to the text that is there.
fn mark_units(units: &[u16], chars: usize) -> usize {
    let mut at = 0;
    for _ in 0..chars {
        match units.get(at) {
            Some(0xd800..=0xdbff) => at = (at + 2).min(units.len()),
            Some(_) => at += 1,
            None => break,
        }
    }
    at
}

/// From a one-line layout's top to the middle of its glyphs. A CJK font's line box leaves more room above the
/// characters than below (Noto Sans TC: ascent 1.16 em, the ideographic box 0.88 em above the baseline and
/// 0.12 em below), so centring the line box leaves the text visibly off; centre the ideographic box instead.
pub(crate) fn middle(layout: &IDWriteTextLayout, size: f32) -> f32 {
    let mut line = [DWRITE_LINE_METRICS::default()];
    let mut count = 0;
    match unsafe { layout.GetLineMetrics(Some(&mut line), &mut count) } {
        Ok(()) if count > 0 => line[0].baseline - 0.38 * size,
        _ => 0.62 * size,
    }
}
struct Item {
    word: IDWriteTextLayout,
    label: IDWriteTextLayout,
    /// The number's own width; it is drawn right-aligned in the widest number's room.
    label_width: f32,
    hint: Option<IDWriteTextLayout>,
    hint_width: f32,
    hint_middle: f32,
    word_width: f32,
    width: f32,
    natural: f32,
    tag: f32,
    /// From the layout's top to the middle of its glyphs.
    word_middle: f32,
    label_middle: f32,
}
pub struct Host {
    pub window: HWND,
    pub(crate) owner: Option<HWND>,
    callback: HWND,
    pub sequence: i32,
    pressed: Option<Pressed>,
    wheel_delta: i32,
    state: Snapshot,
    vertical: bool,
    visible_rows: usize,
    theme: u32,
    pub(crate) appearance: crate::appearance::Appearance,
    size: u32,
    scale: f32,
    row: f32,
    text_factory: IDWriteFactory,
    /// Draws the text layouts into the window bitmap.
    text: windows::core::ComObject<Text>,
    palette: Palette,
    /// The theme and appearance `palette` was made for.
    palette_for: (u32, crate::appearance::Appearance),
    /// Text formats for the font family and size they were made for.
    formats: Option<Formats>,
    /// Number and hint layouts, never changed after they are measured, and candidate layouts by word, kept between
    /// measures (`generation` counts them).
    labels: HashMap<String, Piece>,
    words: HashMap<String, Vec<Word>>,
    generation: u64,
    items: Vec<Item>,
    reading: Option<IDWriteTextLayout>,
    reading_width: f32,
    reading_height: f32,
    /// The Zhuyin (or the character being chosen) inside the reading row: left and right edge.
    reading_mark: Option<(f32, f32)>,
    reading_middle: f32,
    /// The panel's size in DIPs; the window is larger by the shadow margin.
    panel: (f32, f32),
    /// The panel opens above the caret, so the entrance scales from its bottom edge.
    above: bool,
    opened: Option<Instant>,
    /// Where the highlight glides from (x, y, width in panel DIPs) and when it started.
    glide: Option<(Instant, (f32, f32, f32))>,
    /// The panel's top-left on screen in physical pixels (where it rests).
    origin: (i32, i32),
    /// Where the panel glides from: its size in DIPs and its top-left, and when it started.
    morph: Option<(Instant, (f32, f32), (i32, i32))>,
    start: usize,
    end: usize,
    work_width: f32,
    /// Room for the panel on the roomier side of the caret, in DIPs; the grid shows only the rows that fit.
    work_height: f32,
    /// The candidate target is the character right of the cursor (profile `anchor=right`).
    pub anchor_right: bool,
    /// Show the "空白：英文斷開" hint while an English run is open (profile `english_hint`).
    pub english_hint: bool,
    pub(crate) root_preview: Option<RootMatches>,
    pub(crate) root_selected: Option<RootFocus>,
    pub(crate) root_codes: Option<String>,
    root_hits: Vec<(usize, f32, f32)>,
    /// The bitmap the last frame was drawn into; it only grows.
    buffer: std::cell::RefCell<Option<Buffer>>,
    /// The panel surface of an earlier frame.
    backdrop: std::cell::RefCell<Backdrop>,
    /// The frame at rest that the entrance shrinks.
    rest: std::cell::RefCell<Rest>,
}
/// The frame at rest, and whether it still shows the panel as it is: a frame where only the entrance moves
/// shrinks the one an earlier frame drew.
#[derive(Default)]
struct Rest {
    pixels: Vec<u32>,
    current: bool,
}
/// The text formats a measure uses, and their trimming signs.
struct Formats {
    key: (windows::core::HSTRING, windows::core::HSTRING, u32),
    text: IDWriteTextFormat,
    label: IDWriteTextFormat,
    /// The reading row above candidates.
    small: IDWriteTextFormat,
    text_ellipsis: IDWriteInlineObject,
    small_ellipsis: IDWriteInlineObject,
}
impl Formats {
    unsafe fn new(factory: &IDWriteFactory, key: (windows::core::HSTRING, windows::core::HSTRING, u32)) -> Result<Self> {
        let size = key.2 as f32;
        let format = |family: &windows::core::HSTRING, size: f32| -> Result<IDWriteTextFormat> {
            let format = factory.CreateTextFormat(family, None, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, w!("zh-TW"))?;
            format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            Ok(format)
        };
        let (text, label, small) = (format(&key.0, size)?, format(&key.1, label_size(size))?, format(&key.0, (size * 0.8).max(9.0))?);
        let (text_ellipsis, small_ellipsis) = (factory.CreateEllipsisTrimmingSign(&text)?, factory.CreateEllipsisTrimmingSign(&small)?);
        Ok(Self { key, text, label, small, text_ellipsis, small_ellipsis })
    }
}
fn label_size(size: f32) -> f32 {
    (size * 9.0 / 16.0).max(8.0)
}
/// A text layout with what measuring it found.
#[derive(Clone)]
struct Piece {
    layout: IDWriteTextLayout,
    width: f32,
    height: f32,
    middle: f32,
}
impl Piece {
    unsafe fn new(factory: &IDWriteFactory, text: &str, format: &IDWriteTextFormat, max_width: f32, size: f32) -> Result<Self> {
        let layout = factory.CreateTextLayout(&text.encode_utf16().collect::<Vec<_>>(), format, max_width, 1000.0)?;
        let mut metrics = DWRITE_TEXT_METRICS::default();
        layout.GetMetrics(&mut metrics)?;
        Ok(Self { width: metrics.widthIncludingTrailingWhitespace, height: metrics.height, middle: middle(&layout, size), layout })
    }
}
/// A candidate's layout and the last measure that used it.
struct Word {
    piece: Piece,
    used: u64,
}
/// Measures a word layout is kept for after its last use.
const WORD_MEASURES: u64 = 4;
#[cfg(test)]
mod grid_tests {
    use super::*;
    #[test]
    fn candidate_order_and_numbers_follow_the_requested_layout() { unsafe {
        use windows::Win32::System::Com::*;
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
        std::env::set_var("SHANJIE_VERIFY_UI", "1");
        let mut kept_layouts = true;
        let mut vertical_first_page = false;
        let mut repeated_numbers = false;
        let mut passive_numbers = true;
        let mut horizontal_first_row = false;
        for requested in ["vertical", "horizontal"] {
            let profile = shanjie_shell::profile::Document::parse(&format!("[candidates]\nlayout={requested}\n")).unwrap();
            let kept = profile.get("candidates", "layout", "missing");
            kept_layouts &= kept == requested;
            let mut host = Host::start(HWND::default(), None).unwrap();
            let caret = RECT { left: 100, top: 100, right: 101, bottom: 140 };
            let mut state = Snapshot { prediction: true, candidates: (1..=9).map(|i| format!("候選{i:02}")).collect(), total: 9, ..Default::default() };
            host.publish(state.clone(), 2, 16, requested == "vertical", caret, true).unwrap();
            let mut metrics = DWRITE_TEXT_METRICS::default();
            host.items[1].label.GetMetrics(&mut metrics).unwrap();
            passive_numbers &= metrics.width > 0.0;
            assert!(host.items[0].hint.is_some() && host.items[1..].iter().all(|item| item.hint.is_none()), "Tab is a separate trailing hint on the first prediction");
            let (first, ninth) = (host.slot(0), host.slot(host.end - 1));
            assert!(if requested == "vertical" { first.0 == ninth.0 && first.1 < ninth.1 }
                else { first.1 == ninth.1 && first.0 < ninth.0 }, "a page is one column or one row");
            state.prediction = false;
            state.columns = 0;
            state.selected = Some(1);
            state.total = 60;
            state.candidates = (1..=9).map(|i| format!("候選{i:02}")).collect();
            host.publish(state.clone(), 2, 16, requested == "vertical", caret, true).unwrap();
            state.columns = if requested == "vertical" { 1 } else { 9 };
            state.selected = Some(9);
            state.candidates = (1..=45).map(|i| format!("候選{i:02}")).collect();
            host.publish(state, 2, 16, requested == "vertical", caret, true).unwrap();
            let first = host.slot(0);
            let tenth = host.slot(9);
            if requested == "vertical" { vertical_first_page = (first.0 - host.slot(8).0).abs() < 0.01 && host.slot(8).1 > first.1 && tenth.0 > first.0; }
            else { horizontal_first_row = first.1 == host.slot(8).1 && first.0 < host.slot(8).0 && tenth.1 > first.1; }
            let mut one = DWRITE_TEXT_METRICS::default();
            let mut ten = DWRITE_TEXT_METRICS::default();
            host.items[0].label.GetMetrics(&mut one).unwrap();
            host.items[9].label.GetMetrics(&mut ten).unwrap();
            repeated_numbers |= (one.width - ten.width).abs() < 0.01;
            for index in host.start..host.end {
                if !host.visible_index(index) { continue; }
                let (x, y, width) = host.slot(index);
                let px = ((SIDE + x + width / 2.0) * host.scale).round() as u16;
                let py = ((TOP + y + host.row / 2.0) * host.scale).round() as u16;
                let click = LPARAM((px as u32 | ((py as u32) << 16)) as isize);
                SendMessageW(host.window, WM_LBUTTONDOWN, None, Some(click));
                SendMessageW(host.window, WM_LBUTTONUP, None, Some(click));
                let mut message = MSG::default();
                assert!(PeekMessageW(&mut message, None, PICK_MESSAGE, PICK_MESSAGE, PM_REMOVE).as_bool());
                assert_eq!(message.wParam.0, index, "mouse target {requested}/{index}");
            }
            let mut later = host.state.clone();
            later.first = 9;
            later.selected = Some(0);
            later.candidates = (10..=54).map(|i| format!("候選{i:02}")).collect();
            host.publish(later, 2, 16, requested == "vertical", caret, true).unwrap();
            let mut later_label = DWRITE_TEXT_METRICS::default();
            host.items[0].label.GetMetrics(&mut later_label).unwrap();
            assert!((later_label.width - one.width).abs() < 0.01, "a later page starts again at 1");
            let (x, y, width) = host.slot(0);
            let px = ((SIDE + x + width / 2.0) * host.scale).round() as u16;
            let py = ((TOP + y + host.row / 2.0) * host.scale).round() as u16;
            let click = LPARAM((px as u32 | ((py as u32) << 16)) as isize);
            SendMessageW(host.window, WM_LBUTTONDOWN, None, Some(click));
            SendMessageW(host.window, WM_LBUTTONUP, None, Some(click));
            let mut message = MSG::default();
            assert!(PeekMessageW(&mut message, None, PICK_MESSAGE, PICK_MESSAGE, PM_REMOVE).as_bool());
            assert_eq!(message.wParam.0, 0, "a later page click stays relative; the core adds the page offset exactly once");
            let mut next_page = host.state.clone();
            next_page.columns = 0;
            next_page.candidates.truncate(crate::input::CANDIDATE_PAGE_SIZE);
            host.publish(next_page, 2, 16, requested == "vertical", caret, true).unwrap();
            let mut collapsed_label = DWRITE_TEXT_METRICS::default();
            host.items[0].label.GetMetrics(&mut collapsed_label).unwrap();
            assert!((collapsed_label.width - one.width).abs() < 0.01, "a collapsed later page is numbered from 1 too");
            let mut passive = Snapshot { prediction: true, candidates: vec!["後面的".into(), "候選詞".into(), "更多候選".into()], total: 3, ..Default::default() };
            // The override is in physical pixels; keep the work area 320 DIPs wide at any display scale.
            std::env::set_var("SHANJIE_VERIFY_WORK_WIDTH", ((320.0 * host.scale).round() as i32).to_string());
            host.publish(passive.clone(), 2, 32, requested == "vertical", caret, true).unwrap();
            let hint_item = &host.items[0];
            assert!(hint_item.width > hint_item.tag + hint_item.hint_width + 11.0 * 2.0, "leave separate room for number, word and Tab");
            passive.prediction = false;
            passive.columns = if requested == "vertical" { 1 } else { 9 };
            passive.selected = Some(26);
            passive.total = 27;
            passive.candidates = (1..=27).map(|i| format!("候選{i:02}")).collect();
            host.publish(passive, 2, 32, requested == "vertical", caret, true).unwrap();
            assert!(host.visible_index(26), "selected item remains inside the small viewport");
            std::env::remove_var("SHANJIE_VERIFY_WORK_WIDTH");
            println!("CANDIDATE requested={requested} parsed={kept} first={first:?} tenth={tenth:?} number1_width={} item10_width={} passive_numbers={passive_numbers}", one.width, ten.width);
            host.hide();
        }
        std::env::remove_var("SHANJIE_VERIFY_UI");
        CoUninitialize();
        assert!(kept_layouts && vertical_first_page && horizontal_first_row && repeated_numbers && passive_numbers,
            "kept_layouts={kept_layouts}, vertical_first_page={vertical_first_page}, repeated_numbers={repeated_numbers}, passive_numbers={passive_numbers}");
    }}
}
