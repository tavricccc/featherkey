use super::*;

/// The panel's surface: its soft shadow, background, hairline outline and light top edge, all in pixels.
pub(in crate::candidate) struct Chrome {
    pub panel: Shape,
    /// Pixels per DIP.
    pub scale: f32,
    pub shadow: f32,
    pub background: D2D1_COLOR_F,
    pub border: D2D1_COLOR_F,
    pub edge: D2D1_COLOR_F,
}

#[derive(Clone, Copy)]
enum Paint {
    Fill,
    Stroke(f32),
}

/// A layer of the panel's surface over its shadow.
#[derive(Clone, Copy)]
struct Layer {
    shape: Shape,
    paint: Paint,
    ink: Ink,
    /// Rows from here down do not show the layer.
    below: f32,
}

/// One of the shadow's black rectangles.
#[derive(Clone, Copy)]
struct Shadow {
    shape: Shape,
    alpha: f32,
}

impl Chrome {
    fn shadows(&self) -> Vec<Shadow> {
        let (p, s) = (self.panel, self.scale);
        if self.shadow <= 0.0 {
            return Vec::new();
        }
        // Stacked, widening rounded rectangles under the panel, offset downward: each wider and fainter, so the edges
        // fade out like a blur, and a tight one along the outline.
        const LAYERS: usize = 12;
        let at = |l: f32, t: f32, r: f32, b: f32, radius: f32| Shape {
            left: p.left + l,
            top: p.top + t,
            right: p.right + r,
            bottom: p.bottom + b,
            radius,
        };
        (1..LAYERS)
            .map(|i| {
                let f = i as f32 / LAYERS as f32;
                let spread = 14.0 * f * s;
                Shadow {
                    shape: at(
                        -spread,
                        3.0 * s - spread * 0.7,
                        spread,
                        3.0 * s + spread,
                        p.radius + spread,
                    ),
                    alpha: self.shadow * 0.09 * (1.0 - f),
                }
            })
            .chain([Shadow {
                shape: at(-0.5 * s, 0.0, 0.5 * s, s, p.radius + 0.5 * s),
                alpha: self.shadow * 0.25,
            }])
            .collect()
    }

    fn surface(&self) -> Vec<Layer> {
        let (p, s, r) = (self.panel, self.scale, self.panel.radius);
        let inset = |by: f32| Shape {
            left: p.left + by,
            top: p.top + by,
            right: p.right - by,
            bottom: p.bottom - by,
            radius: r - by,
        };
        let mut layers = vec![
            Layer {
                shape: p,
                paint: Paint::Fill,
                ink: Ink::new(self.background),
                below: f32::INFINITY,
            },
            Layer {
                shape: inset(0.25 * s),
                paint: Paint::Stroke(0.5 * s),
                ink: Ink::new(self.border),
                below: f32::INFINITY,
            },
        ];
        if self.edge.a > 0.0 {
            // Light top edge: the upper part of an inset outline.
            layers.push(Layer {
                shape: inset(s),
                paint: Paint::Stroke(s),
                ink: Ink::new(self.edge),
                below: (p.top + ((p.bottom - p.top) / 2.0).min(r)).round(),
            });
        }
        layers
    }

    /// Pixels `x0..x0 + out.len()` of the row centred on `cy`. `light` is scratch space.
    fn span(
        shadows: &[Shadow],
        surface: &[(Layer, Distance, f32)],
        cy: f32,
        x0: i32,
        out: &mut [u32],
        light: &mut Vec<f32>,
    ) {
        let start = x0 as f32 + 0.5;
        // What the shadow lets through: each black layer multiplies it by (1 - alpha * coverage).
        light.clear();
        light.resize(out.len(), 1.0);
        for shadow in shadows {
            let (d, qy) = shadow.shape.row(cy);
            if qy - d.radius >= 0.5 {
                continue;
            }
            let (oy2, a) = (qy.max(0.0) * qy.max(0.0), shadow.alpha);
            for (i, light) in light.iter_mut().enumerate() {
                let qx = (start + i as f32 - d.cx).abs() - d.hx + d.radius;
                let ox = qx.max(0.0);
                let distance = (ox * ox + oy2).sqrt() + qx.max(qy).min(0.0) - d.radius;
                *light *= 1.0 - a * (0.5 - distance).clamp(0.0, 1.0);
            }
        }
        for (i, (pixel, light)) in out.iter_mut().zip(light.iter()).enumerate() {
            let x = start + i as f32;
            let mut c = [0.0, 0.0, 0.0, (1.0 - light) * 255.0];
            for (layer, d, qy) in surface {
                if cy >= layer.below {
                    continue;
                }
                let distance = d.at(x, *qy);
                let cover = match layer.paint {
                    Paint::Fill => fill(distance),
                    Paint::Stroke(w) => stroke(distance, w),
                };
                if cover > 0.0 {
                    c = over(c, layer.ink, cover);
                }
            }
            *pixel = pack(c);
        }
    }

