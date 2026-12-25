//! The candidate window's software renderer.
//!
//! Everything is blended straight into the window's premultiplied BGRA bitmap: the panel, its outline and shadow are
//! signed distances to rounded rectangles, and text is DirectWrite glyph coverage blended with the contrast
//! enhancement and alpha correction Direct2D applies to grayscale text, so it looks the same as Direct2D drew it.
//! There is no render target, so a frame has no rasterizer setup and starts no worker threads.

use std::{cell::RefCell, collections::HashMap, hash::{Hash, Hasher}};
use windows::{
    core::*,
    Win32::{
        Foundation::{DWRITE_E_NOCOLOR, E_POINTER, RECT},
        Graphics::{
            Direct2D::{Common::*, *},
            DirectWrite::*,
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
        },
    },
};
use windows_numerics::{Matrix3x2, Vector2};


mod chrome;
mod color;
mod text;
pub(crate) use chrome::{Backdrop, Chrome};
pub(crate) use text::Text;
use color::ColorGlyphs;

/// A pixel rectangle, right and bottom exclusive.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    /// The pixels whose centres lie inside the rectangle.
    pub fn covering(left: f32, top: f32, right: f32, bottom: f32) -> Self {
        Self { left: left.round() as i32, top: top.round() as i32, right: right.round() as i32, bottom: bottom.round() as i32 }
    }
    /// The overlap, empty (right at left, bottom at top) when there is none.
    pub fn and(self, other: Self) -> Self {
        let (left, top) = (self.left.max(other.left), self.top.max(other.top));
        Self { left, top, right: self.right.min(other.right).max(left), bottom: self.bottom.min(other.bottom).max(top) }
    }
}

/// A rounded rectangle in pixels.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Shape {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub radius: f32,
}

/// Signed distance from a pixel centre to a rounded rectangle, split so a row computes its vertical part once.
#[derive(Clone, Copy)]
struct Distance {
    cx: f32,
    hx: f32,
    radius: f32,
}

impl Shape {
    fn half(&self) -> (f32, f32, f32) {
        let (hx, hy) = ((self.right - self.left) * 0.5, (self.bottom - self.top) * 0.5);
        // Direct2D clamps the radius to half the rectangle.
        (hx, hy, self.radius.min(hx).min(hy).max(0.0))
    }
    /// The horizontal part of the distance and the row's vertical term `qy` for pixel row centre `y`.
    fn row(&self, y: f32) -> (Distance, f32) {
        let (hx, hy, radius) = self.half();
        let qy = (y - (self.top + self.bottom) * 0.5).abs() - hy + radius;
        (Distance { cx: (self.left + self.right) * 0.5, hx, radius }, qy)
    }
}

impl Distance {
    #[inline(always)]
    fn at(&self, x: f32, qy: f32) -> f32 {
        let qx = (x - self.cx).abs() - self.hx + self.radius;
        let (ox, oy) = (qx.max(0.0), qy.max(0.0));
        (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - self.radius
    }
}

/// Area of a pixel inside a filled edge at signed distance `d`.
#[inline(always)]
fn fill(d: f32) -> f32 {
    (0.5 - d).clamp(0.0, 1.0)
}

/// Area of a pixel inside a stroke of `width` centred on the outline.
#[inline(always)]
fn stroke(d: f32, width: f32) -> f32 {
    ((d + 0.5).min(width * 0.5) - (d - 0.5).max(-width * 0.5)).clamp(0.0, 1.0)
}

/// A colour premultiplied and scaled to 0..255.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Ink([f32; 4]);

impl Ink {
    pub fn new(color: D2D1_COLOR_F) -> Self {
        let a = color.a.clamp(0.0, 1.0) * 255.0;
        Self([color.r * a, color.g * a, color.b * a, a])
    }
    fn packed(self) -> u32 {
        pack(self.0)
    }
}

/// Each channel of a packed pixel times `a / 255`, rounded.
#[inline(always)]
fn scale(c: u32, a: u32) -> u32 {
    let rb = (c & 0x00ff_00ff) * a + 0x0080_0080;
    let ag = ((c >> 8) & 0x00ff_00ff) * a + 0x0080_0080;
    (((rb + ((rb >> 8) & 0x00ff_00ff)) >> 8) & 0x00ff_00ff) | ((ag + ((ag >> 8) & 0x00ff_00ff)) & 0xff00_ff00)
}

/// Premultiplied `src` over `dst`.
#[inline(always)]
fn blend(dst: u32, src: u32) -> u32 {
    src + scale(dst, 255 - (src >> 24))
}

/// Each channel of the pixels in `a` toward those in `b` by the pixel's weight in 1/256, rounded down; two channels
/// to a 32-bit lane.
fn mix(out: &mut [u32], a: &[u32], b: &[u32], weights: impl Iterator<Item = u32>) {
    for (((o, a), b), f) in out.iter_mut().zip(a).zip(b).zip(weights) {
        let g = 256 - f;
        let rb = (((a & 0x00ff_00ff) * g + (b & 0x00ff_00ff) * f) >> 8) & 0x00ff_00ff;
        let ag = (((a >> 8) & 0x00ff_00ff) * g + ((b >> 8) & 0x00ff_00ff) * f) & 0xff00_ff00;
        *o = rb | ag;
    }
}

#[inline(always)]
fn byte(cover: f32) -> u32 {
    (cover * 255.0 + 0.5) as u32
}

#[inline(always)]
fn pack(c: [f32; 4]) -> u32 {
    let byte = |v: f32| (v + 0.5).clamp(0.0, 255.0) as u32;
    byte(c[3]) << 24 | byte(c[0]) << 16 | byte(c[1]) << 8 | byte(c[2])
}

#[inline(always)]
fn over(dst: [f32; 4], ink: Ink, cover: f32) -> [f32; 4] {
    let k = 1.0 - ink.0[3] * cover / 255.0;
    [ink.0[0] * cover + dst[0] * k, ink.0[1] * cover + dst[1] * k, ink.0[2] * cover + dst[2] * k, ink.0[3] * cover + dst[3] * k]
}

/// The window bitmap: premultiplied BGRA rows, `stride` pixels apart.
pub(crate) struct Canvas<'a> {
    pixels: &'a mut [u32],
    stride: usize,
    width: i32,
    height: i32,
}

