//! Double-buffered GDI painting in the candidate window's palette.
use super::{layout, Hit, State};
use shanjie_shell::symbols::{self, CATEGORIES};
use windows::Win32::{
    Foundation::*,
    Graphics::{Direct2D::Common::D2D1_COLOR_F, Gdi::*},
    UI::{HiDpi::GetDpiForWindow, WindowsAndMessaging::GetClientRect},
};

const RECENT: &str = "最近使用";
const EMPTY_RECENT: &str = "點選的符號會出現在這裡";

#[derive(Clone, Copy)]
pub(super) struct Colors {
    background: COLORREF,
    pub(super) border: COLORREF,
    text: COLORREF,
    /// Page names and the status line.
    hint: COLORREF,
    accent: COLORREF,
    /// The current page and the pressed-looking hover.
    selected: COLORREF,
}

/// `amount` of the way from `from` to `to`, as an opaque GDI color.
fn mix(from: D2D1_COLOR_F, to: D2D1_COLOR_F, amount: f32) -> COLORREF {
    let channel = |a: f32, b: f32| ((a + (b - a) * amount).clamp(0.0, 1.0) * 255.0).round() as u32;
    COLORREF(channel(from.r, to.r) | channel(from.g, to.g) << 8 | channel(from.b, to.b) << 16)
}

impl From<&crate::candidate::Palette> for Colors {
    // Tints come from the text color, so they keep their contrast in light, dark and custom themes.
    fn from(p: &crate::candidate::Palette) -> Self {
        Self {
            background: mix(p.background, p.text, 0.0),
            border: mix(p.border, p.border, 0.0),
            text: mix(p.text, p.text, 0.0),
            hint: mix(p.background, p.text, 0.62),
            accent: mix(p.accent, p.accent, 0.0),
            selected: mix(p.background, p.text, 0.09),
        }
    }
}

/// Fonts for one DPI.
pub(super) struct Fonts {
    dpi: u32,
    ui: HFONT,
    symbol: HFONT,
}

impl Fonts {
    unsafe fn new(dpi: u32) -> Self {
        let scale = dpi as f32 / 96.0;
        let family = crate::font::family();
        let font = |size: i32, weight: i32| {
            CreateFontW(
                -px(size, scale),
                0,
                0,
                0,
                weight,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                CLEARTYPE_QUALITY,
                DEFAULT_PITCH.0 as u32,
                &family,
            )
        };
        Self {
            dpi,
            ui: font(14, 400),
            symbol: font(21, 400),
        }
    }
}

impl Drop for Fonts {
    fn drop(&mut self) {
        // SAFETY: Both fonts were created by `Fonts::new` and are not selected into a live DC.
        unsafe {
            for font in [self.ui, self.symbol] {
                if !font.is_invalid() {
                    let _ = DeleteObject(font.into());
                }
            }
        }
    }
}

pub(super) fn px(value: i32, scale: f32) -> i32 {
    (value as f32 * scale).round() as i32
}

struct Canvas {
    dc: HDC,
    scale: f32,
}

impl Canvas {
    fn rect(&self, (left, top, right, bottom): layout::Rect) -> RECT {
        RECT {
            left: px(left, self.scale),
            top: px(top, self.scale),
            right: px(right, self.scale),
            bottom: px(bottom, self.scale),
        }
    }

    unsafe fn fill(&self, area: RECT, color: COLORREF, radius: i32) {
        let brush = CreateSolidBrush(color);
        let pen = CreatePen(PS_SOLID, 1, color);
        let old_brush = SelectObject(self.dc, brush.into());
        let old_pen = SelectObject(self.dc, pen.into());
        let r = px(radius, self.scale);
        let _ = RoundRect(self.dc, area.left, area.top, area.right, area.bottom, r, r);
        SelectObject(self.dc, old_pen);
        SelectObject(self.dc, old_brush);
        let _ = DeleteObject(pen.into());
        let _ = DeleteObject(brush.into());
    }

    unsafe fn text(
        &self,
        text: &str,
        mut area: RECT,
        font: HFONT,
        color: COLORREF,
        format: DRAW_TEXT_FORMAT,
    ) {
        let mut wide: Vec<u16> = text.encode_utf16().collect();
        let old = SelectObject(self.dc, font.into());
        SetTextColor(self.dc, color);
        DrawTextW(
            self.dc,
            &mut wide,
            &mut area,
            format | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
        );
        SelectObject(self.dc, old);
    }
}