    /// Writes every pixel of the canvas: the panel surface where it reaches, transparent elsewhere.
    ///
    /// A panel whose left and right sides mirror each other about a pixel boundary keeps its rows in `kept`: rows
    /// above the straight band depend only on the top edge and rows below it only on the bottom edge, so a later frame
    /// of another width or height copies them.
    pub fn draw(&self, canvas: &mut Canvas, kept: &mut Backdrop) {
        let (shadows, surface) = (self.shadows(), self.surface());
        let shapes: Vec<Shape> = shadows
            .iter()
            .map(|s| s.shape)
            .chain(surface.iter().map(|l| l.shape))
            .collect();
        let width = canvas.width;
        let low = |f: fn(&Shape) -> f32| shapes.iter().map(f).fold(f32::MAX, f32::min);
        let high = |f: fn(&Shape) -> f32| shapes.iter().map(f).fold(f32::MIN, f32::max);
        // Every pixel outside this is transparent.
        let reach = Rect {
            left: (low(|s| s.left) - 0.5).floor() as i32,
            top: (low(|s| s.top) - 0.5).floor() as i32,
            right: (high(|s| s.right) + 0.5).ceil() as i32,
            bottom: (high(|s| s.bottom) + 0.5).ceil() as i32,
        };
        // Between these columns every shape has a straight vertical edge, so a pixel there depends only on its row; the
        // rows of the band between these are all alike.
        let (inner_left, inner_right) =
            (high(|s| s.left + s.half().2), low(|s| s.right - s.half().2));
        let (straight_top, straight_bottom) =
            (high(|s| s.top + s.half().2), low(|s| s.bottom - s.half().2));
        let band = (
            (straight_top - 0.5).ceil() as i32,
            (straight_bottom - 0.5).floor() as i32,
        );
        let mut rows = Rows {
            shadows: &shadows,
            surface: &surface,
            rows: Vec::with_capacity(surface.len()),
            light: Vec::new(),
            cy: 0.0,
        };
        let left_end = inner_left.ceil() as i32 + 1;
        let axis = self.panel.left + self.panel.right;
        let mirrored = axis.fract() == 0.0
            && (0..=width).contains(&left_end)
            && 2 * left_end <= axis as i32
            && (reach.left >= 0 || width as f32 <= axis);
        if !mirrored {
            draw_asymmetric(
                canvas,
                &mut rows,
                reach,
                band,
                inner_left,
                inner_right,
                left_end,
            );
            return;
        }
        self.draw_mirrored(canvas, kept, &mut rows, &shapes, reach, (band, left_end));
    }
    fn draw_mirrored(
        &self,
        canvas: &mut Canvas,
        kept: &mut Backdrop,
        rows: &mut Rows,
        shapes: &[Shape],
        reach: Rect,
        (band, left_end): ((i32, i32), i32),
    ) {
        let surface = rows.surface;
        let axis = self.panel.left + self.panel.right;
        let (width, height) = (canvas.width, canvas.height);
        let p = self.panel;
        let mut look = vec![p.left, p.radius, self.scale, self.shadow];
        look.extend(shapes.iter().map(|s| s.half().2));
        look.extend(
            [self.background, self.border, self.edge]
                .iter()
                .flat_map(|c| [c.r, c.g, c.b, c.a]),
        );
        let key = |anchor: &[f32]| {
            look.iter()
                .chain(anchor)
                .map(|v| v.to_bits())
                .collect::<Vec<u32>>()
        };
        let below: Vec<f32> = surface.iter().map(|l| l.below - p.top).collect();
        let (top, bottom) = (p.top.floor() as i32, p.bottom.floor() as i32);
        let split = band.0 <= band.1;
        if split {
            let mut anchor = vec![p.top.fract()];
            anchor.extend(&below);
            kept.top
                .keep(rows, key(&anchor), reach.top..band.0 + 1, top, left_end);
            kept.bottom.keep(
                rows,
                key(&[p.bottom.fract()]),
                band.1 + 1..reach.bottom,
                bottom,
                left_end,
            );
        } else {
            let mut anchor = vec![p.top, p.bottom];
            anchor.extend(&below);
            kept.top
                .keep(rows, key(&anchor), reach.top..reach.bottom, 0, left_end);
        }
        let (axis, columns) = (axis as i32, left_end as usize);
        let right_start = ((axis - left_end) as usize).min(width as usize);
        let mirror_end = (axis as usize).min(width as usize);
        for y in 0..height {
            let (strip, index) = match () {
                _ if !split => (&kept.top, y),
                _ if y <= band.1 => (&kept.top, y.min(band.0) - top),
                _ => (&kept.bottom, y - bottom),
            };
            let row = canvas.row(y);
            let Some((left, middle)) = strip.row(index) else {
                row.fill(0);
                continue;
            };
            row[..columns].copy_from_slice(left);
            row[columns..right_start].fill(middle);
            // Column `x` mirrors column `axis - 1 - x`; past the axis are the mirror images of columns left of the
            // canvas, which the surface does not reach.
            for (pixel, value) in row[right_start..mirror_end]
                .iter_mut()
                .zip(left.iter().rev())
            {
                *pixel = *value;
            }
            row[mirror_end..].fill(0);
        }
    }
}