impl<'a> Canvas<'a> {
    pub fn new(pixels: &'a mut [u32], stride: usize, width: i32, height: i32) -> Self {
        assert!(width >= 0 && height >= 0 && width as usize <= stride && pixels.len() >= stride * height as usize);
        Self { pixels, stride, width, height }
    }
    pub fn bounds(&self) -> Rect {
        Rect { left: 0, top: 0, right: self.width, bottom: self.height }
    }
    fn row(&mut self, y: i32) -> &mut [u32] {
        let start = y as usize * self.stride;
        &mut self.pixels[start..start + self.width as usize]
    }
    /// Blends `ink` over the rounded rectangle, anti-aliased, inside `clip`.
    pub fn fill(&mut self, clip: Rect, shape: Shape, ink: Ink) {
        let area = Rect {
            left: (shape.left - 0.5).floor() as i32,
            top: (shape.top - 0.5).floor() as i32,
            right: (shape.right + 0.5).ceil() as i32,
            bottom: (shape.bottom + 0.5).ceil() as i32,
        }
        .and(clip)
        .and(self.bounds());
        let source = ink.packed();
        let (hx, _, radius) = shape.half();
        let cx = (shape.left + shape.right) * 0.5;
        // Pixel centres between the corners' centres are as far from the outline as the row is from the top or bottom
        // edge, so each row covers them alike; only the corners need each pixel's distance.
        let inner = hx - radius;
        let (first, last) = if radius >= 0.5 {
            (((cx - inner - 0.5).ceil() as i32).max(area.left), ((cx + inner - 0.5).floor() as i32 + 1).min(area.right))
        } else {
            (area.right, area.right)
        };
        let last = last.max(first);
        for y in area.top..area.bottom {
            let (distance, qy) = shape.row(y as f32 + 0.5);
            let row = self.row(y);
            for x in (area.left..first).chain(last..area.right) {
                let cover = byte(fill(distance.at(x as f32 + 0.5, qy)));
                if cover > 0 {
                    row[x as usize] = blend(row[x as usize], scale(source, cover));
                }
            }
            let cover = if qy > 0.0 { byte(fill(qy - radius)) } else { 255 };
            let middle = &mut row[first as usize..last as usize];
            match (cover, source >> 24) {
                (0, _) => {}
                (255, 255) => middle.fill(source),
                _ => {
                    let source = scale(source, cover);
                    middle.iter_mut().for_each(|p| *p = blend(*p, source));
                }
            }
        }
    }
    /// Blends `ink` over an axis-aligned rectangle whose edges may fall between pixels.
    pub fn rectangle(&mut self, clip: Rect, left: f32, top: f32, right: f32, bottom: f32, ink: Ink) {
        let area = Rect { left: left.floor() as i32, top: top.floor() as i32, right: right.ceil() as i32, bottom: bottom.ceil() as i32 }
            .and(clip)
            .and(self.bounds());
        let source = ink.packed();
        let span = |a: f32, b: f32, i: i32| (b.min(i as f32 + 1.0) - a.max(i as f32)).clamp(0.0, 1.0);
        for y in area.top..area.bottom {
            let vertical = span(top, bottom, y);
            let row = self.row(y);
            for x in area.left..area.right {
                let cover = byte(vertical * span(left, right, x));
                if cover > 0 {
                    row[x as usize] = blend(row[x as usize], scale(source, cover));
                }
            }
        }
    }
    /// Covers the canvas with `source`, premultiplied rows `width` pixels long, shrunk by `scale` toward `anchor` and
    /// filtered bilinearly; where it does not reach is transparent.
    pub fn scaled(&mut self, source: &[u32], width: i32, height: i32, anchor: (f32, f32), scale: f32) {
        // Where a pixel's centre falls in the source: the pixel left of or above it and the weight of the next, in
        // 1/256. A position outside takes a transparent pixel.
        let place = |q: i32, anchor: f32| {
            let p = ((anchor + (q as f32 + 0.5 - anchor) / scale - 0.5) * 256.0).round() as i32;
            (p >> 8, (p & 255) as u32)
        };
        // Each row is first blended between its two source rows into `line`, padded with a transparent pixel on
        // either side, then across. Across, the columns fall into runs whose pixels step through `line` one at a
        // time: each run's columns and the pixel in `line` its first one starts from.
        let (mut weights, mut runs) = (Vec::with_capacity(self.width as usize), Vec::<(usize, usize, usize)>::new());
        for x in 0..self.width as usize {
            let (i, f) = match place(x as i32, anchor.0) {
                (sx, f) if (-1..width).contains(&sx) => ((sx + 1) as usize, f),
                _ => (0, 0),
            };
            weights.push(f);
            match runs.last_mut() {
                Some((first, end, start)) if *start + (x - *first) == i => *end = x + 1,
                _ => runs.push((x, x + 1, i)),
            }
        }
        let (mut line, blank) = (vec![0u32; width as usize + 2], vec![0u32; width as usize]);
        let row = |y: i32| (0..height).contains(&y).then(|| &source[(y * width) as usize..][..width as usize]);
        for y in 0..self.height {
            let (sy, fy) = place(y, anchor.1);
            let out = self.row(y);
            let (upper, lower) = (row(sy), row(sy + 1));
            if upper.is_none() && lower.is_none() {
                out.fill(0);
                continue;
            }
            let (upper, lower) = (upper.unwrap_or(&blank), lower.unwrap_or(&blank));
            mix(&mut line[1..=width as usize], upper, lower, std::iter::repeat(fy));
            for &(first, end, start) in &runs {
                let n = end - first;
                mix(&mut out[first..end], &line[start..][..n], &line[start + 1..][..n], weights[first..end].iter().copied());
            }
        }
    }
    /// Blends premultiplied pixels whose top-left is at `(left, top)`.
    pub fn sprite(&mut self, clip: Rect, left: i32, top: i32, width: i32, pixels: &[u32]) {
        let height = pixels.len() as i32 / width.max(1);
        let area = Rect { left, top, right: left + width, bottom: top + height }.and(clip).and(self.bounds());
        if area.left == area.right {
            return;
        }
        for y in area.top..area.bottom {
            let source = &pixels[((y - top) * width + area.left - left) as usize..];
            let row = &mut self.row(y)[area.left as usize..area.right as usize];
            for (pixel, s) in row.iter_mut().zip(source) {
                if s >> 24 != 0 {
                    *pixel = blend(*pixel, *s);
                }
            }
        }
    }
    /// Blends an 8-bit coverage mask whose top-left pixel is at `(left, top)`, each coverage value standing for the
    /// premultiplied pixel `colors` holds for it.
    fn mask(&mut self, clip: Rect, left: i32, top: i32, width: i32, coverage: &[u8], colors: &[u32; 256]) {
        let height = coverage.len() as i32 / width.max(1);
        let area = Rect { left, top, right: left + width, bottom: top + height }.and(clip).and(self.bounds());
        if area.left == area.right {
            return;
        }
        for y in area.top..area.bottom {
            let source = &coverage[((y - top) * width + area.left - left) as usize..];
            let row = &mut self.row(y)[area.left as usize..area.right as usize];
            for (pixel, c) in row.iter_mut().zip(source) {
                if *c != 0 {
                    *pixel = blend(*pixel, colors[*c as usize]);
                }
            }
        }
    }
}

