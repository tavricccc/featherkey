//! The panel's text: measured layouts kept by text, and which emoji this computer can show.
use shanjie_shell::panel::{EntryRef, Side};
use std::{cell::RefCell, collections::HashMap};
use windows::{
    core::{w, Result, BOOL, HSTRING, PCWSTR},
    Win32::Graphics::DirectWrite::*,
};

const EMOJI_FONT: PCWSTR = w!("Segoe UI Emoji");
/// Layouts kept before starting over; more than any page shows at once.
const KEPT: usize = 600;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Style {
    Emoji,
    Symbol,
    TabEmoji,
    Text,
    Status,
}

impl Style {
    fn size(self) -> f32 {
        match self {
            Style::Emoji => 21.0,
            Style::Symbol => 18.0,
            Style::TabEmoji => 15.0,
            Style::Text => 14.0,
            Style::Status => 12.0,
        }
    }
    pub fn emoji(self) -> bool {
        matches!(self, Style::Emoji | Style::TabEmoji)
    }
}

#[derive(Clone)]
pub(super) struct Piece {
    pub layout: IDWriteTextLayout,
    pub width: f32,
    /// From the layout's top to the middle of its glyphs.
    pub middle: f32,
}

pub(super) fn regional(c: char) -> bool {
    ('\u{1f1e6}'..='\u{1f1ff}').contains(&c)
}

pub(super) struct Fonts {
    pub factory: IDWriteFactory,
    emoji: Option<IDWriteFont>,
    pieces: RefCell<HashMap<(Style, String), Piece>>,
    drawable: RefCell<HashMap<&'static str, bool>>,
}

impl Fonts {
    pub fn new() -> Result<Self> {
        // SAFETY: Creates and queries DirectWrite's shared factory; out-parameters are live locals.
        unsafe {
            let factory: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let mut fonts = None;
            factory.GetSystemFontCollection(&mut fonts, false)?;
            let emoji = fonts.and_then(|fonts| {
                let (mut index, mut exists) = (0, BOOL(0));
                fonts
                    .FindFamilyName(EMOJI_FONT, &mut index, &mut exists)
                    .ok()?;
                exists
                    .as_bool()
                    .then(|| fonts.GetFontFamily(index).and_then(|f| f.GetFont(0)).ok())?
            });
            Ok(Self {
                factory,
                emoji,
                pieces: Default::default(),
                drawable: Default::default(),
            })
        }
    }

    pub fn piece(&self, style: Style, text: &str) -> Result<Piece> {
        let key = (style, text.to_owned());
        if let Some(piece) = self.pieces.borrow().get(&key) {
            return Ok(piece.clone());
        }
        let piece = self.measure(style, text)?;
        let mut pieces = self.pieces.borrow_mut();
        if pieces.len() >= KEPT {
            pieces.clear();
        }
        pieces.insert(key, piece.clone());
        Ok(piece)
    }

    fn measure(&self, style: Style, text: &str) -> Result<Piece> {
        let family = if style.emoji() {
            // SAFETY: The constant is a NUL-terminated string.
            HSTRING::from(unsafe { EMOJI_FONT.to_string() }.unwrap_or_default())
        } else {
            crate::font::family()
        };
        let units: Vec<u16> = text.encode_utf16().collect();
        // SAFETY: Strings outlive the calls and the metrics are written to live locals.
        unsafe {
            let format = self.factory.CreateTextFormat(
                &family,
                None,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                style.size(),
                w!("zh-TW"),
            )?;
            format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            let layout = self
                .factory
                .CreateTextLayout(&units, &format, 1000.0, 100.0)?;
            let mut metrics = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut metrics)?;
            // Windows spells a country flag with letters, which line up like text.
            let middle = if style.emoji() && !text.chars().any(regional) {
                let ink = layout.GetOverhangMetrics()?;
                (100.0 + ink.bottom - ink.top) / 2.0
            } else {
                crate::candidate::middle(&layout, style.size())
            };
            Ok(Piece {
                layout,
                width: metrics.widthIncludingTrailingWhitespace,
                middle,
            })
        }
    }

    /// Whether the installed emoji font draws `entry` as one picture. Windows has no country flags and shows their
    /// letters instead; those stay, since other systems show the flag.
    pub fn drawable(&self, entry: EntryRef) -> bool {
        if entry.side == Side::Symbols {
            return true;
        }
        if let Some(&known) = self.drawable.borrow().get(entry.text) {
            return known;
        }
        let drawable = self.one_picture(entry.text);
        self.drawable.borrow_mut().insert(entry.text, drawable);
        drawable
    }

    fn one_picture(&self, text: &str) -> bool {
        let Some(font) = &self.emoji else {
            return true;
        };
        let joins = |c: char| matches!(c, '\u{200d}' | '\u{fe0f}' | '\u{20e3}') || c >= '\u{e0000}';
        if text.chars().any(regional) {
            return true;
        }
        // SAFETY: Read-only query on an owned font.
        let has = |c: char| unsafe { font.HasCharacter(c as u32) }.is_ok_and(|has| has.as_bool());
        if !text.chars().filter(|&c| !joins(c)).all(has) {
            return false;
        }
        // An unknown joined sequence falls apart into several pictures side by side.
        !text.contains('\u{200d}')
            || self
                .piece(Style::Emoji, text)
                .is_ok_and(|p| p.width < Style::Emoji.size() * 1.9)
    }
}
