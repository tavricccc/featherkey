use super::*;

impl Host {
    pub(super) fn measure(&mut self, work_width: f32) -> Result<f32> {
        // SAFETY: All layouts and brushes are owned on this window's DirectWrite thread.
        unsafe {
            let key = (
                crate::font::family(),
                crate::font::label_family(),
                self.size,
            );
            if self.formats.as_ref().is_none_or(|f| f.key != key) {
                self.formats = Some(Formats::new(&self.text_factory, key)?);
                self.labels.clear();
                self.words.clear();
                self.text.forget();
            }
            self.generation += 1;
            let ratio = self.size as f32 / 16.0;
            self.measure_items(ratio)?;
            self.trim_cache();
            self.measure_reading(work_width, ratio)?;
            self.work_width = work_width;
            let width = self.fit_view(self.state.selected);
            for item in &self.items {
                // Only a word wider than its room is trimmed; the rest stay as they were measured and drawn.
                let room = (item.width - item.tag - item.hint_width - 11.0 * ratio).max(1.0);
                let limit = if room < item.word_width {
                    room
                } else {
                    10000.0
                };
                if item.word.GetMaxWidth() != limit {
                    item.word.SetMaxWidth(limit)?;
                    self.text.forget_layout(&item.word);
                }
            }
            Ok(width
                .max(self.reading_width + 2.0 * READING_SIDE * ratio)
                .min(work_width))
        }
    }

