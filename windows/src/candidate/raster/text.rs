mod callbacks;
use super::*;

/// A glyph run's grayscale coverage, relative to the pixel its baseline origin falls in. Holding the font face keeps
/// its address, part of the key, from being reused.
struct Mask {
    left: i32,
    top: i32,
    width: i32,
    coverage: Vec<u8>,
    _face: Option<IDWriteFontFace>,
}

/// What drawing a layout put on the canvas, relative to the pixel its origin falls in, so a later frame repeats it
/// without DirectWrite.
enum Mark {
    /// A rasterized run whose baseline origin falls in the pixel `(x, y)` from the layout's.
    Glyphs {
        mask: u64,
        x: i32,
        y: i32,
        color: D2D1_COLOR_F,
    },
    Sprite {
        sprite: u64,
        x: i32,
        y: i32,
    },
    Line {
        left: f32,
        top: f32,
        right: f32,
        bottom: f32,
        color: D2D1_COLOR_F,
    },
}

/// A layout drawn at one scale and colour, its origin at one spot inside a pixel; holding the layout keeps its address
/// from being reused.
struct Record {
    _layout: IDWriteTextLayout,
    marks: Vec<Mark>,
}
type TintTable = ([u32; 4], Box<[u32; 256]>);
type Recording = ((i32, i32), Vec<Mark>);

/// Draws text layouts into a `Pen`'s canvas.
#[implement(IDWriteTextRenderer)]
pub(in crate::candidate) struct Text {
    factory: IDWriteFactory3,
    params: IDWriteRenderingParams,
    contrast: f32,
    gamma: [f32; 4],
    /// Created the first time a colour glyph shows up; `None` inside when Direct2D cannot draw colour glyph runs.
    color: RefCell<Option<Option<ColorGlyphs>>>,
    /// Rasterized runs, so a frame that redraws the same words only blends them.
    masks: RefCell<HashMap<u64, Mask>>,
    /// The premultiplied pixel for each coverage value, by colour.
    tints: RefCell<Vec<TintTable>>,
    /// Layouts drawn since they were last changed, and the marks of the one being drawn with the pixel its origin
    /// falls in.
    records: RefCell<HashMap<(usize, [u32; 11]), Record>>,
    recording: RefCell<Option<Recording>>,
}

impl Text {
    pub fn new(factory: &IDWriteFactory) -> Result<ComObject<Self>> {
        // SAFETY: The caller holds the DirectWrite factory for the duration of the query.
        unsafe {
            let factory: IDWriteFactory3 = factory.cast()?;
            let params = factory.CreateRenderingParams()?;
            let contrast = params
                .cast::<IDWriteRenderingParams1>()
                .map_or(1.0, |p| p.GetGrayscaleEnhancedContrast());
            let gamma = gamma_ratios(params.GetGamma());
            Ok(ComObject::new(Self {
                factory,
                params,
                contrast,
                gamma,
                color: RefCell::new(None),
                masks: Default::default(),
                tints: Default::default(),
                records: Default::default(),
                recording: Default::default(),
            }))
        }
    }

    /// Draws `layout` with its top-left at `(x, y)` in layout DIPs, repeating what an earlier frame drew for the same
    /// layout, scale and colours: a layout whose origin lies as far into a pixel lands the same, whole pixels away.
    pub fn draw(
        text: &ComObject<Self>,
        layout: &IDWriteTextLayout,
        pen: &mut Pen,
        x: f32,
        y: f32,
    ) -> Result<()> {
        let (px, py) = (pen.origin.0 + x * pen.scale, pen.origin.1 + y * pen.scale);
        let at = (px.floor() as i32, py.floor() as i32);
        let mut key = [0; 11];
        let colors = [pen.color, pen.effect]
            .into_iter()
            .flat_map(|c| [c.r, c.g, c.b, c.a]);
        let values = [px - px.floor(), py - py.floor(), pen.scale]
            .into_iter()
            .chain(colors);
        key.iter_mut()
            .zip(values)
            .for_each(|(k, v)| *k = v.to_bits());
        let key = (layout.as_raw() as usize, key);
        if text
            .records
            .borrow()
            .get(&key)
            .is_some_and(|record| text.replay(&record.marks, pen, at))
        {
            return Ok(());
        }
        *text.recording.borrow_mut() = Some((at, Vec::new()));
        // SAFETY: Draw calls this renderer synchronously, so the borrowed Pen outlives its callbacks.
        let drawn = unsafe {
            layout.Draw(
                Some((pen as *mut Pen).cast()),
                &*text.as_interface::<IDWriteTextRenderer>(),
                x,
                y,
            )
        };
        let marks = text
            .recording
            .borrow_mut()
            .take()
            .map(|(_, marks)| marks)
            .unwrap_or_default();
        drawn?;
        let mut records = text.records.borrow_mut();
        if records.len() >= 256 {
            records.clear();
        }
        records.insert(
            key,
            Record {
                _layout: layout.clone(),
                marks,
            },
        );
        Ok(())
    }

