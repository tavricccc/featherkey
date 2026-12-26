//! DirectWrite + premultiplied DIB renderer for the add-word popup, matching the candidate window chrome.
use crate::candidate::{
    buffer::Buffer,
    raster::{Backdrop, Canvas, Chrome, Ink, Pen, Rect, Shape, Text},
    Palette,
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::{Direct2D::Common::D2D1_COLOR_F, DirectWrite::*, Gdi::*},
        UI::WindowsAndMessaging::*,
    },
};

pub(super) const PANEL_WIDTH: f32 = 360.0;
pub(super) const SIDE_ROOM: f32 = 16.0;
pub(super) const TOP_ROOM: f32 = 12.0;
pub(super) const BOTTOM_ROOM: f32 = 22.0;
const PAD: f32 = 16.0;
const RADIUS: f32 = 14.0;
const BOX_RADIUS: f32 = 9.0;
const BTN_RADIUS: f32 = 8.0;
const BTN_H: f32 = 30.0;
const BTN_W: f32 = 82.0;
const BTN_GAP: f32 = 8.0;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Hit {
    Add,
    Cancel,
}

pub(super) struct View<'a> {
    pub word: &'a str,
    pub reading: &'a str,
    pub reading_placeholder: &'a str,
    pub detail: &'a str,
    pub add_label: &'a str,
    pub saving: bool,
    pub hover: Option<Hit>,
    pub pressed: Option<Hit>,
}

/// Logical DIP rectangles for interactive buttons inside the panel.
#[derive(Clone, Copy, Default)]
pub(super) struct Layout {
    pub add: (f32, f32, f32, f32),
    pub cancel: (f32, f32, f32, f32),
}

impl Layout {
    pub fn hit(&self, dip_x: f32, dip_y: f32) -> Option<Hit> {
        let inside =
            |r: (f32, f32, f32, f32)| dip_x >= r.0 && dip_x <= r.2 && dip_y >= r.1 && dip_y <= r.3;
        if inside(self.add) {
            Some(Hit::Add)
        } else if inside(self.cancel) {
            Some(Hit::Cancel)
        } else {
            None
        }
    }
}

struct Measured {
    tag_l: IDWriteTextLayout,
    tag_w: f32,
    word_l: IDWriteTextLayout,
    read_l: IDWriteTextLayout,
    read_w: f32,
    read_h: f32,
    detail_l: IDWriteTextLayout,
    cancel_l: IDWriteTextLayout,
    cw: f32,
    ch: f32,
    add_l: IDWriteTextLayout,
    aw: f32,
    ah: f32,
    add_w: f32,
    title_y: f32,
    box_y: f32,
    box_h: f32,
    detail_y: f32,
    btn_y: f32,
    panel_h: f32,
    add_rect: (f32, f32, f32, f32),
    cancel_rect: (f32, f32, f32, f32),
}

pub(super) struct Painter {
    factory: IDWriteFactory,
    text: ComObject<Text>,
    family: HSTRING,
    pub palette: Palette,
    backdrop: Backdrop,
    buffer: Option<Buffer>,
    pub layout: Layout,
}

