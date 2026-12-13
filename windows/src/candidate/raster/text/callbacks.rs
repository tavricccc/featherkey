use super::super::color::GlyphPosition;
use super::*;
impl IDWritePixelSnapping_Impl for Text_Impl {
    fn IsPixelSnappingDisabled(&self, _: *const core::ffi::c_void) -> Result<BOOL> {
        Ok(false.into())
    }
    fn GetCurrentTransform(
        &self,
        context: *const core::ffi::c_void,
        transform: *mut DWRITE_MATRIX,
    ) -> Result<()> {
        // SAFETY: Draw passes our live Pen as the callback context.
        let pen = unsafe { &*(context as *const Pen) };
        // SAFETY: DirectWrite supplies writable storage for the output matrix.
        unsafe {
            *transform = DWRITE_MATRIX {
                m11: 1.0,
                m12: 0.0,
                m21: 0.0,
                m22: 1.0,
                dx: pen.origin.0 / pen.scale,
                dy: pen.origin.1 / pen.scale,
            };
        }
        Ok(())
    }
    fn GetPixelsPerDip(&self, context: *const core::ffi::c_void) -> Result<f32> {
        // SAFETY: The callback runs within Draw while its Pen is live.
        Ok(unsafe { &*(context as *const Pen) }.scale)
    }
}

impl IDWriteTextRenderer_Impl for Text_Impl {
    fn DrawGlyphRun(
        &self,
        context: *const core::ffi::c_void,
        x: f32,
        y: f32,
        mode: DWRITE_MEASURING_MODE,
        run: *const DWRITE_GLYPH_RUN,
        description: *const DWRITE_GLYPH_RUN_DESCRIPTION,
        effect: Ref<IUnknown>,
    ) -> Result<()> {
        // SAFETY: DirectWrite lends the glyph run and its description for this synchronous Pen callback.
        unsafe {
            let pen = &mut *(context as *mut Pen);
            let color = if effect.is_some() {
                pen.effect
            } else {
                pen.color
            };
            if !is_color_run(&*run) {
                return self.glyphs(pen, x, y, mode, &*run, color);
            }
            let transform = pen_transform(pen);
            let layers = match self.factory.TranslateColorGlyphRun(
                x,
                y,
                run,
                Some(description),
                mode,
                Some(&transform),
                0,
            ) {
                Ok(layers) => layers,
                Err(e) if e.code() == DWRITE_E_NOCOLOR => {
                    return self.glyphs(pen, x, y, mode, &*run, color)
                }
                Err(e) => return Err(e),
            };
            let mut slot = self.color.borrow_mut();
            if let Some(glyphs) = slot.get_or_insert_with(|| ColorGlyphs::new().ok().flatten()) {
                let (bx, by) = (pen.origin.0 + x * pen.scale, pen.origin.1 + y * pen.scale);
                let (key, sprite) = glyphs.sprite(
                    &*run,
                    description,
                    mode,
                    GlyphPosition {
                        origin: (x, y),
                        scale: pen.scale,
                        fraction: (bx - bx.floor(), by - by.floor()),
                    },
                    color,
                )?;
                let (px, py) = (bx.floor() as i32, by.floor() as i32);
                pen.canvas.sprite(
                    pen.clip,
                    px + sprite.left,
                    py + sprite.top,
                    sprite.width,
                    &sprite.pixels,
                );
                self.mark(|x, y| Mark::Sprite { sprite: key, x, y }, (px, py));
                return Ok(());
            }
            // Flat colour layers, each in its own colour (Direct2D ignores the text's opacity for them) or the text's.
            while layers.MoveNext()?.as_bool() {
                let layer = &*layers.GetCurrentRun()?;
                let ink = if layer.paletteIndex == 0xffff {
                    color
                } else {
                    let c = layer.runColor;
                    D2D1_COLOR_F {
                        r: c.r,
                        g: c.g,
                        b: c.b,
                        a: c.a,
                    }
                };
                self.glyphs(
                    pen,
                    layer.baselineOriginX,
                    layer.baselineOriginY,
                    mode,
                    &layer.glyphRun,
                    ink,
                )?;
            }
            Ok(())
        }
    }
    fn DrawUnderline(
        &self,
        context: *const core::ffi::c_void,
        x: f32,
        y: f32,
        underline: *const DWRITE_UNDERLINE,
        effect: Ref<IUnknown>,
    ) -> Result<()> {
        // SAFETY: Draw owns the Pen exclusively while DirectWrite lends the underline metrics.
        unsafe {
            let pen = &mut *(context as *mut Pen);
            let u = &*underline;
            let color = if effect.is_some() {
                pen.effect
            } else {
                pen.color
            };
            let (s, (ox, oy)) = (pen.scale, pen.origin);
            let top = y + u.offset;
            let (left, top, right, bottom) = (
                ox + x * s,
                oy + top * s,
                ox + (x + u.width) * s,
                oy + (top + u.thickness) * s,
            );
            pen.canvas
                .rectangle(pen.clip, left, top, right, bottom, Ink::new(color));
            self.mark(
                |x, y| {
                    let (x, y) = (x as f32, y as f32);
                    Mark::Line {
                        left: left + x,
                        top: top + y,
                        right: right + x,
                        bottom: bottom + y,
                        color,
                    }
                },
                (0, 0),
            );
            Ok(())
        }
    }
    fn DrawStrikethrough(
        &self,
        _: *const core::ffi::c_void,
        _: f32,
        _: f32,
        _: *const DWRITE_STRIKETHROUGH,
        _: Ref<IUnknown>,
    ) -> Result<()> {
        Ok(())
    }
    fn DrawInlineObject(
        &self,
        context: *const core::ffi::c_void,
        x: f32,
        y: f32,
        object: Ref<IDWriteInlineObject>,
        sideways: BOOL,
        right_to_left: BOOL,
        effect: Ref<IUnknown>,
    ) -> Result<()> {
        // The trimming ellipsis draws itself back through this renderer.
        let renderer = self.as_interface::<IDWriteTextRenderer>();
        // SAFETY: Forward the live Draw context and interface only for this inline callback.
        unsafe {
            object.ok()?.Draw(
                Some(context),
                &*renderer,
                x,
                y,
                sideways.as_bool(),
                right_to_left.as_bool(),
                effect.as_ref(),
            )
        }
    }
}

unsafe fn is_color_run(run: &DWRITE_GLYPH_RUN) -> bool {
    run.fontFace
        .as_ref()
        .and_then(|f| f.cast::<IDWriteFontFace2>().ok())
        .is_some_and(|f| f.IsColorFont().as_bool())
}
fn pen_transform(pen: &Pen) -> DWRITE_MATRIX {
    DWRITE_MATRIX {
        m11: pen.scale,
        m12: 0.0,
        m21: 0.0,
        m22: pen.scale,
        dx: pen.origin.0,
        dy: pen.origin.1,
    }
}