    /// Drops what earlier frames drew.
    pub fn forget(&self) {
        self.records.borrow_mut().clear();
    }

    /// Drops what earlier frames drew of `layout`, before it changes or goes.
    pub fn forget_layout(&self, layout: &IDWriteTextLayout) {
        let address = layout.as_raw() as usize;
        self.records.borrow_mut().retain(|key, _| key.0 != address);
    }

    /// Blends `marks` relative to pixel `at` when every glyph they need is still kept.
    fn replay(&self, marks: &[Mark], pen: &mut Pen, (ax, ay): (i32, i32)) -> bool {
        let masks = self.masks.borrow();
        let color = self.color.borrow();
        let sprites = color.as_ref().and_then(|c| c.as_ref()).map(|c| &c.sprites);
        let ready = marks.iter().all(|mark| match mark {
            Mark::Glyphs { mask, .. } => masks.contains_key(mask),
            Mark::Sprite { sprite, .. } => sprites.is_some_and(|s| s.contains_key(sprite)),
            Mark::Line { .. } => true,
        });
        if !ready {
            return false;
        }
        for mark in marks {
            match *mark {
                Mark::Glyphs { mask, x, y, color } => {
                    self.blend(pen, &masks[&mask], ax + x, ay + y, color)
                }
                Mark::Sprite { sprite, x, y } => {
                    let sprite = &sprites.unwrap()[&sprite];
                    pen.canvas.sprite(
                        pen.clip,
                        ax + x + sprite.left,
                        ay + y + sprite.top,
                        sprite.width,
                        &sprite.pixels,
                    );
                }
                Mark::Line {
                    left,
                    top,
                    right,
                    bottom,
                    color,
                } => {
                    let (ax, ay) = (ax as f32, ay as f32);
                    pen.canvas.rectangle(
                        pen.clip,
                        ax + left,
                        ay + top,
                        ax + right,
                        ay + bottom,
                        Ink::new(color),
                    );
                }
            }
        }
        true
    }

    /// Records what was just drawn at pixel `(x, y)`, relative to the pixel the layout's origin falls in.
    fn mark(&self, make: impl FnOnce(i32, i32) -> Mark, (x, y): (i32, i32)) {
        if let Some(((ax, ay), marks)) = self.recording.borrow_mut().as_mut() {
            marks.push(make(x - *ax, y - *ay));
        }
    }

    fn blend(&self, pen: &mut Pen, mask: &Mask, x: i32, y: i32, color: D2D1_COLOR_F) {
        if mask.width == 0 {
            return;
        }
        let key = [color.r, color.g, color.b, color.a].map(f32::to_bits);
        let mut tints = self.tints.borrow_mut();
        let index = match tints.iter().position(|(k, _)| *k == key) {
            Some(index) => index,
            None => {
                if tints.len() >= 16 {
                    tints.clear();
                }
                let (alpha, rgb) = (text_alpha(color, self.contrast, self.gamma), opaque(color));
                tints.push((key, Box::new(alpha.map(|a| scale(rgb, a as u32)))));
                tints.len() - 1
            }
        };
        pen.canvas.mask(
            pen.clip,
            x + mask.left,
            y + mask.top,
            mask.width,
            &mask.coverage,
            &tints[index].1,
        );
    }