fn draw_asymmetric(
    canvas: &mut Canvas,
    rows: &mut Rows,
    reach: Rect,
    band: (i32, i32),
    inner_left: f32,
    inner_right: f32,
    left_end: i32,
) {
    let (width, height) = (canvas.width, canvas.height);
    let right_start = if inner_left < inner_right {
        (inner_right.floor() as i32 - 1).clamp(0, width)
    } else {
        width
    };
    let left_end = left_end.clamp(0, right_start);
    let mut first_straight: Option<usize> = None;
    for y in 0..height {
        if y < reach.top || y >= reach.bottom {
            canvas.row(y).fill(0);
            continue;
        }
        if (band.0..=band.1).contains(&y) {
            if let Some(from) = first_straight {
                canvas
                    .pixels
                    .copy_within(from..from + width as usize, y as usize * canvas.stride);
                continue;
            }
            first_straight = Some(y as usize * canvas.stride);
        }
        rows.at(y);
        let row = canvas.row(y);
        let (left, rest) = row.split_at_mut(left_end as usize);
        let (middle, right) = rest.split_at_mut((right_start - left_end) as usize);
        rows.span(0, left);
        if let Some(first) = middle.first_mut() {
            rows.span(left_end, std::slice::from_mut(first));
            let value = *first;
            middle.fill(value);
        }
        rows.span(right_start, right);
    }
}
/// The surface's layers measured along one row.
struct Rows<'a> {
    shadows: &'a [Shadow],
    surface: &'a [Layer],
    rows: Vec<(Layer, Distance, f32)>,
    light: Vec<f32>,
    cy: f32,
}

impl Rows<'_> {
    fn at(&mut self, y: i32) {
        self.cy = y as f32 + 0.5;
        let cy = self.cy;
        self.rows.clear();
        self.rows.extend(self.surface.iter().map(|l| {
            let (d, qy) = l.shape.row(cy);
            (*l, d, qy)
        }));
    }
    fn span(&mut self, x0: i32, out: &mut [u32]) {
        Chrome::span(self.shadows, &self.rows, self.cy, x0, out, &mut self.light);
    }
}

/// Rows of the panel surface: the columns left of its straight middle, and the middle's colour.
#[derive(Default)]
struct Strip {
    key: Vec<u32>,
    /// The first row, counted from the row the strip is anchored to.
    first: i32,
    columns: usize,
    left: Vec<u32>,
    middle: Vec<u32>,
}

impl Strip {
    /// Holds canvas rows `rows`, counted from row `anchor`, unless it already holds them for `key`.
    fn keep(
        &mut self,
        painter: &mut Rows,
        key: Vec<u32>,
        rows: std::ops::Range<i32>,
        anchor: i32,
        columns: i32,
    ) {
        let first = rows.start - anchor;
        if self.key == key
            && self.first == first
            && self.middle.len() == rows.len()
            && self.columns == columns as usize
        {
            return;
        }
        (self.key, self.first, self.columns) = (key, first, columns as usize);
        self.left.clear();
        self.middle.clear();
        for y in rows {
            painter.at(y);
            let start = self.left.len();
            self.left.resize(start + self.columns, 0);
            painter.span(0, &mut self.left[start..]);
            let mut middle = 0;
            painter.span(columns, std::slice::from_mut(&mut middle));
            self.middle.push(middle);
        }
    }
    /// Row `index` counted from the anchor row.
    fn row(&self, index: i32) -> Option<(&[u32], u32)> {
        let i = usize::try_from(index - self.first)
            .ok()
            .filter(|&i| i < self.middle.len())?;
        Some((
            &self.left[i * self.columns..][..self.columns],
            self.middle[i],
        ))
    }
}

/// The panel surface of earlier frames: the rows that follow its top edge and those that follow its bottom edge.
#[derive(Default)]
pub(in crate::candidate) struct Backdrop {
    top: Strip,
    bottom: Strip,
}