    unsafe fn measure_items(&mut self, ratio: f32) -> Result<()> {
        let formats = self.formats.as_ref().unwrap();
        let label = &formats.label;
        let (factory, size) = (self.text_factory.clone(), label_size(self.size as f32));
        let renderer = &self.text;
        let label_piece = |labels: &mut HashMap<String, Piece>, value: &str| -> Result<Piece> {
            if let Some(piece) = labels.get(value) {
                return Ok(piece.clone());
            }
            if labels.len() >= 256 {
                labels
                    .values()
                    .for_each(|piece| renderer.forget_layout(&piece.layout));
                labels.clear();
            }
            let piece = Piece::new(&factory, value, label, 1000.0, size)?;
            labels.insert(value.to_owned(), piece.clone());
            Ok(piece)
        };
        self.items.clear();
        self.row = 24.0 * ratio;
        let candidates: &[String] = if self.state.reading_hint {
            &[]
        } else {
            &self.state.candidates
        };
        for (i, value) in candidates.iter().enumerate() {
            // Every page and every expanded column is numbered 1–9, as the number keys pick.
            let number = (self.state.first as usize + i) % crate::input::CANDIDATE_PAGE_SIZE + 1;
            let tag = format!("{}{}", if self.state.associated { "⇧" } else { "" }, number);
            let hint = if i == 0
                && self.state.selected.is_none()
                && self.state.prediction
                && !self.state.reading_hint
                && !self.state.associated
            {
                Some(label_piece(&mut self.labels, "Tab")?)
            } else {
                None
            };
            let hint_width = hint.as_ref().map_or(0.0, |h| h.width + 6.0 * ratio);
            let hint_middle = hint.as_ref().map_or(0.0, |h| h.middle);
            let number = label_piece(&mut self.labels, &tag)?;

            let word = Self::word_piece(
                &mut self.words,
                &factory,
                formats,
                self.generation,
                self.size,
                value,
            )?;
            let word_width = word.width.ceil();
            let tag_width = if tag.is_empty() {
                0.0
            } else {
                number.width + 6.0 * ratio
            };
            self.row = self.row.max(word.height + 2.0 * ratio);
            self.items.push(Item {
                word: word.layout,
                label: number.layout,
                label_width: number.width,
                hint: hint.map(|h| h.layout),
                hint_width,
                hint_middle,
                word_width,
                width: word_width + tag_width + hint_width + 11.0 * ratio,
                natural: word_width + tag_width + hint_width + 11.0 * ratio,
                tag: tag_width,
                word_middle: word.middle,
                label_middle: number.middle,
            });
        }
        let widest_tag = self.items.iter().map(|item| item.tag).fold(0.0, f32::max);
        for item in &mut self.items {
            let extra = widest_tag - item.tag;
            item.tag = widest_tag;
            item.width += extra;
            item.natural += extra;
        }
        Ok(())
    }
    fn trim_cache(&mut self) {
        let (generation, renderer) = (self.generation, &self.text);
        self.words.retain(|_, copies| {
            copies.retain(|word| {
                let keep = generation - word.used < WORD_MEASURES;
                if !keep {
                    renderer.forget_layout(&word.piece.layout);
                }
                keep
            });
            !copies.is_empty()
        });
    }
    unsafe fn word_piece(
        words: &mut HashMap<String, Vec<Word>>,
        factory: &IDWriteFactory,
        formats: &Formats,
        generation: u64,
        size: u32,
        value: &str,
    ) -> Result<Piece> {
        // A second copy of a word gets a layout of its own, since each is trimmed to its own column.

        let copies = match words.get_mut(value) {
            Some(copies) => copies,
            None => words.entry(value.to_owned()).or_default(),
        };
        let word = match copies.iter_mut().find(|w| w.used != generation) {
            Some(word) => {
                word.used = generation;
                word.piece.clone()
            }
            None => {
                let piece = Piece::new(factory, value, &formats.text, 10000.0, size as f32)?;
                piece.layout.SetTrimming(
                    &DWRITE_TRIMMING {
                        granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                        ..Default::default()
                    },
                    &formats.text_ellipsis,
                )?;
                copies.push(Word {
                    piece: piece.clone(),
                    used: generation,
                });
                piece
            }
        };
        Ok(word)
    }
    fn reading_text(&self, units: &[u16]) -> (Vec<u16>, Option<(usize, usize)>) {
        // The row shows the whole sentence with the character being chosen (or the Zhuyin being typed,
        // swapped in for its Latin keys) in the accent colour.
        let cursor = (self.state.cursor as usize).min(units.len());
        let mut mark: Option<(usize, usize)> = None;
        let mut text = units.to_vec();
        if self.state.reading_hint {
            let hint: Vec<u16> = self
                .state
                .candidates
                .first()
                .map(|h| h.encode_utf16().collect())
                .unwrap_or_default();
            let raw: Vec<u16> = self
                .state
                .candidates
                .get(1)
                .map(|h| h.encode_utf16().collect())
                .unwrap_or_default();
            let end = (raw.len()..=cursor)
                .rev()
                .find(|&e| units[e - raw.len()..e] == raw[..]);
            if let (Some(end), false) = (end, hint.is_empty()) {
                let start = end - raw.len();
                text.splice(start..end, hint.iter().copied());
                mark = Some((start, hint.len()));
            } else {
                text = hint.clone();
                mark = Some((0, hint.len()));
            }
        } else if self.root_selected == Some(RootFocus::Original) {
            mark = Some((0, units.len()));
        } else if self.anchor_right && cursor < units.len() {
            // Right anchor: the text after the cursor that the selected candidate replaces (one character per
            // syllable, so as many characters as the candidate has; one when nothing is selected).
            let chars = if self.state.associated {
                1
            } else {
                self.state
                    .selected
                    .and_then(|i| self.state.candidates.get(i))
                    .map_or(1, |c| c.chars().count().max(1))
            };
            mark = Some((cursor, mark_units(&units[cursor..], chars)));
        } else if !self.anchor_right && !units.is_empty() && cursor < units.len() {
            let mut start = cursor.saturating_sub(1);
            if start > 0 && (0xdc00..0xe000).contains(&units[start]) {
                start -= 1;
            }
            let len = if (0xd800..0xdc00).contains(&units[start]) {
                2
            } else {
                1
            };
            mark = Some((start, len.min(units.len() - start)));
        }
        (text, mark)
    }

    fn append_hints(
        &self,
        text: &mut Vec<u16>,
    ) -> (Option<DWRITE_TEXT_RANGE>, Vec<DWRITE_TEXT_RANGE>) {
        if self.english_hint && self.state.english_run_utf16_len != 0 && self.items.is_empty() {
            if !text.is_empty() {
                text.extend("  ".encode_utf16());
            }
            text.extend("空白：英文斷開".encode_utf16());
        }
        let mut root_spans = Vec::new();
        let root_range = self
            .root_preview
            .as_ref()
            .map(|matches| {
                let start = text.len() as u32;
                text.extend("  →  ".encode_utf16());
                for (index, character) in matches.characters.iter().enumerate() {
                    if index != 0 {
                        text.push('、' as u16);
                    }
                    let start_position = text.len() as u32;
                    text.extend(character.encode_utf16(&mut [0; 2]).iter().copied());
                    root_spans.push(DWRITE_TEXT_RANGE {
                        startPosition: start_position,
                        length: character.len_utf16() as u32,
                    });
                }
                if matches.has_more {
                    text.push('…' as u16);
                }
                DWRITE_TEXT_RANGE {
                    startPosition: start,
                    length: text.len() as u32 - start,
                }
            })
            .or_else(|| {
                self.root_codes.as_ref().map(|codes| {
                    let start = text.len() as u32;
                    text.extend(codes.encode_utf16());
                    DWRITE_TEXT_RANGE {
                        startPosition: start,
                        length: text.len() as u32 - start,
                    }
                })
            });
        if self.state.learning_unavailable {
            if !text.is_empty() {
                text.extend("  ".encode_utf16());
            }
            text.extend("選字學習暫時無法儲存".encode_utf16());
        }
        (root_range, root_spans)
    }