impl Painter {
    pub fn new(palette: Palette) -> Result<Self> {
        // SAFETY: Creates DirectWrite's shared factory.
        let factory: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? };
        let text = Text::new(&factory)?;
        let raw = crate::font::family();
        let family = HSTRING::from_wide(&raw[..raw.len().saturating_sub(1)]);
        Ok(Self {
            factory,
            text,
            family,
            palette,
            backdrop: Backdrop::default(),
            buffer: None,
            layout: Layout::default(),
        })
    }

    fn text_layout(
        &self,
        s: &str,
        size: f32,
        bold: bool,
        max_w: f32,
    ) -> Result<(IDWriteTextLayout, f32, f32)> {
        // SAFETY: DirectWrite COM calls with valid live locals.
        unsafe {
            let weight = if bold {
                DWRITE_FONT_WEIGHT_SEMI_BOLD
            } else {
                DWRITE_FONT_WEIGHT_NORMAL
            };
            let format = self.factory.CreateTextFormat(
                &self.family,
                None,
                weight,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                w!("zh-TW"),
            )?;
            format.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP)?;
            let wide = HSTRING::from(s);
            let layout = self
                .factory
                .CreateTextLayout(&wide, &format, max_w.max(20.0), 400.0)?;
            let mut m = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut m)?;
            Ok((layout, m.widthIncludingTrailingWhitespace, m.height))
        }
    }

    fn measure(&self, view: &View<'_>) -> Result<Measured> {
        let inner_w = PANEL_WIDTH - PAD * 2.0;
        let (tag_l, tag_w, _) = self.text_layout("加入詞庫", 11.5, false, 80.0)?;
        let (word_l, _, word_h) =
            self.text_layout(view.word, 16.0, true, (inner_w - tag_w - 8.0).max(80.0))?;
        let reading_text = if view.reading.is_empty() {
            view.reading_placeholder
        } else {
            view.reading
        };
        let (read_l, read_w, read_h) =
            self.text_layout(reading_text, 14.5, false, inner_w - 22.0)?;
        let box_h = (read_h.ceil() + 14.0).max(34.0);
        let detail = if view.detail.is_empty() {
            "空白分節 · Enter 加入 · Esc 取消"
        } else {
            view.detail
        };
        let (detail_l, _, detail_h) = self.text_layout(detail, 12.0, false, inner_w)?;
        let title_y = PAD;
        let box_y = title_y + word_h.ceil().max(22.0) + 10.0;
        let detail_y = box_y + box_h + 9.0;
        let btn_y = detail_y + detail_h.ceil() + 14.0;
        let panel_h = btn_y + BTN_H + PAD;
        let add_w = if view.add_label.chars().count() > 2 {
            BTN_W + 12.0
        } else {
            BTN_W
        };
        let (cancel_l, cw, ch) = self.text_layout("取消", 12.5, false, BTN_W)?;
        let (add_l, aw, ah) = self.text_layout(view.add_label, 12.5, true, add_w)?;
        let add_rect = (
            PANEL_WIDTH - PAD - add_w,
            btn_y,
            PANEL_WIDTH - PAD,
            btn_y + BTN_H,
        );
        let cancel_rect = (
            add_rect.0 - BTN_GAP - BTN_W,
            btn_y,
            add_rect.0 - BTN_GAP,
            btn_y + BTN_H,
        );
        Ok(Measured {
            tag_l,
            tag_w,
            word_l,
            read_l,
            read_w,
            read_h,
            detail_l,
            cancel_l,
            cw,
            ch,
            add_l,
            aw,
            ah,
            add_w,
            title_y,
            box_y,
            box_h,
            detail_y,
            btn_y,
            panel_h,
            add_rect,
            cancel_rect,
        })
    }

    /// Renders the popup at `scale` into the layered window and returns its pixel dimensions `(w, h)`.
    pub unsafe fn draw(&mut self, window: HWND, scale: f32, view: &View<'_>) -> Result<(i32, i32)> {
        let m = self.measure(view)?;
        self.layout = Layout {
            add: m.add_rect,
            cancel: m.cancel_rect,
        };
        let side = (SIDE_ROOM * scale).round();
        let top = (TOP_ROOM * scale).round();
        let w = (PANEL_WIDTH * scale).ceil() as i32 + 2 * side as i32;
        let h = ((m.panel_h + TOP_ROOM + BOTTOM_ROOM) * scale).ceil() as i32;
        if self
            .buffer
            .as_ref()
            .is_none_or(|b| (b.width, b.height) != (w, h))
        {
            self.buffer = Some(Buffer::new(w, h)?);
        }
        let buffer = self.buffer.as_mut().ok_or(E_UNEXPECTED)?;
        buffer.pixels_mut().fill(0);
        let mut canvas = Canvas::new(buffer.pixels_mut(), w as usize, w, h);
        let box_rect = (PAD, m.box_y, PANEL_WIDTH - PAD, m.box_y + m.box_h);
        paint_surfaces(
            &mut canvas,
            &self.palette,
            &mut self.backdrop,
            scale,
            (side, top),
            view,
            &m,
            box_rect,
        );
        paint_texts(
            &mut canvas,
            &self.text,
            &self.palette,
            scale,
            (side, top),
            view,
            &m,
            box_rect,
        )?;
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        UpdateLayeredWindow(
            window,
            None,
            None,
            Some(&SIZE { cx: w, cy: h }),
            Some(buffer.dc),
            Some(&POINT::default()),
            COLORREF(0),
            Some(&blend),
            ULW_ALPHA,
        )?;
        Ok((w, h))
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_surfaces(
    canvas: &mut Canvas<'_>,
    palette: &Palette,
    backdrop: &mut Backdrop,
    scale: f32,
    origin: (f32, f32),
    view: &View<'_>,
    m: &Measured,
    box_rect: (f32, f32, f32, f32),
) {
    let (side, top) = origin;
    let panel_shape = Shape {
        left: side,
        top,
        right: side + (PANEL_WIDTH * scale).ceil(),
        bottom: top + (m.panel_h * scale).round(),
        radius: RADIUS * scale,
    };
    Chrome {
        panel: panel_shape,
        scale,
        shadow: palette.shadow,
        background: palette.background,
        border: palette.border,
        edge: palette.edge,
    }
    .draw(canvas, backdrop);
    let clip = canvas.bounds();
    let shape_of = |r: (f32, f32, f32, f32), rad: f32| Shape {
        left: side + r.0 * scale,
        top: top + r.1 * scale,
        right: side + r.2 * scale,
        bottom: top + r.3 * scale,
        radius: rad * scale,
    };
    canvas.fill(
        clip,
        shape_of(box_rect, BOX_RADIUS),
        Ink::new(palette.divider),
    );
    if palette.mark.a == 0.0 {
        let inner = (
            box_rect.0 + 1.0,
            box_rect.1 + 1.0,
            box_rect.2 - 1.0,
            box_rect.3 - 1.0,
        );
        canvas.fill(
            clip,
            shape_of(inner, BOX_RADIUS - 1.0),
            Ink::new(palette.background),
        );
    }
    if !view.saving {
        let cx = if view.reading.is_empty() {
            PAD + 10.0
        } else {
            (PAD + 11.0 + m.read_w + 1.5).min(PANEL_WIDTH - PAD - 8.0)
        };
        canvas.fill(
            clip,
            shape_of((cx, m.box_y + 7.0, cx + 1.5, m.box_y + m.box_h - 7.0), 0.75),
            Ink::new(palette.accent),
        );
    }
    if view.pressed == Some(Hit::Cancel) || view.hover == Some(Hit::Cancel) {
        let mut bg = palette.divider;
        if view.pressed == Some(Hit::Cancel) {
            bg.a = (bg.a * 1.4).min(1.0);
        }
        canvas.fill(clip, shape_of(m.cancel_rect, BTN_RADIUS), Ink::new(bg));
    }
    let mut add_bg = palette.accent;
    if view.saving {
        add_bg.a *= 0.55;
    } else if view.pressed == Some(Hit::Add) {
        add_bg.r *= 0.86;
        add_bg.g *= 0.86;
        add_bg.b *= 0.86;
    } else if view.hover == Some(Hit::Add) {
        add_bg.r *= 0.93;
        add_bg.g *= 0.93;
        add_bg.b *= 0.93;
    }
    canvas.fill(clip, shape_of(m.add_rect, BTN_RADIUS), Ink::new(add_bg));
}

#[allow(clippy::too_many_arguments)]
fn paint_texts(
    canvas: &mut Canvas<'_>,
    text: &ComObject<Text>,
    palette: &Palette,
    scale: f32,
    origin: (f32, f32),
    view: &View<'_>,
    m: &Measured,
    box_rect: (f32, f32, f32, f32),
) -> Result<()> {
    let (side, top) = origin;
    let mut draw_text = |layout: &IDWriteTextLayout,
                         x: f32,
                         y: f32,
                         color: D2D1_COLOR_F,
                         area: (f32, f32, f32, f32)|
     -> Result<()> {
        let mut pen = Pen {
            clip: Rect::covering(
                side + area.0 * scale,
                top + area.1 * scale,
                side + area.2 * scale,
                top + area.3 * scale,
            ),
            color,
            effect: color,
            scale,
            origin,
            canvas,
        };
        Text::draw(text, layout, &mut pen, x, y)
    };
    draw_text(
        &m.word_l,
        PAD,
        m.title_y,
        palette.text,
        (PAD, m.title_y, PANEL_WIDTH - PAD - m.tag_w - 6.0, m.box_y),
    )?;
    draw_text(
        &m.tag_l,
        PANEL_WIDTH - PAD - m.tag_w,
        m.title_y + 3.0,
        palette.number,
        (PAD, m.title_y, PANEL_WIDTH - PAD, m.box_y),
    )?;
    let read_color = if view.reading.is_empty() {
        palette.number
    } else {
        palette.text
    };
    let read_x = if view.reading.is_empty() {
        PAD + 14.0
    } else {
        PAD + 10.0
    };
    draw_text(
        &m.read_l,
        read_x,
        m.box_y + (m.box_h - m.read_h) / 2.0,
        read_color,
        box_rect,
    )?;
    draw_text(
        &m.detail_l,
        PAD,
        m.detail_y,
        palette.number,
        (PAD, m.detail_y, PANEL_WIDTH - PAD, m.btn_y),
    )?;
    draw_text(
        &m.cancel_l,
        m.cancel_rect.0 + (BTN_W - m.cw) / 2.0,
        m.cancel_rect.1 + (BTN_H - m.ch) / 2.0,
        palette.text,
        m.cancel_rect,
    )?;
    draw_text(
        &m.add_l,
        m.add_rect.0 + (m.add_w - m.aw) / 2.0,
        m.add_rect.1 + (BTN_H - m.ah) / 2.0,
        palette.selected,
        m.add_rect,
    )
}