/// Direct2D's alpha correction coefficients for a text gamma (DirectWrite's gamma-incorrect target ratios, one row per
/// 0.1 from 1.0 to 2.2), already normalized.
fn gamma_ratios(gamma: f32) -> [f32; 4] {
    const RATIOS: [[f32; 4]; 13] = [
        [0.0000, 0.0000, 0.0000, 0.0000],
        [0.0166, -0.0807, 0.2227, -0.0751],
        [0.0350, -0.1760, 0.4325, -0.1370],
        [0.0543, -0.2821, 0.6302, -0.1876],
        [0.0739, -0.3963, 0.8167, -0.2287],
        [0.0933, -0.5161, 0.9926, -0.2616],
        [0.1121, -0.6395, 1.1588, -0.2877],
        [0.1300, -0.7649, 1.3159, -0.3080],
        [0.1469, -0.8911, 1.4644, -0.3234],
        [0.1627, -1.0170, 1.6051, -0.3347],
        [0.1773, -1.1420, 1.7385, -0.3426],
        [0.1908, -1.2652, 1.8650, -0.3476],
        [0.2031, -1.3864, 1.9851, -0.3501],
    ];
    let row = RATIOS[((gamma.clamp(1.0, 2.2) - 1.0) / 0.1).round() as usize];
    let (norm13, norm24) = (65536.0 / (255.0 * 255.0), 256.0 / 255.0);
    [norm13 * row[0], norm24 * row[1], norm13 * row[2], norm24 * row[3]]
}