/// Insets a rectangle on every side.
fn inset(area: RECT, by: i32) -> RECT {
    RECT {
        left: area.left + by,
        top: area.top + by,
        right: area.right - by,
        bottom: area.bottom - by,
    }
}

unsafe fn draw(state: &State, canvas: &Canvas, fonts: &Fonts, size: RECT) {
    let colors = state.colors;
    let hover = state.hover.get();
    canvas.fill(size, colors.background, 0);
    canvas.text(
        "符號",
        canvas.rect(layout::title()),
        fonts.ui,
        colors.text,
        DT_LEFT,
    );
    let close = canvas.rect(layout::close());
    if hover == Some(Hit::Close) {
        canvas.fill(close, colors.selected, 6);
    }
    canvas.text("✕", close, fonts.ui, colors.text, DT_CENTER);
    draw_pages(state, canvas, fonts);
    draw_symbols(state, canvas, fonts);
}

unsafe fn draw_pages(state: &State, canvas: &Canvas, fonts: &Fonts) {
    let (colors, hover) = (state.colors, state.hover.get());
    for index in 0..layout::PAGES as usize {
        let area = canvas.rect(layout::page(index));
        let current = state.page.get() == index;
        if current || hover == Some(Hit::Page(index)) {
            canvas.fill(area, colors.selected, 6);
        }
        if current {
            let bar = RECT {
                left: area.left,
                top: area.top + px(7, canvas.scale),
                right: area.left + px(3, canvas.scale),
                bottom: area.bottom - px(7, canvas.scale),
            };
            canvas.fill(bar, colors.accent, 2);
        }
        let name = if index == 0 {
            RECENT
        } else {
            CATEGORIES[index - 1].name
        };
        let label = RECT {
            left: area.left + px(12, canvas.scale),
            ..area
        };
        canvas.text(
            name,
            label,
            fonts.ui,
            if current { colors.text } else { colors.hint },
            DT_LEFT,
        );
    }
}

unsafe fn draw_symbols(state: &State, canvas: &Canvas, fonts: &Fonts) {
    let (colors, hover) = (state.colors, state.hover.get());
    let page = state.symbols();
    if page.is_empty() {
        canvas.text(
            EMPTY_RECENT,
            canvas.rect(layout::grid()),
            fonts.ui,
            colors.hint,
            DT_CENTER,
        );
    }
    for (index, symbol) in page.iter().enumerate() {
        let area = canvas.rect(layout::symbol(index));
        if hover == Some(Hit::Symbol(index)) {
            canvas.fill(inset(area, px(2, canvas.scale)), colors.selected, 6);
        }
        canvas.text(
            &symbol.to_string(),
            area,
            fonts.symbol,
            colors.text,
            DT_CENTER,
        );
    }
    if let Some(Hit::Symbol(index)) = hover {
        if let Some(&symbol) = page.get(index) {
            let status = format!("{symbol}　{}", symbols::code_point(symbol));
            let area = canvas.rect(layout::status());
            canvas.text(
                &status,
                RECT {
                    left: area.left + px(8, canvas.scale),
                    ..area
                },
                fonts.ui,
                colors.hint,
                DT_LEFT,
            );
        }
    }
}

pub(super) unsafe fn paint(state: &State, window: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let dc = BeginPaint(window, &mut ps);
    let mut size = RECT::default();
    let _ = GetClientRect(window, &mut size);
    let dpi = GetDpiForWindow(window).max(96);
    {
        let mut fonts = state.fonts.borrow_mut();
        if fonts.as_ref().is_none_or(|f| f.dpi != dpi) {
            *fonts = Some(Fonts::new(dpi));
        }
    }
    let memory = CreateCompatibleDC(Some(dc));
    let bitmap = CreateCompatibleBitmap(dc, size.right, size.bottom);
    let old = SelectObject(memory, bitmap.into());
    SetBkMode(memory, TRANSPARENT);
    if let Some(fonts) = state.fonts.borrow().as_ref() {
        draw(
            state,
            &Canvas {
                dc: memory,
                scale: dpi as f32 / 96.0,
            },
            fonts,
            size,
        );
    }
    let _ = BitBlt(
        dc,
        0,
        0,
        size.right,
        size.bottom,
        Some(memory),
        0,
        0,
        SRCCOPY,
    );
    SelectObject(memory, old);
    let _ = DeleteObject(bitmap.into());
    let _ = DeleteDC(memory);
    let _ = EndPaint(window, &ps);
}
