//! Draws the panel with the candidate window's renderer, so both look alike.
use super::{
    fonts::{regional, Fonts, Piece, Style},
    layout::{self, Area},
    model::{Hit, Model, COLUMNS, ROWS},
    pictures::{Kept, Picture, Pictures, SQUARE},
};
use crate::candidate::{
    raster::{Backdrop, Canvas, Chrome, Ink, Pen, Rect, Shape, Text},
    Palette,
};
use shanjie_shell::panel::Side;
use std::cell::RefCell;
use windows::{
    core::{ComObject, Result},
    Win32::Graphics::Direct2D::Common::D2D1_COLOR_F,
};

/// Room around the panel for its shadow, in DIPs.
pub(super) const SIDE_ROOM: f32 = 16.0;
pub(super) const TOP_ROOM: f32 = 12.0;
pub(super) const BOTTOM_ROOM: f32 = 22.0;
const RADIUS: f32 = 14.0;
const ITEM_RADIUS: f32 = 9.0;
const EMOJI_TABS: [&str; 10] = ["🕘", "😀", "👋", "🐶", "🍔", "🚗", "⚽", "💡", "💟", "🏁"];
const SYMBOL_TABS: [&str; 13] = [
    "🕘", "，", "「", "→", "±", "＄", "℃", "①", "★", "┼", "α", "ㄅ", "Ａ",
];

pub(super) struct Painter {
    pub fonts: std::rc::Rc<Fonts>,
    text: ComObject<Text>,
    pub palette: Palette,
    pub pictures: Pictures,
    backdrop: RefCell<Backdrop>,
}

/// One frame: where it is drawn, at which scale.
struct Frame<'c, 'p> {
    canvas: &'c mut Canvas<'p>,
    origin: (f32, f32),
    scale: f32,
}

impl Frame<'_, '_> {
    fn shape(&self, (left, top, right, bottom): Area, radius: f32) -> Shape {
        let ((x, y), s) = (self.origin, self.scale);
        Shape {
            left: x + left * s,
            top: y + top * s,
            right: x + right * s,
            bottom: y + bottom * s,
            radius: radius * s,
        }
    }
    fn pixels(&self, area: Area) -> Rect {
        let shape = self.shape(area, 0.0);
        Rect::covering(shape.left, shape.top, shape.right, shape.bottom)
    }
    fn fill(&mut self, area: Area, radius: f32, color: D2D1_COLOR_F) {
        let shape = self.shape(area, radius);
        let clip = self.canvas.bounds();
        self.canvas.fill(clip, shape, Ink::new(color));
    }
}

fn inset((left, top, right, bottom): Area, by: f32) -> Area {
    (left + by, top + by, right - by, bottom - by)
}

/// What the mouse and the animation add to the model.
pub(super) struct Look {
    pub scale: f32,
    /// Where the highlight is drawn: a cell's left and top.
    pub highlight: Option<(f32, f32)>,
    pub hover: Option<Hit>,
}

impl Painter {
    pub fn new(fonts: std::rc::Rc<Fonts>, palette: Palette, kept: Kept) -> Result<Self> {
        Ok(Self {
            text: Text::new(&fonts.factory)?,
            fonts,
            palette,
            pictures: Pictures::new(kept),
            backdrop: Default::default(),
        })
    }

    pub fn draw(&self, canvas: &mut Canvas, model: &Model, look: &Look) -> Result<()> {
        let scale = look.scale;
        let mut frame = Frame {
            canvas,
            origin: ((SIDE_ROOM * scale).round(), (TOP_ROOM * scale).round()),
            scale,
        };
        let mut panel = frame.shape((0.0, 0.0, layout::WIDTH, layout::HEIGHT), RADIUS);
        (panel.right, panel.bottom) = (panel.right.ceil(), panel.bottom.round());
        Chrome {
            panel,
            scale,
            shadow: self.palette.shadow,
            background: self.palette.background,
            border: self.palette.border,
            edge: self.palette.edge,
        }
        .draw(frame.canvas, &mut self.backdrop.borrow_mut());
        self.search(&mut frame, model)?;
        self.sides(&mut frame, model, look)?;
        self.tabs(&mut frame, model, look)?;
        self.grid(&mut frame, model, look)?;
        self.status(&mut frame, model, look)
    }