    unsafe fn measure_reading(&mut self, work_width: f32, ratio: f32) -> Result<()> {
        let units: Vec<u16> = self.state.preedit.encode_utf16().collect();
        let (mut text, mark) = self.reading_text(&units);
        let (root_range, root_spans) = self.append_hints(&mut text);
        let formats = self.formats.as_ref().unwrap();
        let english_end = self.state.english_run_utf16_start + self.state.english_run_utf16_len;
        if let Some(old) = self.reading.take() {
            self.text.forget_layout(&old);
        }
        self.reading_width = 0.0;
        self.reading_height = 0.0;
        self.reading_mark = None;
        self.root_hits.clear();
        if !text.is_empty() {
            // Alone (still typing, nothing to choose yet) the row is the whole panel and takes the
            // candidates' size; above a candidate row it is smaller.
            let reading_size = if self.items.is_empty() {
                self.size as f32
            } else {
                (self.size as f32 * 0.8).max(9.0)
            };
            let (format, sign) = if self.items.is_empty() {
                (&formats.text, &formats.text_ellipsis)
            } else {
                (&formats.small, &formats.small_ellipsis)
            };
            let layout = self
                .text_factory
                .CreateTextLayout(&text, format, 10000.0, 1000.0)?;
            if self.state.english_run_utf16_len != 0 && english_end as usize <= units.len() {
                layout.SetUnderline(
                    true,
                    DWRITE_TEXT_RANGE {
                        startPosition: self.state.english_run_utf16_start,
                        length: self.state.english_run_utf16_len,
                    },
                )?;
            }
            let mut m = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut m)?;
            self.reading_width = m
                .widthIncludingTrailingWhitespace
                .min((work_width - 2.0 * READING_SIDE * ratio).max(1.0));
            self.reading_height = m.height + 4.0 * ratio;
            self.reading_middle = middle(&layout, reading_size);
            layout.SetMaxWidth(self.reading_width.max(1.0))?;
            layout.SetTrimming(
                &DWRITE_TRIMMING {
                    granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                    ..Default::default()
                },
                sign,
            )?;

            self.mark_reading(&layout, mark, root_range, root_spans)?;
            self.reading = Some(layout);
        }
        Ok(())
    }
    unsafe fn mark_reading(
        &mut self,
        layout: &IDWriteTextLayout,
        mark: Option<(usize, usize)>,
        root_range: Option<DWRITE_TEXT_RANGE>,
        root_spans: Vec<DWRITE_TEXT_RANGE>,
    ) -> Result<()> {
        if let Some((start, length)) = mark.filter(|&(_, n)| n > 0) {
            let edge = |position: usize| -> Result<f32> {
                let (mut x, mut y) = (0.0, 0.0);
                let mut metrics = DWRITE_HIT_TEST_METRICS::default();
                layout.HitTestTextPosition(position as u32, false, &mut x, &mut y, &mut metrics)?;
                Ok(x)
            };
            self.reading_mark = Some((edge(start)?, edge(start + length)?.min(self.reading_width)));
            // Any object marks the range; the renderer draws it in the hint colour.
            let _ = layout.SetDrawingEffect(
                &self.text_factory,
                DWRITE_TEXT_RANGE {
                    startPosition: start as u32,
                    length: length as u32,
                },
            );
        }
        if let Some(range) = root_range {
            // Use the panel's hint colour for the results in the reading row.
            let _ = layout.SetDrawingEffect(&self.text_factory, range);
        }
        for (index, range) in root_spans.into_iter().enumerate() {
            let (mut x, mut y) = (0.0, 0.0);
            let mut metrics = DWRITE_HIT_TEST_METRICS::default();
            layout.HitTestTextPosition(range.startPosition, false, &mut x, &mut y, &mut metrics)?;
            let right = x + metrics.width;
            if right <= self.reading_width {
                layout.SetUnderline(true, range)?;
                self.root_hits.push((index, x, right));
            }
        }
        Ok(())
    }
}
