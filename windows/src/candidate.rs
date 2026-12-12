mod raster;
use std::collections::HashMap;

use crate::{
    character_roots::{RootFocus, RootMatches},
    engine::Snapshot,
    glass::tokens::{FAST_MS, GLIDE, NORMAL_MS, SMOOTH, SPRING},
};
use raster::{Backdrop, Canvas, Chrome, Ink, Pen, Rect, Shape, Text};
use std::time::Instant;
use windows::{
    core::{w, Result, BOOL},
    Win32::{
        Foundation::*,
        Graphics::{
            Direct2D::Common::*, DirectWrite::*, Dwm::*, Gdi::*,
        },
        System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD},
        UI::{
            Accessibility::*,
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

fn rgb(value: u32) -> D2D1_COLOR_F {
    rgba(value, 1.0)
}
fn rgba(value: u32, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: ((value >> 16) & 255) as f32 / 255.0,
        g: ((value >> 8) & 255) as f32 / 255.0,
        b: (value & 255) as f32 / 255.0,
        a,
    }
}
/// Colors: a near-opaque glass surface (the candidate window lives in other apps' processes, so it has no
/// system blur), a hairline outline with a light top edge, a soft shadow and the 霧藍 accent.
pub(crate) struct Palette {
    pub(crate) background: D2D1_COLOR_F,
    pub(crate) border: D2D1_COLOR_F,
    pub(crate) text: D2D1_COLOR_F,
    label: D2D1_COLOR_F,
    number: D2D1_COLOR_F,
    pub(crate) accent: D2D1_COLOR_F,
    pub(crate) selected: D2D1_COLOR_F,
    pub(crate) hint: D2D1_COLOR_F,
    edge: D2D1_COLOR_F,
    mark: D2D1_COLOR_F,
    divider: D2D1_COLOR_F,
    shadow: f32,
}
impl Palette {
    pub(crate) fn new(theme: u32) -> Result<Self> {
        Self::with(theme, crate::appearance::Appearance::default())
    }
    pub(crate) fn with(theme: u32, appearance: crate::appearance::Appearance) -> Result<Self> {
        unsafe {
            let mut contrast = HIGHCONTRASTW {
                cbSize: std::mem::size_of::<HIGHCONTRASTW>() as u32,
                ..Default::default()
            };
            SystemParametersInfoW(
                SPI_GETHIGHCONTRAST,
                contrast.cbSize,
                Some((&mut contrast as *mut HIGHCONTRASTW).cast()),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            )?;
            if contrast.dwFlags & HCF_HIGHCONTRASTON != HIGHCONTRASTW_FLAGS(0) {
                let system = |role| {
                    let c = GetSysColor(role);
                    rgb(((c & 255) << 16) | (c & 0xff00) | ((c >> 16) & 255))
                };
                return Ok(Self {
                    background: system(COLOR_WINDOW),
                    border: system(COLOR_WINDOWTEXT),
                    text: system(COLOR_WINDOWTEXT),
                    label: system(COLOR_WINDOWTEXT),
                    number: system(COLOR_WINDOWTEXT),
                    accent: system(COLOR_HIGHLIGHT),
                    selected: system(COLOR_HIGHLIGHTTEXT),
                    hint: system(COLOR_WINDOWTEXT),
                    edge: rgba(0, 0.0),
                    mark: rgba(0, 0.0),
                    divider: system(COLOR_WINDOWTEXT),
                    shadow: 0.0,
                });
            }
            let mut light = 1u32;
            if theme == 0 {
                let mut size = 4;
                // An absent personalization value is Windows' default light appearance.
                let _ = RegGetValueW(HKEY_CURRENT_USER,
                    w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
                    w!("AppsUseLightTheme"), RRF_RT_REG_DWORD, None,
                    Some((&mut light as *mut u32).cast()), Some(&mut size));
            }
            let accent = appearance.accent(if matches!(appearance.accent,shanjie_shell::appearance::Accent::Windows){crate::appearance::system_accent()}else{crate::appearance::DEFAULT_ACCENT});
            let selected = appearance.selected_text(accent);
            if theme == 2 || (theme == 0 && light == 0) {
                return Ok(Self {
                    background: if appearance.pure_black { rgb(0) } else { rgba(0x1c1c20, 0.97) },
                    border: rgba(0xffffff, 0.08),
                    text: rgba(0xffffff, 0.94),
                    label: rgba(0xffffff, 0.64),
                    number: rgba(0xffffff, 0.4),
                    accent: rgb(accent),
                    selected: rgb(selected),
                    hint: rgb(shanjie_shell::appearance::text_accent(accent,if appearance.pure_black{0}else{0x1c1c20})),
                    edge: rgba(0xffffff, 0.12),
                    mark: rgba(accent, 0.3),
                    divider: rgba(0xffffff, 0.08),
                    shadow: 0.42,
                });
            }
            Ok(Self {
                background: rgba(0xf8f8fa, 0.97),
                border: rgba(0x000000, 0.08),
                text: rgba(0x141418, 0.92),
                label: rgba(0x141418, 0.62),
                number: rgba(0x141418, 0.42),
                accent: rgb(accent),
                selected: rgb(selected),
                hint: rgb(shanjie_shell::appearance::text_accent(accent,0xf8f8fa)),
                edge: rgba(0xffffff, 0.8),
                mark: rgba(accent, 0.14),
                divider: rgba(0x000000, 0.06),
                shadow: 0.18,
            })
        }
    }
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

/// From a one-line layout's top to the middle of its glyphs. A CJK font's line box leaves more room above the
/// characters than below (Noto Sans TC: ascent 1.16 em, the ideographic box 0.88 em above the baseline and
/// 0.12 em below), so centring the line box leaves the text visibly off; centre the ideographic box instead.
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

fn middle(layout: &IDWriteTextLayout, size: f32) -> f32 {
    let mut line = [DWRITE_LINE_METRICS::default()];
    let mut count = 0;
    match unsafe { layout.GetLineMetrics(Some(&mut line), &mut count) } {
        Ok(()) if count > 0 => line[0].baseline - 0.38 * size,
        _ => 0.62 * size,
    }
}
/// Cubic Bézier easing (CSS `cubic-bezier`), `x` in 0..1.
fn ease(curve: [f32; 4], x: f32) -> f32 {
    let [x1, y1, x2, y2] = curve;
    let at = |a: f32, b: f32, t: f32| 3.0 * a * (1.0 - t) * (1.0 - t) * t + 3.0 * b * (1.0 - t) * t * t + t * t * t;
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..24 {
        let mid = (lo + hi) / 2.0;
        if at(x1, x2, mid) < x { lo = mid } else { hi = mid }
    }
    at(y1, y2, (lo + hi) / 2.0)
}
/// Eased progress of an animation that started at `start`, or `None` once it has ended.
fn progress(start: Option<Instant>, ms: f32, curve: [f32; 4]) -> Option<f32> {
    let t = start?.elapsed().as_secs_f32() * 1000.0 / ms;
    (t < 1.0).then(|| ease(curve, t.max(0.0)))
}
/// Whether Windows' animation effects are on (and this is not a capture run, which needs the final frame).
fn animated(policy: shanjie_shell::appearance::Animation) -> bool {
    let mut on = BOOL(1);
    unsafe {
        let _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some((&mut on as *mut BOOL).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
    }
    policy.enabled(on.as_bool()) && std::env::var_os("SHANJIE_VERIFY_UI").is_none()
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
const COLUMN_ROWS: usize = crate::input::CANDIDATE_PAGE_SIZE;
/// One logical column means column-first; otherwise `columns` is the horizontal row width.
fn grid_window(count: usize, selected: Option<usize>, start: usize, max_rows: usize, columns: usize) -> (usize, usize, usize) {
    let vertical = columns == 1;
    let columns = if vertical { crate::input::GRID_COLUMNS } else { columns };
    if vertical {
        let total_rows = count.min(COLUMN_ROWS).max(1);
        let rows = max_rows.clamp(1, total_rows);
        let mut column = (start / COLUMN_ROWS).min(count.div_ceil(COLUMN_ROWS).saturating_sub(columns));
        let mut top = (start % COLUMN_ROWS).min(total_rows - rows);
        if let Some(index) = selected {
            let (col, row) = (index / COLUMN_ROWS, index % COLUMN_ROWS);
            if col < column { column = col } else if col >= column + columns { column = col + 1 - columns }
            if row < top { top = row } else if row >= top + rows { top = row + 1 - rows }
        }
        // A shortened window keeps the same visible rows in each column.
        return (column * COLUMN_ROWS + top, ((column + columns) * COLUMN_ROWS).min(count), rows);
    }
    let total = count.div_ceil(columns);
    let rows = max_rows.clamp(1, total.max(1));
    let mut top = (start / columns).min(total.saturating_sub(rows));
    if let Some(row) = selected.map(|i| i / columns) {
        if row < top { top = row } else if row >= top + rows { top = row + 1 - rows }
    }
    (top * columns, ((top + rows) * columns).min(count), rows)
}
impl Host {
    pub fn start(callback: HWND, owner: Option<HWND>) -> Result<Box<Self>> {
        unsafe {
            let text_factory: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let text = Text::new(&text_factory)?;
            let mut host = Box::new(Self {
                window: HWND::default(),
                callback,
                sequence: 0,
                pressed: None,
                wheel_delta: 0,
                state: Snapshot::default(),
                vertical: true,
                visible_rows: 0,
                theme: 0,
                appearance: crate::appearance::Appearance::default(),
                size: 16,
                scale: 1.0,
                row: 28.0,
                text_factory,
                text,
                palette: Palette::new(0)?,
                palette_for: (0, crate::appearance::Appearance::default()),
                formats: None,
                labels: HashMap::new(),
                words: HashMap::new(),
                generation: 0,
                items: Vec::new(),
                reading: None,
                reading_width: 0.0,
                reading_height: 0.0,
                reading_mark: None,
                reading_middle: 0.0,
                panel: (0.0, 0.0),
                above: false,
                opened: None,
                glide: None,
                origin: (0, 0),
                morph: None,
                start: 0,
                end: 0,
                work_width: 0.0,
                work_height: 0.0,
                anchor_right: true,
                english_hint: true,
                root_preview: None,
                root_selected: None,
                root_codes: None,
                root_hits: Vec::new(),
                buffer: Default::default(),
                backdrop: Default::default(),
                rest: Default::default(),
            });
            let module = crate::tsf::module();
            let wc = WNDCLASSW {
                lpfnWndProc: Some(procedure),
                hInstance: HINSTANCE(module.0),
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                lpszClassName: w!("ShanjieRustCandidates"),
                ..Default::default()
            };
            RegisterClassW(&wc);
            let awareness =
                SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let created = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                wc.lpszClassName,
                w!("輕羽注音候選"),
                WS_POPUP,
                0,
                0,
                1,
                1,
                owner,
                None,
                Some(HINSTANCE(module.0)),
                Some((&mut *host as *mut Self).cast()),
            );
            SetThreadDpiAwarenessContext(awareness);
            host.window = created?;
            let disabled = 1i32;
            DwmSetWindowAttribute(
                host.window,
                DWMWA_TRANSITIONS_FORCEDISABLED,
                (&disabled as *const i32).cast(),
                4,
            )?;
            Ok(host)
        }
    }
    pub fn hide(&mut self) {
        self.sequence = self.sequence.wrapping_add(1);
        self.pressed = None;
        self.wheel_delta = 0;
        self.opened = None;
        self.glide = None;
        self.morph = None;
        unsafe {
            let _ = KillTimer(Some(self.window), TIMER);
            let _ = ShowWindow(self.window, SW_HIDE);
        }
    }
    pub fn shown(&self) -> bool {
        unsafe { IsWindowVisible(self.window).as_bool() }
    }
    fn root_at(&self, x: i32, y: i32) -> Option<usize> {
        let ratio = self.size as f32 / 16.0;
        let x = x as f32 / self.scale - SIDE - READING_SIDE * ratio;
        let y = y as f32 / self.scale - TOP - READING_TOP * ratio;
        if !(0.0..self.reading_height).contains(&y) {
            return None;
        }
        self.root_hits.iter().find_map(|&(index, left, right)| {
            (left..right).contains(&x).then_some(index)
        })
    }
    pub(crate) fn can_scroll(&self) -> bool {
        let minimum = if self.scroll_by_item() { 1 } else { crate::input::CANDIDATE_PAGE_SIZE };
        !self.state.reading_hint && !self.state.prediction_pending
            && !self.state.candidates.is_empty()
            && (self.state.prediction || self.state.total as usize > minimum)
    }
    pub(crate) fn scroll_by_item(&self) -> bool {
        self.state.prediction || self.vertical_order()
    }
    fn measure(&mut self, work_width: f32) -> Result<f32> {
        unsafe {
            let key = (crate::font::family(), crate::font::label_family(), self.size);
            if self.formats.as_ref().is_none_or(|f| f.key != key) {
                self.formats = Some(Formats::new(&self.text_factory, key)?);
                self.labels.clear();
                self.words.clear();
                self.text.forget();
            }
            self.generation += 1;
            let formats = self.formats.as_ref().unwrap();
            let (text_format, label, ellipsis) = (formats.text.clone(), formats.label.clone(), formats.text_ellipsis.clone());
            let (small, small_ellipsis) = (formats.small.clone(), formats.small_ellipsis.clone());
            let (factory, size) = (self.text_factory.clone(), label_size(self.size as f32));
            let renderer = &self.text;
            let label_piece = |labels: &mut HashMap<String, Piece>, value: &str| -> Result<Piece> {
                if let Some(piece) = labels.get(value) {
                    return Ok(piece.clone());
                }
                if labels.len() >= 256 {
                    labels.values().for_each(|piece| renderer.forget_layout(&piece.layout));
                    labels.clear();
                }
                let piece = Piece::new(&factory, value, &label, 1000.0, size)?;
                labels.insert(value.to_owned(), piece.clone());
                Ok(piece)
            };
            self.items.clear();
            let ratio = self.size as f32 / 16.0;
            self.row = 24.0 * ratio;
            let candidates: &[String] = if self.state.reading_hint { &[] } else { &self.state.candidates };
            for (i, value) in candidates.iter().enumerate() {
                // Every page and every expanded column is numbered 1–9, as the number keys pick.
                let number = (self.state.first as usize + i) % crate::input::CANDIDATE_PAGE_SIZE + 1;
                let tag = format!("{}{}", if self.state.associated { "⇧" } else { "" }, number);
                let hint = if i == 0 && self.state.selected.is_none() && self.state.prediction && !self.state.reading_hint && !self.state.associated {
                    Some(label_piece(&mut self.labels, "Tab")?)
                } else { None };
                let hint_width = hint.as_ref().map_or(0.0, |h| h.width + 6.0 * ratio);
                let hint_middle = hint.as_ref().map_or(0.0, |h| h.middle);
                let number = label_piece(&mut self.labels, &tag)?;
                // A second copy of a word gets a layout of its own, since each is trimmed to its own column.
                let generation = self.generation;
                let copies = match self.words.get_mut(value.as_str()) {
                    Some(copies) => copies,
                    None => self.words.entry(value.clone()).or_default(),
                };
                let word = match copies.iter_mut().find(|w| w.used != generation) {
                    Some(word) => {
                        word.used = generation;
                        word.piece.clone()
                    }
                    None => {
                        let piece = Piece::new(&self.text_factory, value, &text_format, 10000.0, self.size as f32)?;
                        piece.layout.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() }, &ellipsis)?;
                        copies.push(Word { piece: piece.clone(), used: generation });
                        piece
                    }
                };
                let word_width = word.width.ceil();
                let tag_width = if tag.is_empty() { 0.0 } else { number.width + 6.0 * ratio };
                self.row = self.row.max(word.height + 2.0 * ratio);
                self.items.push(Item {
                    word: word.layout,
                    label: number.layout,
                    label_width: number.width,
                    hint: hint.map(|h| h.layout),
                    hint_width,
                    hint_middle,
                    word_width,
                    width: word_width + tag_width + hint_width + 11.0 * ratio,
                    natural: word_width + tag_width + hint_width + 11.0 * ratio,
                    tag: tag_width,
                    word_middle: word.middle,
                    label_middle: number.middle,
                });
            }
            let (generation, renderer) = (self.generation, &self.text);
            self.words.retain(|_, copies| {
                copies.retain(|word| {
                    let keep = generation - word.used < WORD_MEASURES;
                    if !keep {
                        renderer.forget_layout(&word.piece.layout);
                    }
                    keep
                });
                !copies.is_empty()
            });
            let widest_tag = self.items.iter().map(|item| item.tag).fold(0.0, f32::max);
            for item in &mut self.items {
                let extra = widest_tag - item.tag;
                item.tag = widest_tag;
                item.width += extra;
                item.natural += extra;
            }
            // The row shows the whole sentence with the character being chosen (or the Zhuyin being typed,
            // swapped in for its Latin keys) in the accent colour.
            let units: Vec<u16> = self.state.preedit.encode_utf16().collect();
            let cursor = (self.state.cursor as usize).min(units.len());
            let mut mark: Option<(usize, usize)> = None;
            let mut text = units.clone();
            if self.state.reading_hint {
                let hint: Vec<u16> = self.state.candidates.first().map(|h| h.encode_utf16().collect()).unwrap_or_default();
                let raw: Vec<u16> = self.state.candidates.get(1).map(|h| h.encode_utf16().collect()).unwrap_or_default();
                let end = (raw.len()..=cursor).rev().find(|&e| units[e - raw.len()..e] == raw[..]);
                if let (Some(end), false) = (end, hint.is_empty()) {
                    let start = end - raw.len();
                    text.splice(start..end, hint.iter().copied());
                    mark = Some((start, hint.len()));
                } else {
                    text = hint.clone();
                    mark = Some((0, hint.len()));
                }
            } else if self.root_selected == Some(RootFocus::Original) {
                mark = Some((0, units.len()));
            } else if self.anchor_right && cursor < units.len() {
                // Right anchor: the text after the cursor that the selected candidate replaces (one character per
                // syllable, so as many characters as the candidate has; one when nothing is selected).
                let chars = if self.state.associated {
                    1
                } else {
                    self.state.selected.and_then(|i| self.state.candidates.get(i)).map_or(1, |c| c.chars().count().max(1))
                };
                mark = Some((cursor, mark_units(&units[cursor..], chars)));
            } else if !self.anchor_right && !units.is_empty() && cursor < units.len() {
                let mut start = cursor.saturating_sub(1);
                if start > 0 && (0xdc00..0xe000).contains(&units[start]) {
                    start -= 1;
                }
                let len = if (0xd800..0xdc00).contains(&units[start]) { 2 } else { 1 };
                mark = Some((start, len.min(units.len() - start)));
            }
            let english_end = self.state.english_run_utf16_start + self.state.english_run_utf16_len;
            if self.english_hint && self.state.english_run_utf16_len != 0 && candidates.is_empty() {
                if !text.is_empty() { text.extend("  ".encode_utf16()); }
                text.extend("空白：英文斷開".encode_utf16());
            }
            let mut root_spans = Vec::new();
            let root_range = self.root_preview.as_ref().map(|matches| {
                let start = text.len() as u32;
                text.extend("  →  ".encode_utf16());
                for (index, character) in matches.characters.iter().enumerate() {
                    if index != 0 {
                        text.push('、' as u16);
                    }
                    let start_position = text.len() as u32;
                    text.extend(character.encode_utf16(&mut [0; 2]).iter().copied());
                    root_spans.push(DWRITE_TEXT_RANGE {
                        startPosition: start_position,
                        length: character.len_utf16() as u32,
                    });
                }
                if matches.has_more {
                    text.push('…' as u16);
                }
                DWRITE_TEXT_RANGE { startPosition: start, length: text.len() as u32 - start }
            }).or_else(|| self.root_codes.as_ref().map(|codes| {
                let start = text.len() as u32;
                text.extend(codes.encode_utf16());
                DWRITE_TEXT_RANGE { startPosition: start, length: text.len() as u32 - start }
            }));
            if self.state.learning_unavailable {
                if !text.is_empty() { text.extend("  ".encode_utf16()); }
                text.extend("選字學習暫時無法儲存".encode_utf16());
            }
            if let Some(old) = self.reading.take() {
                self.text.forget_layout(&old);
            }
            self.reading_width = 0.0;
            self.reading_height = 0.0;
            self.reading_mark = None;
            self.root_hits.clear();
            if !text.is_empty() {
                // Alone (still typing, nothing to choose yet) the row is the whole panel and takes the
                // candidates' size; above a candidate row it is smaller.
                let reading_size = if self.items.is_empty() { self.size as f32 } else { (self.size as f32 * 0.8).max(9.0) };
                let (format, sign) = if self.items.is_empty() { (&text_format, &ellipsis) } else { (&small, &small_ellipsis) };
                let layout = self.text_factory.CreateTextLayout(
                    &text,
                    format,
                    10000.0,
                    1000.0,
                )?;
                if self.state.english_run_utf16_len != 0 && english_end as usize <= units.len() {
                    layout.SetUnderline(true, DWRITE_TEXT_RANGE {
                        startPosition: self.state.english_run_utf16_start,
                        length: self.state.english_run_utf16_len,
                    })?;
                }
                let mut m = DWRITE_TEXT_METRICS::default();
                layout.GetMetrics(&mut m)?;
                self.reading_width = m
                    .widthIncludingTrailingWhitespace
                    .min((work_width - 2.0 * READING_SIDE * ratio).max(1.0));
                self.reading_height = m.height + 4.0 * ratio;
                self.reading_middle = middle(&layout, reading_size);
                layout.SetMaxWidth(self.reading_width.max(1.0))?;
                layout.SetTrimming(
                    &DWRITE_TRIMMING {
                        granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                        ..Default::default()
                    },
                    sign,
                )?;
                if let Some((start, length)) = mark.filter(|&(_, n)| n > 0) {
                    let edge = |position: usize| -> Result<f32> {
                        let (mut x, mut y) = (0.0, 0.0);
                        let mut metrics = DWRITE_HIT_TEST_METRICS::default();
                        layout.HitTestTextPosition(position as u32, false, &mut x, &mut y, &mut metrics)?;
                        Ok(x)
                    };
                    self.reading_mark = Some((edge(start)?, edge(start + length)?.min(self.reading_width)));
                    // Any object marks the range; the renderer draws it in the hint colour.
                    let _ = layout.SetDrawingEffect(
                        &self.text_factory,
                        DWRITE_TEXT_RANGE { startPosition: start as u32, length: length as u32 },
                    );
                }
                if let Some(range) = root_range {
                    // Use the panel's hint colour for the results in the reading row.
                    let _ = layout.SetDrawingEffect(&self.text_factory, range);
                }
                for (index, range) in root_spans.into_iter().enumerate() {
                    let (mut x, mut y) = (0.0, 0.0);
                    let mut metrics = DWRITE_HIT_TEST_METRICS::default();
                    layout.HitTestTextPosition(range.startPosition, false, &mut x, &mut y, &mut metrics)?;
                    let right = x + metrics.width;
                    if right <= self.reading_width {
                        layout.SetUnderline(true, range)?;
                        self.root_hits.push((index, x, right));
                    }
                }
                self.reading = Some(layout);
            }
            self.work_width = work_width;
            let width = self.fit_view(self.state.selected);
            for item in &self.items {
                // Only a word wider than its room is trimmed; the rest stay as they were measured and drawn.
                let room = (item.width - item.tag - item.hint_width - 11.0 * ratio).max(1.0);
                let limit = if room < item.word_width { room } else { 10000.0 };
                if item.word.GetMaxWidth() != limit {
                    item.word.SetMaxWidth(limit)?;
                    self.text.forget_layout(&item.word);
                }
            }
            Ok(width.max(self.reading_width + 2.0 * READING_SIDE * ratio).min(work_width))
        }
    }
    /// Where the candidate row starts: below the reading row and its divider when there is one.
    fn top(&self) -> f32 {
        let ratio = self.size as f32 / 16.0;
        if self.reading.is_none() {
            5.0 * ratio
        } else if self.items.is_empty() {
            READING_TOP * ratio + self.reading_height
        } else {
            READING_TOP * ratio + self.reading_height + 3.0 * ratio
        }
    }
    fn row_top(&self, index: usize) -> f32 {
        let row = self.cell(index).1;
        self.top() + row as f32 * (self.row + 2.0 * self.size as f32 / 16.0)
    }
    fn visible_index(&self, index: usize) -> bool {
        index >= self.start && index < self.end && (self.state.columns == 0 || !self.vertical_order()
            || (self.start % COLUMN_ROWS..self.start % COLUMN_ROWS + self.visible_rows).contains(&(index % COLUMN_ROWS)))
    }
    fn vertical_order(&self) -> bool {
        if self.state.columns == 0 { self.vertical } else { self.state.columns == 1 }
    }
    fn horizontal_columns(&self) -> usize {
        if self.state.columns > 1 { self.state.columns as usize } else { crate::input::HORIZONTAL_COLUMNS }
    }
    fn cell(&self, index: usize) -> (usize, usize) {
        if self.state.columns > 0 || !self.vertical_order() {
            if self.vertical_order() { (index / COLUMN_ROWS - self.start / COLUMN_ROWS, index % COLUMN_ROWS - self.start % COLUMN_ROWS) }
            else { ((index - self.start) % self.horizontal_columns(), (index - self.start) / self.horizontal_columns()) }
        } else { (0, index - self.start) }
    }
    fn height(&self) -> f32 {
        let lines = self.visible_rows;
        let rows = if self.items.is_empty() {
            0.0
        } else {
            lines as f32 * self.row + lines.saturating_sub(1) as f32 * 2.0 * self.size as f32 / 16.0
        };
        // A reading row alone gets the same room below as above, so its text sits in the middle.
        let bottom = if self.items.is_empty() { READING_TOP } else { 5.0 };
        self.top() + rows + bottom * self.size as f32 / 16.0
    }
    fn fit_view(&mut self, selected: Option<usize>) -> f32 {
        let ratio = self.size as f32 / 16.0;
        let count = self.items.len();
        if count == 0 {
            self.start = 0;
            self.end = 0;
            self.visible_rows = 0;
            return 0.0;
        }
        let gap = 2.0 * ratio;
        let rows = (self.work_height - self.top() - 5.0 * ratio + gap) / (self.row + gap);
        let vertical = self.vertical_order();
        let logical_columns = if vertical { 1 } else { self.horizontal_columns() };
        (self.start, self.end, self.visible_rows) = grid_window(count, selected, self.start, rows.max(1.0) as usize, logical_columns);
        if self.state.columns == 0 && vertical {
            self.end = (self.start + self.visible_rows).min(count);
        }
        let columns = if vertical { self.end.div_ceil(COLUMN_ROWS) - self.start / COLUMN_ROWS }
            else { logical_columns.min(self.end - self.start) };
        let minimum = if self.state.columns == 0 && vertical { 112.0 * ratio } else { 0.0 };
        let mut widths = vec![minimum; columns];
        // Number, Tab hint and padding keep their width; only the words shrink.
        let mut fixed = vec![0.0f32; columns];
        for i in self.start..self.end {
            if !self.visible_index(i) { continue; }
            let col = self.cell(i).0;
            let item = &self.items[i];
            widths[col] = widths[col].max(item.natural);
            fixed[col] = fixed[col].max(item.natural - item.word_width);
        }
        let gaps = (columns - 1) as f32 * gap;
        let natural = widths.iter().sum::<f32>();
        let available = (self.work_width - 10.0 * ratio - gaps).max(1.0);
        let fixed_total = fixed.iter().sum::<f32>();
        let column_widths: Vec<f32> = if natural <= available {
            widths
        } else if fixed_total < available {
            let words = (natural - fixed_total).max(1.0);
            let scale = (available - fixed_total) / words;
            widths.iter().zip(&fixed).map(|(width, fixed)| fixed + (width - fixed).max(0.0) * scale).collect()
        } else {
            // Not even the numbers fit: shrink everything evenly, as before.
            widths.iter().map(|width| width * available / natural).collect()
        };
        for i in self.start..self.end {
            if !self.visible_index(i) { continue; }
            self.items[i].width = column_widths[self.cell(i).0];
        }
        (column_widths.iter().sum::<f32>() + gaps + 10.0 * ratio).min(self.work_width)
    }
    /// Left edge, top and width of candidate `i` inside the panel.
    fn slot(&self, i: usize) -> (f32, f32, f32) {
        let ratio = self.size as f32 / 16.0;
        let mut x = 5.0 * ratio;
        let column = self.cell(i).0;
        for col in 0..column {
            let first = if self.state.columns > 0 && self.vertical_order() { (self.start / COLUMN_ROWS + col) * COLUMN_ROWS + self.start % COLUMN_ROWS }
                else { self.start + col };
            x += self.items[first].width + 2.0 * ratio;
        }
        (x, self.row_top(i), self.items[i].width)
    }
    /// The highlight where it is drawn now: gliding toward the selected candidate or resting on it.
    fn highlight(&self) -> Option<(f32, f32, f32)> {
        let selected = self.state.selected.filter(|&i| self.visible_index(i))?;
        let to = self.slot(selected);
        let Some((start, from)) = self.glide else { return Some(to) };
        let Some(t) = progress(Some(start), GLIDE_MS, GLIDE) else { return Some(to) };
        let mix = |a: f32, b: f32| a + (b - a) * t;
        Some((mix(from.0, to.0), mix(from.1, to.1), mix(from.2, to.2)))
    }
    fn moving(&self) -> bool {
        progress(self.opened, NORMAL_MS as f32, SPRING).is_some()
            || progress(self.glide.map(|g| g.0), GLIDE_MS, GLIDE).is_some()
            || progress(self.morph.map(|m| m.0), MORPH_MS, GLIDE).is_some()
    }
    /// The panel as drawn now: its size in DIPs and its top-left in physical pixels, gliding toward where it rests.
    fn view(&self) -> ((f32, f32), (i32, i32)) {
        let Some((start, size, origin)) = self.morph else { return (self.panel, self.origin) };
        let Some(t) = progress(Some(start), MORPH_MS, GLIDE) else { return (self.panel, self.origin) };
        let mix = |a: f32, b: f32| a + (b - a) * t;
        let place = |a: i32, b: i32| mix(a as f32, b as f32).round() as i32;
        ((mix(size.0, self.panel.0), mix(size.1, self.panel.1)), (place(origin.0, self.origin.0), place(origin.1, self.origin.1)))
    }
    unsafe fn animate(&self) {
        if self.opened.is_some() || self.glide.is_some() || self.morph.is_some() {
            SetTimer(Some(self.window), TIMER, 8, None);
        }
    }
    /// The window rectangle (x, y, width, height) for a panel of `panel` DIPs whose top-left is `x, y`, in physical pixels.
    fn frame(&self, panel: (f32, f32), x: i32, y: i32) -> (i32, i32, i32, i32) {
        let (side, top) = ((SIDE * self.scale).round() as i32, (TOP * self.scale).round() as i32);
        let width = (panel.0 * self.scale).ceil() as i32 + 2 * side;
        let height = ((panel.1 + TOP + BOTTOM) * self.scale).ceil() as i32;
        (x - side, y - top, width, height)
    }
    pub fn publish(
        &mut self,
        state: Snapshot,
        theme: u32,
        size: u32,
        vertical: bool,
        caret: RECT,
        visible: bool,
    ) -> Result<()> {
        unsafe {
            let state = crate::input::prediction_wait_view(state, &self.state);
            self.sequence = self.sequence.wrapping_add(1);
            self.pressed = None;
            if !visible || (state.candidates.is_empty() && state.preedit.is_empty()
                && state.english_run_utf16_len == 0 && self.root_codes.is_none())
            {
                self.hide();
                return Ok(());
            }
            let shown = self.shown();
            // A panel on screen glides from where it is drawn now, even halfway through an earlier glide.
            let (was, at) = self.view();
            // Moving the selection inside the same page glides the highlight from where it is drawn now.
            let same = shown && self.state.candidates == state.candidates && self.state.first == state.first && self.size == size;
            let from = if same && self.state.selected != state.selected { self.highlight() } else { None };
            let page = self.start;
            if self.state.candidates != state.candidates || self.state.first != state.first || self.state.columns != state.columns || self.vertical != vertical {
                self.start = 0;
                self.wheel_delta = 0;
            }
            self.state = state;
            self.rest.get_mut().current = false;
            self.vertical = vertical;
            self.theme = theme;
            self.size = size;
            // Settings and theme changes refresh the palette as they are broadcast.
            if self.palette_for != (theme, self.appearance) {
                self.palette = Palette::with(theme, self.appearance)?;
                self.palette_for = (theme, self.appearance);
            }
            let mut monitor = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            GetMonitorInfoW(
                MonitorFromRect(&caret, MONITOR_DEFAULTTONEAREST),
                &mut monitor,
            )
            .ok()?;
            if let Ok(width) = std::env::var("SHANJIE_VERIFY_WORK_WIDTH") {
                monitor.rcWork.right = monitor.rcWork.left + width.parse::<i32>().unwrap();
            }
            let awareness =
                SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let result = (|| -> Result<()> {
                let scale = self.scale;
                if shown {
                    // Moving the visible window to the caret first would flash it there before the glide.
                    let (mut dpi, mut unused) = (96u32, 96u32);
                    let screen = MonitorFromRect(&caret, MONITOR_DEFAULTTONEAREST);
                    if GetDpiForMonitor(screen, MDT_EFFECTIVE_DPI, &mut dpi, &mut unused).is_ok() {
                        self.scale = dpi as f32 / 96.0;
                    }
                } else {
                    SetWindowPos(
                        self.window,
                        None,
                        caret.left,
                        caret.bottom,
                        0,
                        0,
                        SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOZORDER,
                    )?;
                    self.scale = GetDpiForWindow(self.window) as f32 / 96.0;
                }
                let spacing = (6.0 * self.scale).round() as i32;
                let room = (monitor.rcWork.bottom - caret.bottom).max(caret.top - monitor.rcWork.top) - spacing;
                self.work_height = room as f32 / self.scale;
                let measured = self.measure((monitor.rcWork.right - monitor.rcWork.left) as f32 / self.scale)?;
                self.panel = (measured, self.height());
                let width = (measured * self.scale).ceil() as i32;
                let height = (self.panel.1 * self.scale).ceil() as i32;
                let mut x = caret.left.clamp(
                    monitor.rcWork.left,
                    (monitor.rcWork.right - width).max(monitor.rcWork.left),
                );
                let gap = (6.0 * self.scale).round() as i32;
                let mut y = caret.bottom + gap;
                self.above = y + height > monitor.rcWork.bottom;
                if self.above {
                    y = caret.top - height - gap;
                }
                y = y.max(monitor.rcWork.top);
                if std::env::var_os("SHANJIE_VERIFY_UI").is_some() {
                    x = -12000;
                    y = -12000;
                }
                let motion = animated(self.appearance.animation);
                self.origin = (x, y);
                if !shown {
                    self.opened = motion.then(Instant::now);
                    self.glide = None;
                    self.morph = None;
                } else {
                    self.glide = from.filter(|_| motion && self.start == page).map(|f| (Instant::now(), f));
                    let moved = was != self.panel || at != self.origin;
                    // A new monitor scale changes what the DIP sizes mean, so that jump is not animated.
                    self.morph = (motion && moved && scale == self.scale).then(|| (Instant::now(), was, at));
                }
                let (panel, (x, y)) = self.view();
                let (x, y, w, h) = self.frame(panel, x, y);
                // The bitmap update below places and sizes a window already on screen.
                let keep = if shown { SWP_NOMOVE | SWP_NOSIZE } else { SET_WINDOW_POS_FLAGS(0) };
                SetWindowPos(self.window, Some(HWND_TOPMOST), x, y, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW | keep)?;
                self.display()?;
                self.animate();
                Ok(())
            })();
            SetThreadDpiAwarenessContext(awareness);
            result
        }
    }
    unsafe fn display(&self) -> Result<()> {
        // The window follows the panel's glide: each frame sets its place with the new bitmap. Meanwhile it keeps the
        // larger of the two sizes, so a frame does not resize it; the panel's surface leaves the rest transparent.
        let (panel, (x, y)) = self.view();
        let (x, y, mut w, mut h) = self.frame(panel, x, y);
        if let Some((_, from, _)) = self.morph.filter(|m| progress(Some(m.0), MORPH_MS, GLIDE).is_some()) {
            let (.., fw, fh) = self.frame((from.0.max(self.panel.0), from.1.max(self.panel.1)), 0, 0);
            (w, h) = (w.max(fw), h.max(fh));
        }
        let mut cached = self.buffer.borrow_mut();
        // The bitmap only grows, so a panel gliding to a new size draws into the one it has.
        if cached.as_ref().is_none_or(|b| b.width < w || b.height < h) {
            let (width, height) = cached.as_ref().map_or((w, h), |b| (b.width.max(w), b.height.max(h)));
            *cached = None;
            *cached = Some(Buffer::new(width, height)?);
        }
        let buffer = cached.as_mut().unwrap();
        self.paint(buffer, w, h, panel)?;
        let position = POINT { x, y };
        let size = SIZE { cx: w, cy: h };
        let fade = progress(self.opened, FAST_MS as f32, SMOOTH).unwrap_or(1.0);
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: (255.0 * fade).round().clamp(0.0, 255.0) as u8,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        UpdateLayeredWindow(
            self.window,
            None,
            Some(&position),
            Some(&size),
            Some(buffer.dc),
            Some(&POINT::default()),
            COLORREF(0),
            Some(&blend),
            ULW_ALPHA,
        )?;
        let _ = ValidateRect(Some(self.window), None);
        Ok(())
    }
    /// Draws the panel at `panel` DIPs into the top-left `w` x `h` pixels of `buffer`. The entrance shrinks the frame
    /// at rest toward the panel's edge next to the caret.
    unsafe fn paint(&self, buffer: &mut Buffer, w: i32, h: i32, panel: (f32, f32)) -> Result<()> {
        let stride = buffer.width as usize;
        let mut rest = self.rest.borrow_mut();
        let Some(t) = progress(self.opened, NORMAL_MS as f32, SPRING) else {
            *rest = Rest::default();
            return self.draw(&mut Canvas::new(buffer.pixels_mut(), stride, w, h), panel);
        };
        let still = progress(self.glide.map(|g| g.0), GLIDE_MS, GLIDE).is_none()
            && progress(self.morph.map(|m| m.0), MORPH_MS, GLIDE).is_none();
        if !(rest.current && still && rest.pixels.len() == (w * h) as usize) {
            rest.current = false;
            rest.pixels.resize((w * h) as usize, 0);
            self.draw(&mut Canvas::new(&mut rest.pixels, w as usize, w, h), panel)?;
        }
        rest.current = still;
        let origin = ((SIDE * self.scale).round(), (TOP * self.scale).round());
        let anchor = (origin.0 + panel.0 / 2.0 * self.scale, origin.1 + if self.above { panel.1 * self.scale } else { 0.0 });
        Canvas::new(buffer.pixels_mut(), stride, w, h).scaled(&rest.pixels, w, h, anchor, OPEN_SCALE + (1.0 - OPEN_SCALE) * t);
        Ok(())
    }
    /// Draws the panel at rest; while it glides the content keeps its resting layout, clipped to the panel.
    unsafe fn draw(&self, canvas: &mut Canvas, panel: (f32, f32)) -> Result<()> {
        let (width, height) = panel;
        // Pixels per DIP, and the panel's top-left on whole pixels, so centred in the window its right side mirrors
        // its left.
        let s = self.scale;
        let origin = ((SIDE * s).round(), (TOP * s).round());
        let shape = |l: f32, t: f32, r: f32, b: f32, radius: f32| Shape {
            left: origin.0 + l * s,
            top: origin.1 + t * s,
            right: origin.0 + r * s,
            bottom: origin.1 + b * s,
            radius: radius * s,
        };
        let area = |l: f32, t: f32, r: f32, b: f32| Rect::covering(origin.0 + l * s, origin.1 + t * s, origin.0 + r * s, origin.1 + b * s);
        let ratio = self.size as f32 / 16.0;
        let radius = 14.0 * ratio;
        let mut panel = shape(0.0, 0.0, width, height, radius);
        panel.right = origin.0 + (width * s).ceil();
        panel.bottom = panel.bottom.round();
        Chrome {
            panel,
            scale: s,
            shadow: self.palette.shadow,
            background: self.palette.background,
            border: self.palette.border,
            edge: self.palette.edge,
        }
        .draw(canvas, &mut self.backdrop.borrow_mut());
        let inside = area(0.0, 0.0, width, height);
        // Each layout is clipped to its own box, as Direct2D's clip option does.
        let text = |canvas: &mut Canvas, layout: &IDWriteTextLayout, x: f32, y: f32, color: D2D1_COLOR_F, clip: Rect| {
            let bounds = area(x, y, x + layout.GetMaxWidth(), y + layout.GetMaxHeight());
            let mut pen = Pen { canvas, color, effect: self.palette.hint, clip: clip.and(bounds), scale: s, origin };
            Text::draw(&self.text, layout, &mut pen, x, y)
        };
        if let Some(reading) = &self.reading {
            let (left, row) = (READING_SIDE * ratio, READING_TOP * ratio);
            let root_mark = match self.root_selected {
                Some(RootFocus::Match(selected)) => self.root_hits.iter()
                    .find(|&&(index, _, _)| index == selected).map(|&(_, a, b)| (a, b)),
                _ => None,
            };
            // The accent pill follows the focused root result or the active reading.
            if let Some((a, b)) = root_mark.or(self.reading_mark).filter(|&(a, b)| b > a) {
                let pill = shape(left + a - 3.0 * ratio, row + ratio, left + b + 3.0 * ratio, row + self.reading_height - ratio, 6.0 * ratio);
                canvas.fill(inside, pill, Ink::new(self.palette.mark));
            }
            text(canvas, reading, left, row + self.reading_height / 2.0 - self.reading_middle, self.palette.label, inside)?;
            if !self.items.is_empty() {
                // A one-pixel line, as thin at every scale.
                let y = origin.1 + (self.top() - 1.5 * ratio) * s;
                canvas.rectangle(inside, origin.0 + 12.0 * ratio * s, y - 0.5, origin.0 + (width - 12.0 * ratio) * s, y + 0.5, Ink::new(self.palette.divider));
            }
        }
        // Item corners, concentric with the panel.
        let corner = (self.row * 0.36).min(9.0 * ratio);
        if let Some((x, y, w)) = self.highlight() {
            canvas.fill(inside, shape(x, y, x + w, y + self.row, corner), Ink::new(self.palette.accent));
        }
        for i in self.start..self.end {
            if !self.visible_index(i) { continue; }
            let item = &self.items[i];
            let selected = self.state.selected == Some(i);
            let (x, y, _) = self.slot(i);
            let cell = inside.and(area(x, y, x + item.width, y + self.row));
            let number = if selected { D2D1_COLOR_F { a: self.palette.selected.a * 0.8, ..self.palette.selected } } else { self.palette.number };
            let label = x + 4.0 * ratio + (item.tag - 6.0 * ratio - item.label_width).max(0.0);
            text(canvas, &item.label, label, y + self.row / 2.0 - item.label_middle, number, cell)?;
            let mut ink = if selected { self.palette.selected } else { self.palette.text };
            if self.state.prediction_pending { ink.a *= 0.6; }
            text(canvas, &item.word, x + 4.0 * ratio + item.tag, y + self.row / 2.0 - item.word_middle, ink, cell)?;
            if let Some(hint) = &item.hint {
                let word_width = item.word_width.min((item.width - item.tag - item.hint_width - 11.0 * ratio).max(1.0));
                text(canvas, hint, x + 4.0 * ratio + item.tag + word_width + 6.0 * ratio, y + self.row / 2.0 - item.hint_middle, self.palette.hint, cell)?;
            }
        }
        Ok(())
    }
}
impl Drop for Host {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.window);
            let _ = UnregisterClassW(
                w!("ShanjieRustCandidates"),
                Some(HINSTANCE(crate::tsf::module().0)),
            );
        }
    }
}
unsafe extern "system" fn procedure(window: HWND, message: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let mut ptr = GetWindowLongPtrW(window, GWLP_USERDATA) as *mut Host;
    if message == WM_NCCREATE {
        ptr = (*(lp.0 as *const CREATESTRUCTW)).lpCreateParams.cast();
        SetWindowLongPtrW(window, GWLP_USERDATA, ptr as _);
    }
    if message == WM_MOUSEACTIVATE {
        return LRESULT(MA_NOACTIVATE as isize);
    }
    if message == WM_ERASEBKGND {
        return LRESULT(1);
    }
    if message == WM_PAINT {
        let mut ps = PAINTSTRUCT::default();
        BeginPaint(window, &mut ps);
        let _ = EndPaint(window, &ps);
        return LRESULT(0);
    }
    if !ptr.is_null() {
        if message == WM_PRINTCLIENT {
            let host = &*ptr;
            let mut rect = RECT::default();
            let _ = GetClientRect(window, &mut rect);
            if let Ok(mut buffer) = Buffer::new(rect.right, rect.bottom) {
                if host.paint(&mut buffer, rect.right, rect.bottom, host.view().0).is_ok() {
                    let _ = BitBlt(HDC(wp.0 as _), 0, 0, rect.right, rect.bottom, Some(buffer.dc), 0, 0, SRCCOPY);
                }
            }
            return LRESULT(0);
        }
        if message == WM_SETCURSOR && lp.0 as u16 == HTCLIENT as u16 {
            let host = &*ptr;
            let mut point = POINT::default();
            if !host.root_hits.is_empty()
                && GetCursorPos(&mut point).is_ok()
                && ScreenToClient(window, &mut point).as_bool()
                && host.root_at(point.x, point.y).is_some()
            {
                SetCursor(LoadCursorW(None, IDC_HAND).ok());
                return LRESULT(1);
            }
        }
        if matches!(message, WM_LBUTTONDOWN | WM_LBUTTONUP) {
            let host = &mut *ptr;
            if !host.shown() || host.state.reading_hint {
                host.pressed = None;
                return LRESULT(0);
            }
            let px = i32::from(lp.0 as u16 as i16);
            let py = i32::from((lp.0 >> 16) as u16 as i16);
            let hit = host.root_at(px, py).map(Pressed::Root).or_else(|| {
                if host.state.prediction_pending {
                    return None;
                }
                let x = px as f32 / host.scale - SIDE;
                let y = py as f32 / host.scale - TOP;
                (host.start..host.end).find(|&i| {
                    if !host.visible_index(i) { return false; }
                    let (left, top, width) = host.slot(i);
                    x >= left && x < left + width && y >= top && y < top + host.row
                }).map(Pressed::Candidate)
            });
            if message == WM_LBUTTONDOWN {
                host.pressed = hit;
                if hit.is_some() {
                    let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT {
                        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: window,
                        dwHoverTime: 0,
                    });
                }
            } else if let Some(pressed) = host.pressed.take().filter(|&pressed| hit == Some(pressed)) {
                let (action, index) = match pressed {
                    Pressed::Candidate(index) => (PICK_MESSAGE, index),
                    Pressed::Root(index) => (PICK_ROOT_MESSAGE, index),
                };
                let _ = PostMessageW(
                    Some(host.callback), action, WPARAM(index), LPARAM(host.sequence as isize),
                );
            }
            return LRESULT(0);
        }
        if matches!(message, WM_MOUSELEAVE | WM_CANCELMODE | WM_CAPTURECHANGED) {
            let host = &mut *ptr;
            host.pressed = None;
            host.wheel_delta = 0;
        }
        if message == WM_MOUSEWHEEL {
            let host = &mut *ptr;
            if host.shown() && host.can_scroll() {
                // A wheel notch may arrive in small increments.
                host.wheel_delta += i32::from((wp.0 >> 16) as u16 as i16);
                if host.wheel_delta.unsigned_abs() >= WHEEL_DELTA {
                    let forward = host.wheel_delta < 0;
                    host.wheel_delta = 0;
                    let _ = PostMessageW(
                        Some(host.callback), SCROLL_MESSAGE, WPARAM(usize::from(forward)), LPARAM(host.sequence as isize),
                    );
                }
            }
            return LRESULT(0);
        }
        if message == WM_TIMER && wp.0 == TIMER {
            let host = &mut *ptr;
            if !host.moving() {
                host.opened = None;
                host.glide = None;
                host.morph = None;
                let _ = KillTimer(Some(window), TIMER);
            }
            let _ = host.display();
            return LRESULT(0);
        }
        if [
            WM_SETTINGCHANGE,
            WM_SYSCOLORCHANGE,
            WM_THEMECHANGED,
            WM_DWMCOLORIZATIONCOLORCHANGED,
        ]
        .contains(&message)
        {
            let host = &mut *ptr;
            if !animated(host.appearance.animation) {
                host.opened=None;host.glide=None;host.morph=None;
                let _=KillTimer(Some(window),TIMER);
            }
            if let Ok(p) = Palette::with(host.theme, host.appearance) {
                host.palette = p;
                host.palette_for = (host.theme, host.appearance);
            }
            host.rest.get_mut().current = false;
            if host.shown() {
                let _ = host.display();
            }
            return LRESULT(0);
        }
    }
    DefWindowProcW(window, message, wp, lp)
}
/// A premultiplied BGRA DIB section selected into a memory DC.
struct Buffer {
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u32,
    width: i32,
    height: i32,
}
impl Buffer {
    unsafe fn new(width: i32, height: i32) -> Result<Self> {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut pixels = std::ptr::null_mut();
        let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut pixels, None, 0)?;
        let dc = CreateCompatibleDC(None);
        let old = SelectObject(dc, bitmap.into());
        Ok(Self { dc, bitmap, old, bits: pixels.cast(), width, height })
    }
    fn pixels(&self) -> &[u32] {
        unsafe { std::slice::from_raw_parts(self.bits, (self.width * self.height) as usize) }
    }
    fn pixels_mut(&mut self) -> &mut [u32] {
        unsafe { std::slice::from_raw_parts_mut(self.bits, (self.width * self.height) as usize) }
    }
}
impl Drop for Buffer {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteDC(self.dc);
            let _ = DeleteObject(self.bitmap.into());
        }
    }
}
#[cfg(test)]
mod grid_tests {
    use super::*;
    #[test]
    fn custom_accent_and_black_surface_follow_the_profile() {
        if crate::appearance::high_contrast() { return; }
        let mut appearance = crate::appearance::Appearance::default();
        appearance.accent = shanjie_shell::appearance::Accent::Custom(0xffff00);
        appearance.pure_black = true;
        let dark = Palette::with(2, appearance).unwrap();
        assert_eq!((dark.background.r, dark.background.g, dark.background.b, dark.background.a), (0.0, 0.0, 0.0, 1.0));
        assert_eq!((dark.accent.r, dark.accent.g, dark.accent.b), (1.0, 1.0, 0.0));
        assert_eq!((dark.selected.r, dark.selected.g, dark.selected.b), (0.0, 0.0, 0.0), "a light accent selects with black text");
        assert!(Palette::with(1, appearance).unwrap().background.r > 0.9, "pure black only applies to the dark theme");
    }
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
    #[test]
    fn the_grid_window_keeps_whole_rows_and_the_selection_visible() {
        assert_eq!(grid_window(45, Some(0), 0, 20, 3), (0, 45, 15), "everything fits");
        assert_eq!(grid_window(44, Some(43), 0, 20, 3), (0, 44, 15), "a short last row");
        assert_eq!(grid_window(45, Some(0), 0, 4, 3), (0, 12, 4));
        assert_eq!(grid_window(45, Some(12), 0, 4, 3), (3, 15, 4), "down scrolls one row");
        assert_eq!(grid_window(45, Some(5), 3, 4, 3), (3, 15, 4), "inside: no movement");
        assert_eq!(grid_window(45, Some(2), 3, 4, 3), (0, 12, 4), "up scrolls one row");
        assert_eq!(grid_window(45, Some(44), 0, 4, 3), (33, 45, 4));
        assert_eq!(grid_window(44, Some(43), 0, 4, 3), (33, 44, 4));
        assert_eq!(grid_window(45, Some(20), 0, 0, 3), (18, 21, 1), "always one row");
        assert_eq!(grid_window(9, None, 6, 20, 3), (0, 9, 3), "a stale start is clamped");
        assert_eq!(grid_window(45, Some(0), 0, 20, 9), (0, 45, 5), "a horizontal row holds one page");
        assert_eq!(grid_window(45, Some(44), 0, 4, 9), (9, 45, 4), "horizontal scrolling keeps whole pages");
        assert_eq!(grid_window(45, Some(9), 0, 20, 1), (0, 27, 9), "the original page is the first column");
        assert_eq!(grid_window(45, Some(30), 0, 20, 1), (9, 36, 9), "later columns remain visible");
        assert_eq!(grid_window(45, Some(44), 0, 4, 1), (23, 45, 4), "a short work area scrolls rows and columns");
        assert_eq!(grid_window(5, Some(4), 0, 20, 1), (0, 5, 5), "a short list uses one column");
    }
}