    /// The tint behind the chosen item, and the colour of text on it. High contrast has no tints.
    fn chosen(&self) -> (D2D1_COLOR_F, D2D1_COLOR_F) {
        if self.palette.mark.a > 0.0 {
            (self.palette.mark, self.palette.text)
        } else {
            (self.palette.accent, self.palette.selected)
        }
    }

    fn put(
        &self,
        frame: &mut Frame,
        piece: &Piece,
        (x, middle): (f32, f32),
        color: D2D1_COLOR_F,
        clip: Area,
    ) -> Result<()> {
        let clip = frame.pixels(clip);
        let mut pen = Pen {
            clip,
            color,
            effect: color,
            scale: frame.scale,
            origin: frame.origin,
            canvas: frame.canvas,
        };
        Text::draw(
            &self.text,
            &piece.layout,
            &mut pen,
            x,
            middle - piece.middle,
        )
    }

    fn centered(
        &self,
        frame: &mut Frame,
        piece: &Piece,
        area: Area,
        color: D2D1_COLOR_F,
    ) -> Result<()> {
        let (left, top, right, bottom) = area;
        let x = (left + right - piece.width) / 2.0;
        self.put(frame, piece, (x, (top + bottom) / 2.0), color, area)
    }

    /// Draws an entry or a tab's icon in the middle of `area`.
    fn icon(
        &self,
        frame: &mut Frame,
        style: Style,
        text: &'static str,
        area: Area,
        ink: D2D1_COLOR_F,
    ) -> Result<()> {
        // Windows spells a country flag with letters, which are drawn at once like any text.
        if !style.emoji() || text.chars().any(regional) {
            return self.centered(frame, &self.fonts.piece(style, text)?, area, ink);
        }
        let (left, top, right, bottom) = area;
        let (x, y) = ((left + right - SQUARE) / 2.0, (top + bottom - SQUARE) / 2.0);
        let at = frame.pixels((x, y, x + SQUARE, y + SQUARE));
        let picture = Picture::new(text, style, frame.scale, self.palette.text);
        let clip = frame.canvas.bounds();
        self.pictures.show(picture, |pixels| {
            frame
                .canvas
                .sprite(clip, at.left, at.top, picture.side(), pixels)
        });
        Ok(())
    }

    fn search(&self, frame: &mut Frame, model: &Model) -> Result<()> {
        let area = layout::SEARCH;
        frame.fill(area, ITEM_RADIUS, self.palette.divider);
        if self.palette.mark.a == 0.0 {
            // High contrast: the divider is the text colour, so leave only an outline of it.
            frame.fill(inset(area, 1.0), ITEM_RADIUS - 1.0, self.palette.background);
        }
        let (left, top, right, bottom) = inset(area, 6.0);
        let (left, right, middle) = (left + 4.0, right - 4.0, (top + bottom) / 2.0);
        let (text, color) = if model.query.is_empty() {
            ("打注音或英文搜尋", self.palette.number)
        } else {
            (model.label.as_str(), self.palette.text)
        };
        let piece = self.fonts.piece(Style::Text, text)?;
        let typed = if model.query.is_empty() {
            0.0
        } else {
            piece.width
        };
        // The end of a long search stays in view.
        let x = left - (typed + 3.0 - (right - left)).max(0.0);
        if model.armed {
            let caret = x + typed + 1.0;
            frame.fill((caret, top, caret + 1.5, bottom), 0.75, self.palette.accent);
        }
        let indent = if model.query.is_empty() { 5.0 } else { 0.0 };
        self.put(
            frame,
            &piece,
            (x + indent, middle),
            color,
            (left, top, right, bottom),
        )
    }

    fn tint(&self, frame: &mut Frame, area: Area, chosen: bool, hovered: bool) -> D2D1_COLOR_F {
        let (mark, ink) = self.chosen();
        if chosen {
            frame.fill(area, ITEM_RADIUS, mark);
            return ink;
        }
        if hovered && self.palette.mark.a > 0.0 {
            frame.fill(area, ITEM_RADIUS, self.palette.divider);
        }
        self.palette.label
    }

