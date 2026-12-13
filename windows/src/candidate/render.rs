use super::*;

impl Host {
    pub(super) unsafe fn display(&self) -> Result<()> {
        // The window follows the panel's glide: each frame sets its place with the new bitmap. Meanwhile it keeps the
        // larger of the two sizes, so a frame does not resize it; the panel's surface leaves the rest transparent.
        let (panel, (x, y)) = self.view();
        let (x, y, mut w, mut h) = self.frame(panel, x, y);
        if let Some((_, from, _)) = self
            .morph
            .filter(|m| progress(Some(m.0), MORPH_MS, GLIDE).is_some())
        {
            let (.., fw, fh) =
                self.frame((from.0.max(self.panel.0), from.1.max(self.panel.1)), 0, 0);
            (w, h) = (w.max(fw), h.max(fh));
        }
        let mut cached = self.buffer.borrow_mut();
        // The bitmap only grows, so a panel gliding to a new size draws into the one it has.
        if cached.as_ref().is_none_or(|b| b.width < w || b.height < h) {
            let (width, height) = cached
                .as_ref()
                .map_or((w, h), |b| (b.width.max(w), b.height.max(h)));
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
    pub(super) unsafe fn paint(
        &self,
        buffer: &mut Buffer,
        w: i32,
        h: i32,
        panel: (f32, f32),
    ) -> Result<()> {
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
        let anchor = (
            origin.0 + panel.0 / 2.0 * self.scale,
            origin.1
                + if self.above {
                    panel.1 * self.scale
                } else {
                    0.0
                },
        );
        Canvas::new(buffer.pixels_mut(), stride, w, h).scaled(
            &rest.pixels,
            w,
            h,
            anchor,
            OPEN_SCALE + (1.0 - OPEN_SCALE) * t,
        );
        Ok(())
    }
    /// Draws the panel at rest; while it glides the content keeps its resting layout, clipped to the panel.
    pub(super) unsafe fn draw(&self, canvas: &mut Canvas, panel: (f32, f32)) -> Result<()> {
        let (width, height) = panel;
        let frame = PanelSpace::new(self.scale);
        let (origin, s) = (frame.origin, frame.scale);
        let ratio = self.size as f32 / 16.0;
        let radius = 14.0 * ratio;
        let mut panel = frame.shape(0.0, 0.0, width, height, radius);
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
        let inside = frame.area(0.0, 0.0, width, height);
        self.draw_reading(canvas, &frame, inside, width)?;
        self.draw_items(canvas, &frame, inside)
    }

    unsafe fn draw_text(
        &self,
        canvas: &mut Canvas,
        frame: &PanelSpace,
        layout: &IDWriteTextLayout,
        (x, y): (f32, f32),
        color: D2D1_COLOR_F,
        clip: Rect,
    ) -> Result<()> {
        // Each layout is clipped to its own box, as Direct2D's clip option does.
        let bounds = frame.area(x, y, x + layout.GetMaxWidth(), y + layout.GetMaxHeight());
        let mut pen = Pen {
            canvas,
            color,
            effect: self.palette.hint,
            clip: clip.and(bounds),
            scale: frame.scale,
            origin: frame.origin,
        };
        Text::draw(&self.text, layout, &mut pen, x, y)
    }

    unsafe fn draw_reading(
        &self,
        canvas: &mut Canvas,
        frame: &PanelSpace,
        inside: Rect,
        width: f32,
    ) -> Result<()> {
        let ratio = self.size as f32 / 16.0;
        let (origin, s) = (frame.origin, frame.scale);
        if let Some(reading) = &self.reading {
            let (left, row) = (READING_SIDE * ratio, READING_TOP * ratio);
            let root_mark = match self.root_selected {
                Some(RootFocus::Match(selected)) => self
                    .root_hits
                    .iter()
                    .find(|&&(index, _, _)| index == selected)
                    .map(|&(_, a, b)| (a, b)),
                _ => None,
            };
            // The accent pill follows the focused root result or the active reading.
            if let Some((a, b)) = root_mark.or(self.reading_mark).filter(|&(a, b)| b > a) {
                let pill = frame.shape(
                    left + a - 3.0 * ratio,
                    row + ratio,
                    left + b + 3.0 * ratio,
                    row + self.reading_height - ratio,
                    6.0 * ratio,
                );
                canvas.fill(inside, pill, Ink::new(self.palette.mark));
            }
            self.draw_text(
                canvas,
                frame,
                reading,
                (left, row + self.reading_height / 2.0 - self.reading_middle),
                self.palette.label,
                inside,
            )?;
            if !self.items.is_empty() {
                // A one-pixel line, as thin at every scale.
                let y = origin.1 + (self.top() - 1.5 * ratio) * s;
                canvas.rectangle(
                    inside,
                    origin.0 + 12.0 * ratio * s,
                    y - 0.5,
                    origin.0 + (width - 12.0 * ratio) * s,
                    y + 0.5,
                    Ink::new(self.palette.divider),
                );
            }
        }
        Ok(())
    }

    unsafe fn draw_items(
        &self,
        canvas: &mut Canvas,
        frame: &PanelSpace,
        inside: Rect,
    ) -> Result<()> {
        let ratio = self.size as f32 / 16.0;
        // Item corners, concentric with the panel.
        let corner = (self.row * 0.36).min(9.0 * ratio);
        if let Some((x, y, w)) = self.highlight() {
            canvas.fill(
                inside,
                frame.shape(x, y, x + w, y + self.row, corner),
                Ink::new(self.palette.accent),
            );
        }
        for i in self.start..self.end {
            if !self.visible_index(i) {
                continue;
            }
            let item = &self.items[i];
            let selected = self.state.selected == Some(i);
            let (x, y, _) = self.slot(i);
            let cell = inside.and(frame.area(x, y, x + item.width, y + self.row));
            let number = if selected {
                D2D1_COLOR_F {
                    a: self.palette.selected.a * 0.8,
                    ..self.palette.selected
                }
            } else {
                self.palette.number
            };
            let label = x + 4.0 * ratio + (item.tag - 6.0 * ratio - item.label_width).max(0.0);
            self.draw_text(
                canvas,
                frame,
                &item.label,
                (label, y + self.row / 2.0 - item.label_middle),
                number,
                cell,
            )?;
            let mut ink = if selected {
                self.palette.selected
            } else {
                self.palette.text
            };
            if self.state.prediction_pending {
                ink.a *= 0.6;
            }
            self.draw_text(
                canvas,
                frame,
                &item.word,
                (
                    x + 4.0 * ratio + item.tag,
                    y + self.row / 2.0 - item.word_middle,
                ),
                ink,
                cell,
            )?;
            if let Some(hint) = &item.hint {
                let word_width = item
                    .word_width
                    .min((item.width - item.tag - item.hint_width - 11.0 * ratio).max(1.0));
                self.draw_text(
                    canvas,
                    frame,
                    hint,
                    (
                        x + 4.0 * ratio + item.tag + word_width + 6.0 * ratio,
                        y + self.row / 2.0 - item.hint_middle,
                    ),
                    self.palette.hint,
                    cell,
                )?;
            }
        }
        Ok(())
    }
}

struct PanelSpace {
    origin: (f32, f32),
    scale: f32,
}
impl PanelSpace {
    fn new(s: f32) -> Self {
        // Pixels per DIP, and the panel's top-left on whole pixels, so centred in the window its right side mirrors
        // its left.
        let origin = ((SIDE * s).round(), (TOP * s).round());

        Self { origin, scale: s }
    }
    fn shape(&self, l: f32, t: f32, r: f32, b: f32, radius: f32) -> Shape {
        let (origin, s) = (self.origin, self.scale);
        Shape {
            left: origin.0 + l * s,
            top: origin.1 + t * s,
            right: origin.0 + r * s,
            bottom: origin.1 + b * s,
            radius: radius * s,
        }
    }
    fn area(&self, l: f32, t: f32, r: f32, b: f32) -> Rect {
        let (origin, s) = (self.origin, self.scale);
        Rect::covering(
            origin.0 + l * s,
            origin.1 + t * s,
            origin.0 + r * s,
            origin.1 + b * s,
        )
    }
}