/// Coverage-to-alpha table for grayscale text in `color`, as Direct2D blends it.
pub(super) fn text_alpha(color: D2D1_COLOR_F, contrast: f32, gamma: [f32; 4]) -> [u8; 256] {
    let (r, g, b) = (color.r.clamp(0.0, 1.0), color.g.clamp(0.0, 1.0), color.b.clamp(0.0, 1.0));
    // Light text on a dark background gets less contrast enhancement.
    let k = contrast * (3.0 - 4.0 * (0.30 * r + 0.59 * g + 0.11 * b)).clamp(0.0, 1.0);
    let f = 0.25 * r + 0.5 * g + 0.25 * b;
    let mut table = [0; 256];
    for (coverage, alpha) in table.iter_mut().enumerate() {
        let a = coverage as f32 / 255.0;
        let a = a * (k + 1.0) / (a * k + 1.0);
        let a = a + a * (1.0 - a) * ((gamma[0] * f + gamma[1]) * a + (gamma[2] * f + gamma[3]));
        *alpha = byte(a.clamp(0.0, 1.0) * color.a.clamp(0.0, 1.0)) as u8;
    }
    table
}

/// `color` without its opacity, packed.
fn opaque(color: D2D1_COLOR_F) -> u32 {
    let channel = |v: f32| byte(v.clamp(0.0, 1.0));
    0xff00_0000 | channel(color.r) << 16 | channel(color.g) << 8 | channel(color.b)
}

/// Identifies a glyph run drawn at `scale` with its baseline origin at `fraction` inside a pixel, plus `extra`.
unsafe fn run_key(run: &DWRITE_GLYPH_RUN, mode: DWRITE_MEASURING_MODE, scale: f32, fraction: (f32, f32), extra: &[f32]) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    let count = run.glyphCount as usize;
    (run.fontFace.as_ref().map_or(0, |f| f.as_raw() as usize), run.fontEmSize.to_bits(), run.isSideways.0, run.bidiLevel, mode.0).hash(&mut hasher);
    std::slice::from_raw_parts(run.glyphIndices, count).hash(&mut hasher);
    if !run.glyphAdvances.is_null() {
        std::slice::from_raw_parts(run.glyphAdvances, count).iter().for_each(|a| a.to_bits().hash(&mut hasher));
    }
    if !run.glyphOffsets.is_null() {
        std::slice::from_raw_parts(run.glyphOffsets, count).iter().for_each(|o| (o.advanceOffset.to_bits(), o.ascenderOffset.to_bits()).hash(&mut hasher));
    }
    [scale, fraction.0, fraction.1].iter().chain(extra).for_each(|v| v.to_bits().hash(&mut hasher));
    hasher.finish()
}

/// Keeps at most `limit` results, starting over when full.
fn kept<'a, T>(map: &'a mut HashMap<u64, T>, key: u64, limit: usize, make: impl FnOnce() -> Result<T>) -> Result<&'a T> {
    if !map.contains_key(&key) {
        if map.len() >= limit {
            map.clear();
        }
        map.insert(key, make()?);
    }
    Ok(&map[&key])
}

/// What a text layout is drawn with: passed to DirectWrite as the drawing context.
pub(crate) struct Pen<'c, 'p> {
    pub canvas: &'c mut Canvas<'p>,
    pub color: D2D1_COLOR_F,
    /// The colour of text ranges that carry a drawing effect.
    pub effect: D2D1_COLOR_F,
    pub clip: Rect,
    /// Pixels per DIP and the pixel position of the layout space's origin.
    pub scale: f32,
    pub origin: (f32, f32),
}