    fn sides(&self, frame: &mut Frame, model: &Model, look: &Look) -> Result<()> {
        for (side, name) in [(Side::Emoji, "表情"), (Side::Symbols, "符號")] {
            let area = layout::side(side);
            let hovered = look.hover == Some(Hit::Side(side));
            let ink = self.tint(frame, area, side == model.side, hovered);
            self.centered(frame, &self.fonts.piece(Style::Text, name)?, area, ink)?;
        }
        Ok(())
    }

    fn tabs(&self, frame: &mut Frame, model: &Model, look: &Look) -> Result<()> {
        let icons: &[&'static str] = match model.side {
            Side::Emoji => &EMOJI_TABS,
            Side::Symbols => &SYMBOL_TABS,
        };
        for (page, icon) in icons.iter().enumerate() {
            let area = layout::tab(page, icons.len());
            let chosen = page == model.page && model.query.is_empty();
            let ink = self.tint(frame, area, chosen, look.hover == Some(Hit::Page(page)));
            let emoji = page == 0 || model.side == Side::Emoji;
            let style = if emoji { Style::TabEmoji } else { Style::Text };
            self.icon(frame, style, icon, area, ink)?;
        }
        Ok(())
    }

    fn grid(&self, frame: &mut Frame, model: &Model, look: &Look) -> Result<()> {
        if model.shown.is_empty() {
            let text = if model.query.is_empty() {
                "用過的會出現在這裡"
            } else {
                "找不到符合的結果"
            };
            let piece = self.fonts.piece(Style::Text, text)?;
            return self.centered(frame, &piece, layout::GRID, self.palette.label);
        }
        let (mark, on_mark) = self.chosen();
        if let Some((left, top)) = look.highlight {
            let area = (left, top, left + layout::CELL, top + layout::CELL);
            frame.fill(inset(area, 1.0), ITEM_RADIUS, mark);
        }
        let first = model.top * COLUMNS;
        for (place, entry) in model
            .shown
            .iter()
            .skip(first)
            .take(COLUMNS * ROWS)
            .enumerate()
        {
            let style = match entry.side {
                Side::Emoji => Style::Emoji,
                Side::Symbols => Style::Symbol,
            };
            let ink = if first + place == model.selected {
                on_mark
            } else {
                self.palette.text
            };
            self.icon(frame, style, entry.text, layout::cell(place), ink)?;
        }
        if let Some(mark) = layout::scroll_mark(model.top, model.rows()) {
            frame.fill(mark, 1.5, self.palette.number);
        }
        Ok(())
    }

    /// The name of the tab under the mouse, or of the chosen entry with a symbol's code point.
    fn status(&self, frame: &mut Frame, model: &Model, look: &Look) -> Result<()> {
        let (left, top, right, bottom) = layout::STATUS;
        let middle = (top + bottom) / 2.0;
        let page = match look.hover {
            Some(Hit::Page(0)) => Some("最近使用"),
            Some(Hit::Page(page)) => model.side.page_names().get(page - 1).copied(),
            _ => None,
        };
        let entry = model.chosen().filter(|_| page.is_none());
        let Some(name) = page.or(entry.map(|e| e.name)) else {
            return Ok(());
        };
        let piece = self.fonts.piece(Style::Status, name)?;
        self.put(
            frame,
            &piece,
            (left, middle),
            self.palette.label,
            layout::STATUS,
        )?;
        let symbol = entry.filter(|e| e.side == Side::Symbols);
        if let Some(symbol) = symbol.and_then(|e| e.text.chars().next()) {
            let code = shanjie_shell::symbols::code_point(symbol);
            let piece = self.fonts.piece(Style::Status, &code)?;
            let x = right - piece.width;
            self.put(
                frame,
                &piece,
                (x, middle),
                self.palette.number,
                layout::STATUS,
            )?;
        }
        Ok(())
    }
}
