use super::*;

pub(super) struct GlyphPosition {
    pub(super) origin: (f32, f32),
    pub(super) scale: f32,
    pub(super) fraction: (f32, f32),
}

/// A colour glyph run drawn by Direct2D, relative to the pixel its baseline origin falls in, and its font face.
pub(super) struct Sprite {
    pub(super) left: i32,
    pub(super) top: i32,
    pub(super) width: i32,
    pub(super) pixels: Vec<u32>,
    _face: Option<IDWriteFontFace>,
}

/// Colour glyphs (emoji) drawn by Direct2D, which knows every colour font format (COLR v1 gradients, SVG, bitmaps),
/// into a small bitmap. Each result is kept, so the same emoji in later frames is a copy.
pub(super) struct ColorGlyphs {
    target: ID2D1DCRenderTarget,
    context: ID2D1DeviceContext7,
    brush: ID2D1SolidColorBrush,
    bitmap: crate::candidate::Buffer,
    pub(super) sprites: HashMap<u64, Sprite>,
}

impl ColorGlyphs {
    /// `None` before Windows 11, whose emoji font has only the flat colour layers DirectWrite can split up itself.
    pub(super) unsafe fn new() -> Result<Option<Self>> {
        let factory: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
        let target = factory.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            ..Default::default()
        })?;
        let Ok(context) = target.cast::<ID2D1DeviceContext7>() else {
            return Ok(None);
        };
        context.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        let brush = target.CreateSolidColorBrush(&D2D1_COLOR_F::default(), None)?;
        Ok(Some(Self {
            target,
            context,
            brush,
            bitmap: crate::candidate::Buffer::new(64, 64)?,
            sprites: HashMap::new(),
        }))
    }

    /// The run with its baseline origin at `(fx, fy)` inside pixel (0, 0).
    pub(super) unsafe fn sprite(
        &mut self,
        run: &DWRITE_GLYPH_RUN,
        description: *const DWRITE_GLYPH_RUN_DESCRIPTION,
        mode: DWRITE_MEASURING_MODE,
        position: GlyphPosition,
        color: D2D1_COLOR_F,
    ) -> Result<(u64, &Sprite)> {
        let key = run_key(
            run,
            mode,
            position.scale,
            position.fraction,
            &[color.r, color.g, color.b, color.a],
        );
        let mut sprites = std::mem::take(&mut self.sprites);
        let made = kept(&mut sprites, key, 128, || {
            self.draw(run, description, mode, position, color)
        })
        .map(|_| ());
        self.sprites = sprites;
        made?;
        Ok((key, &self.sprites[&key]))
    }

    unsafe fn draw(
        &mut self,
        run: &DWRITE_GLYPH_RUN,
        description: *const DWRITE_GLYPH_RUN_DESCRIPTION,
        mode: DWRITE_MEASURING_MODE,
        GlyphPosition {
            origin: (x, y),
            scale,
            fraction: (fx, fy),
        }: GlyphPosition,
        color: D2D1_COLOR_F,
    ) -> Result<Sprite> {
        let place = |dx: f32, dy: f32| Matrix3x2 {
            M11: scale,
            M12: 0.0,
            M21: 0.0,
            M22: scale,
            M31: fx - x * scale + dx,
            M32: fy - y * scale + dy,
        };
        let bind = |bitmap: &crate::candidate::Buffer| {
            self.target.BindDC(
                bitmap.dc,
                &RECT {
                    left: 0,
                    top: 0,
                    right: bitmap.width,
                    bottom: bitmap.height,
                },
            )
        };
        bind(&self.bitmap)?;
        self.context.SetDpi(96.0, 96.0);
        self.context.SetTransform(&place(0.0, 0.0));
        let bounds = self
            .context
            .GetGlyphRunWorldBounds(Vector2 { X: x, Y: y }, run, mode)?;
        let (left, top) = (
            bounds.left.floor() as i32 - 1,
            bounds.top.floor() as i32 - 1,
        );
        let (width, height) = (
            bounds.right.ceil() as i32 + 1 - left,
            bounds.bottom.ceil() as i32 + 1 - top,
        );
        if width <= 0 || height <= 0 {
            return Ok(Sprite {
                left: 0,
                top: 0,
                width: 0,
                pixels: Vec::new(),
                _face: None,
            });
        }
        if width > self.bitmap.width || height > self.bitmap.height {
            self.bitmap = crate::candidate::Buffer::new(
                width.max(self.bitmap.width),
                height.max(self.bitmap.height),
            )?;
            bind(&self.bitmap)?;
        }
        self.context.SetTransform(&place(-left as f32, -top as f32));
        self.brush.SetColor(&color);
        self.context.BeginDraw();
        self.context.Clear(Some(&D2D1_COLOR_F::default()));
        self.context.DrawGlyphRunWithColorSupport(
            Vector2 { X: x, Y: y },
            run,
            Some(description),
            &self.brush,
            None,
            0,
            mode,
            D2D1_COLOR_BITMAP_GLYPH_SNAP_OPTION_DEFAULT,
        );
        self.context.EndDraw(None, None)?;
        let source = self.bitmap.pixels();
        let stride = self.bitmap.width as usize;
        let pixels = (0..height as usize)
            .flat_map(|row| {
                source[row * stride..row * stride + width as usize]
                    .iter()
                    .copied()
            })
            .collect();
        Ok(Sprite {
            left,
            top,
            width,
            pixels,
            _face: (*run.fontFace).clone(),
        })
    }
}