    unsafe fn glyphs(
        &self,
        pen: &mut Pen,
        x: f32,
        y: f32,
        mode: DWRITE_MEASURING_MODE,
        run: &DWRITE_GLYPH_RUN,
        color: D2D1_COLOR_F,
    ) -> Result<()> {
        let (bx, by) = (pen.origin.0 + x * pen.scale, pen.origin.1 + y * pen.scale);
        let fraction = (bx - bx.floor(), by - by.floor());
        let key = run_key(run, mode, pen.scale, fraction, &[]);
        let mut masks = self.masks.borrow_mut();
        let mask = kept(&mut masks, key, 256, || {
            self.rasterize(x, y, mode, run, pen.scale, fraction)
        })?;
        let (px, py) = (bx.floor() as i32, by.floor() as i32);
        self.blend(pen, mask, px, py, color);
        self.mark(
            |x, y| Mark::Glyphs {
                mask: key,
                x,
                y,
                color,
            },
            (px, py),
        );
        Ok(())
    }

    /// The run's coverage with its baseline origin at `(fx, fy)` inside pixel (0, 0).
    unsafe fn rasterize(
        &self,
        x: f32,
        y: f32,
        mode: DWRITE_MEASURING_MODE,
        run: &DWRITE_GLYPH_RUN,
        scale: f32,
        (fx, fy): (f32, f32),
    ) -> Result<Mask> {
        let transform = DWRITE_MATRIX {
            m11: scale,
            m12: 0.0,
            m21: 0.0,
            m22: scale,
            dx: fx - x * scale,
            dy: fy - y * scale,
        };
        let face: IDWriteFontFace3 = run
            .fontFace
            .as_ref()
            .ok_or_else(|| Error::from(E_POINTER))?
            .cast()?;
        let (mut rendering, mut grid) =
            (DWRITE_RENDERING_MODE1_DEFAULT, DWRITE_GRID_FIT_MODE_DEFAULT);
        face.GetRecommendedRenderingMode(
            run.fontEmSize,
            96.0,
            96.0,
            Some(&transform),
            run.isSideways.as_bool(),
            DWRITE_OUTLINE_THRESHOLD_ANTIALIASED,
            mode,
            &self.params,
            &mut rendering,
            &mut grid,
        )?;
        // Direct2D draws outlines of large glyphs as geometry, the same smooth edge as symmetric anti-aliasing, and
        // downsamples symmetric text from 200% scale up.
        if rendering == DWRITE_RENDERING_MODE1_OUTLINE {
            rendering = DWRITE_RENDERING_MODE1_NATURAL_SYMMETRIC;
        }
        if rendering == DWRITE_RENDERING_MODE1_NATURAL_SYMMETRIC && scale >= 2.0 {
            rendering = DWRITE_RENDERING_MODE1_NATURAL_SYMMETRIC_DOWNSAMPLED;
        }
        let analysis = self.factory.CreateGlyphRunAnalysis(
            run,
            Some(&transform),
            rendering,
            mode,
            grid,
            DWRITE_TEXT_ANTIALIAS_MODE_GRAYSCALE,
            x,
            y,
        )?;
        let bounds = analysis.GetAlphaTextureBounds(DWRITE_TEXTURE_ALIASED_1x1)?;
        let (width, height) = (bounds.right - bounds.left, bounds.bottom - bounds.top);
        if width <= 0 || height <= 0 {
            return Ok(Mask {
                left: 0,
                top: 0,
                width: 0,
                coverage: Vec::new(),
                _face: None,
            });
        }
        let mut coverage = vec![0u8; (width * height) as usize];
        analysis.CreateAlphaTexture(DWRITE_TEXTURE_ALIASED_1x1, &bounds, &mut coverage)?;
        Ok(Mask {
            left: bounds.left,
            top: bounds.top,
            width,
            coverage,
            _face: (*run.fontFace).clone(),
        })
    }
}
