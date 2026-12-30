// Windows lexicon extensions appended to lib.rs so they share Core/Layer visibility.
pub(crate) struct WeakCore(std::sync::Weak<Core>);

impl WeakCore {
    pub(crate) fn upgrade(&self) -> Option<Lexicon> {
        self.0.upgrade().map(Lexicon::over)
    }

    pub(crate) fn matches(&self, lex: &Lexicon) -> bool {
        self.0.upgrade().is_some_and(|core| Arc::ptr_eq(&core, &lex.core))
    }

    pub(crate) fn is_alive(&self) -> bool {
        self.0.strong_count() > 0
    }
}

impl Builder {
    pub(crate) fn windows_push_personal(&mut self, reading: &str, word: &str, score: f64, src: u8) {
        self.push(reading, word, score, src);
    }

    /// Marks the end of base/personal rows for duplicate checks without moving `base_pool`,
    /// so non-base personal words are not treated as shipped `bopomola-data.txt` base words.
    pub(crate) fn windows_mark_personal_base_end(&mut self) {
        self.base_n = self.raw.len();
    }

    pub(crate) fn windows_raw_len(&self) -> usize {
        self.raw.len()
    }

    pub(crate) fn windows_raw_word(&self, index: usize) -> &str {
        let ent = self.raw[index].ent;
        &self.words[ent.off as usize..(ent.off + ent.len) as usize]
    }

    pub(crate) fn windows_set_src(&mut self, index: usize, src: u8) {
        self.src[index] = src;
    }

    pub(crate) fn windows_push_manual(&mut self, word: &str, reading: &str) {
        self.manual.push(word, reading);
    }
}

impl Lexicon {
    pub(crate) fn windows_weak_core(&self) -> WeakCore {
        WeakCore(Arc::downgrade(&self.core))
    }

    pub(crate) fn windows_associated_words(&self, prefix: &str) -> Vec<String> {
        let core = &self.core;
        let layer = self.lay();
        let first = partition(core.n_words(), |i| core.cmp_word_bytes(core.by_word_at(i) as usize, prefix.as_bytes()).is_lt());
        let mut words = Vec::new();
        for index in first..core.n_words() {
            let pos = core.by_word_at(index) as usize;
            let word = core.word(pos);
            if !word.starts_with(prefix) {
                break;
            }
            if let Some(layer) = layer {
                if bit(&layer.l.over_words, index)
                    && layer.word_place(&word, |p| self.word(p)).is_some()
                {
                    continue;
                }
            }
            if word.len() > prefix.len() {
                words.push((word[prefix.len()..].to_owned(), core.ent(pos).score));
            }
        }
        if let Some(layer) = layer {
            let n = layer.n_words();
            let first = partition(n, |i| self.word(layer.by_word(i) as usize).as_str() < prefix);
            for i in first..n {
                let pos = layer.by_word(i) as usize;
                let word = self.word(pos);
                if !word.starts_with(prefix) {
                    break;
                }
                if word.len() > prefix.len() {
                    words.push((word[prefix.len()..].to_owned(), self.ent(pos).score));
                }
            }
        }
        words.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        words.truncate(81);
        words.into_iter().map(|(word, _)| word).collect()
    }

    /// Builds a pack layer over a personal-dictionary core: pack rows whose `(reading, word)`
    /// already came from the personal dictionary keep the personal score instead of failing with
    /// `OverlayDuplicate`, while still preserving `manual` and `ROW_*` capping/colloquial flags.
    pub(crate) fn windows_with_personal_layer_parts(
        &self,
        parts: &[(&str, OverlayLayer)],
        personal_keys: &HashMap<String, HashSet<String>>,
    ) -> Result<Lexicon, Error> {
        let input: Vec<(&str, OverlayLayer)> = parts.iter().flat_map(|&(t, k)| t.lines().map(move |l| (l, k))).collect();
        let core = &self.core;
        if input.is_empty() {
            return Ok(self.core_view());
        }
        let (n, cw) = (core.n_ents(), core.pool_len() as u32);
        let mut l = Layer {
            syl_ids: HashMap::new(),
            syl_names: Vec::new(),
            big: LayerBig::Built(LayerTables::default()),
            over: Vec::new(),
            over_bits: vec![0; core.n_readings().div_ceil(64)],
            overlay_bits: Vec::new(),
            pack_bits: Vec::new(),
            hit: HashMap::new(),
            single: false,
            over_words: vec![0; core.n_words().div_ceil(64)],
            filter: vec![0; FILTER_BITS / 64],
        };
        let mut t = LayerTables::default();
        let (mut rows, mut keys): (Vec<(u32, u32, Ent)>, Vec<u32>) = (Vec::new(), Vec::new());
        let (mut bad_row, mut manual, mut new_names) = (None, core.manual.clone(), Vec::new());
        let mut row_flags: Vec<u8> = Vec::new();
        let mut replaced_words: HashMap<String, u8> = HashMap::new();
        for (at, &(line, kind)) in input.iter().enumerate() {
            let Some((r, w, score, tag)) = overlay_row(line) else {
                bad_row = Some(Error::BadOverlayRow { line_len: line.chars().count() });
                break;
            };
            if tag == tone3::COLLOQ_TAG {
                return Err(Error::LayerColloqRow { row: at + 1 });
            }
            let flag = match kind {
                OverlayLayer::PackOov => ROW_PACK | ROW_EXEMPT | if tag == lm::PACK_OOV_TAG { ROW_FORCED } else { 0 },
                OverlayLayer::PackOther => ROW_PACK,
                _ => 0,
            };
            if personal_keys.get(r).is_some_and(|words| words.contains(w)) {
                if tag == MANUAL_TAG {
                    manual.push(w, r);
                }
                l.single |= !r.contains('-');
                *replaced_words.entry(w.to_owned()).or_insert(0) |= flag;
                continue;
            }
            let key_off = keys.len() as u32;
            for syl in r.split('-') {
                let id = match core.syl_ids.get(syl).or_else(|| l.syl_ids.get(syl)) {
                    Some(&i) => i,
                    None => {
                        let i = (core.syl_names.len() + new_names.len()) as u32;
                        l.syl_ids.insert(syl.to_string(), i);
                        new_names.push(syl.to_string());
                        i
                    }
                };
                keys.push(id);
            }
            rows.push((key_off, keys.len() as u32 - key_off, Ent { off: cw + t.words.len() as u32, len: w.len() as u32, score }));
            row_flags.push(flag);
            l.single |= keys.len() as u32 - key_off == 1;
            t.words.push_str(w);
            if tag == MANUAL_TAG {
                manual.push(w, r);
            }
        }
        if rows.is_empty() && replaced_words.is_empty() {
            if let Some(e) = bad_row {
                return Err(e);
            }
            return Ok(self.core_view());
        }
        let key = |i: u32| {
            let r = &rows[i as usize];
            &keys[r.0 as usize..(r.0 + r.1) as usize]
        };
        let lwords = std::mem::take(&mut t.words);
        let lword_at = |e: &Ent| -> &str {
            if e.len == 0 { "" } else { &lwords[(e.off - cw) as usize..(e.off - cw + e.len) as usize] }
        };
        let cv = core.startup_view();
        let str_at = |e: &Ent| -> WordBuf<'_> {
            if e.off < cw || e.len == 0 {
                cv.pool_str(e.off, e.len)
            } else {
                WordBuf::Borrowed(&lwords[(e.off - cw) as usize..(e.off - cw + e.len) as usize])
            }
        };
        let mut order: Vec<u32> = (0..rows.len() as u32).collect();
        order.sort_by(|&a, &b| key(a).cmp(key(b)));
        let mut over: std::collections::BTreeMap<usize, Vec<u32>> = std::collections::BTreeMap::new();
        let mut fresh: Vec<&[u32]> = Vec::new();
        let (mut s, mut rp) = (0, 0);
        while s < order.len() {
            let mut e = s + 1;
            while e < order.len() && key(order[e]) == key(order[s]) {
                e += 1;
            }
            let k = key(order[s]);
            rp = gallop(rp, core.n_readings(), |i| cv.key_of(&cv.reading(i)).cmp_ids(k).is_lt());
            if rp < core.n_readings() && cv.key_of(&cv.reading(rp)).cmp_ids(k).is_eq() {
                over.insert(rp, order[s..e].to_vec());
            } else {
                fresh.push(&order[s..e]);
            }
            s = e;
        }
        let word = |i: u32| lword_at(&rows[i as usize].2);
        let mut by_w: Vec<u32> = (0..rows.len() as u32).collect();
        by_w.sort_by(|&a, &b| word(a).cmp(word(b)));
        let mut runs: Vec<(usize, usize)> = Vec::new();
        let mut s = 0;
        while s < by_w.len() {
            let mut e = s + 1;
            while e < by_w.len() && word(by_w[e]) == word(by_w[s]) {
                e += 1;
            }
            runs.push((s, e));
            s = e;
        }
        let mut hit: HashSet<&str> = HashSet::new();
        let mut wp = 0;
        for &(s, _) in &runs {
            let w = word(by_w[s]);
            wp = gallop(wp, core.n_words(), |i| cv.cmp_word_bytes(cv.by_word_at(i) as usize, w.as_bytes()).is_lt());
            if wp < core.n_words() && cv.cmp_word_bytes(cv.by_word_at(wp) as usize, w.as_bytes()).is_eq() {
                hit.insert(w);
            }
        }
        for w in replaced_words.keys() {
            if cv.word_index(w).is_ok() {
                hit.insert(w.as_str());
            }
        }
        if !hit.is_empty() {
            cv.scan_main_readings_for_words(&hit, |r, _, _, _| {
                over.entry(r).or_default();
            });
        }
        let mut dup: Option<u32> = None;
        let mut row_pos = vec![0u32; rows.len()];
        let by_score = |a: &(Ent, u32, u32), b: &(Ent, u32, u32)| b.0.score.partial_cmp(&a.0.score).unwrap_or(std::cmp::Ordering::Equal);
        let mut put = |t: &mut LayerTables, mut list: Vec<(Ent, u32, u32)>, dup: &mut Option<u32>| {
            for q in 0..list.len() {
                let f = list[q].2;
                if f != u32::MAX && list[..q].iter().any(|x| str_at(&x.0) == str_at(&list[q].0)) {
                    *dup = Some(dup.map_or(f, |d| d.min(f)));
                    break;
                }
            }
            list.sort_by(by_score);
            for (e, src, row) in list {
                if row != u32::MAX {
                    row_pos[row as usize] = (n + t.ents.len()) as u32;
                }
                t.ents.push(e);
                t.src.push(src);
            }
        };
        for (&r, packed) in &over {
            let mut list: Vec<(Ent, u32, u32)> = cv.range(r).map(|p| (cv.ent(p), p as u32, u32::MAX)).collect();
            list.sort_by_key(|x| x.0.off);
            list.extend(packed.iter().map(|&i| (rows[i as usize].2, u32::MAX, i)));
            let start = t.ents.len() as u32;
            put(&mut t, list, &mut dup);
            l.over.push((r as u32, start, t.ents.len() as u32 - start));
            l.over_bits[r / 64] |= 1 << (r % 64);
        }
        let mut max_len = core.max_len;
        for g in fresh {
            let k = key(g[0]);
            t.readings.push(Reading { key_off: t.key_pool.len() as u32, key_len: k.len() as u32, start: t.ents.len() as u32 });
            t.key_pool.extend(k.iter().map(|i| i.to_le_bytes()));
            let h = key_hash(k);
            l.filter[h / 64] |= 1 << (h % 64);
            max_len = max_len.max(k.len());
            put(&mut t, g.iter().map(|&i| (rows[i as usize].2, u32::MAX, i)).collect(), &mut dup);
        }
        drop(put);
        if let Some(f) = dup {
            return Err(Error::OverlayDuplicate { word_len: str_at(&rows[f as usize].2).chars().count() });
        }
        if let Some(e) = bad_row {
            return Err(e);
        }
        t.flags = vec![0; t.ents.len()];
        let score_of = |i: u32| t.ents[row_pos[i as usize] as usize - n].score;
        let mut pack_winners: Vec<u32> = Vec::new();
        for &(s, e) in &runs {
            let w = word(by_w[s]);
            let base_f = replaced_words.get(w).copied().unwrap_or(0);
            let f = by_w[s..e].iter().fold(base_f, |f, &i| f | row_flags[i as usize]);
            by_w[s..e].iter().for_each(|&i| t.flags[row_pos[i as usize] as usize - n] = f);
            if hit.contains(w) {
                l.hit.insert(w.to_string(), f);
            } else {
                let best = by_w[s + 1..e].iter().fold(by_w[s], |b, &i| if score_of(i) > score_of(b) { i } else { b });
                pack_winners.push(row_pos[best as usize]);
            }
        }
        for (w, &f) in &replaced_words {
            if hit.contains(w.as_str()) {
                l.hit.entry(w.clone()).and_modify(|v| *v |= f).or_insert(f);
            }
        }
        let redo = hit;
        let mut others: Vec<u32> = Vec::new();
        let mut over_words = std::mem::take(&mut l.over_words);
        for (i, &src) in t.src.iter().enumerate().filter(|(_, &s)| s != u32::MAX) {
            let w = cv.word(src as usize);
            let at = cv.word_index(&w).expect("a core entry's word");
            over_words[at / 64] |= 1 << (at % 64);
            if cv.by_word_at(at) == src && !redo.contains(&*w) {
                others.push((n + i) as u32);
            }
        }
        for w in &redo {
            let at = cv.word_index(w).expect("a word of both parts");
            over_words[at / 64] |= 1 << (at % 64);
        }
        l.over_words = over_words;
        if !redo.is_empty() {
            let mut all: HashMap<&str, Vec<(u32, f64, u32)>> = HashMap::new();
            cv.scan_main_readings_for_words(&redo, |r, p, e, w| {
                if !bit(&l.over_bits, r) {
                    all.entry(w).or_default().push((e.off, e.score, p as u32));
                }
            });
            for (i, e) in t.ents.iter().enumerate() {
                if let Some(&w) = redo.get(&*str_at(e)) {
                    all.entry(w).or_default().push((e.off, e.score, (n + i) as u32));
                }
            }
            for v in all.values_mut() {
                v.sort_by_key(|x| x.0);
                let mut cur = v[0];
                for x in &v[1..] {
                    if x.1 > cur.1 {
                        cur = *x;
                    }
                }
                others.push(cur.2);
            }
        }
        let at = |p: u32| if (p as usize) < n { cv.word(p as usize) } else { str_at(&t.ents[p as usize - n]) };
        others.sort_by(|&a, &b| at(a).cmp(&at(b)));
        let mut winners: Vec<u32> = Vec::with_capacity(pack_winners.len() + others.len());
        let (mut a, mut b) = (pack_winners.iter().copied().peekable(), others.iter().copied().peekable());
        while let (Some(&x), Some(&y)) = (a.peek(), b.peek()) {
            winners.push(if at(x) < at(y) { a.next() } else { b.next() }.unwrap());
        }
        winners.extend(a);
        winners.extend(b);
        let mut obits = vec![0u64; winners.len() / 64 + 1];
        let mut pbits = vec![0u64; winners.len() / 64 + 1];
        for (j, &p) in winners.iter().enumerate() {
            let w = at(p);
            let f = if p as usize >= n && t.src[p as usize - n] == u32::MAX {
                t.flags[p as usize - n]
            } else {
                l.hit.get(&*w).copied().unwrap_or(0)
            };
            if if f & ROW_PACK != 0 { !cv.in_base(&w) } else { cv.is_overlay_only(&w) } {
                obits[j / 64] |= 1 << (j % 64);
            }
            if f & ROW_PACK != 0 {
                pbits[j / 64] |= 1 << (j % 64);
            }
        }
        drop(cv);
        l.overlay_bits = obits;
        l.pack_bits = pbits;
        t.by_word = winners;
        t.words = lwords;
        t.words.shrink_to_fit();
        l.big = LayerBig::Built(t);
        if !new_names.is_empty() {
            l.syl_names = core.syl_names.iter().cloned().chain(new_names).collect();
        }
        Ok(Lexicon {
            id: NEXT_LEXICON_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            max_len,
            core: self.core.clone(),
            layer: Some(l),
            manual: Arc::new(manual),
            tol: OnceLock::new(),
            toneless: Mutex::default(),
            #[cfg(test)]
            table_builds: Default::default(),
        })
    }

    /// A core built in memory (a personal dictionary's) moved into a mapped file of `dir`, named by its content hash, so it
    /// costs no private memory and, having a hash, can take a mapped prediction index (`windows_personal_index_path`). The
    /// file is written once and reused by every later load of the same core; `None` (layered, already mapped, or any I/O or
    /// check failure) keeps the core in memory.
    pub(crate) fn windows_mapped_personal_core(&self, dir: &std::path::Path) -> Option<Lexicon> {
        if self.core.is_mapped() || self.layer.is_some() {
            return None;
        }
        let image = lexbin::encode(self.core.to_parts(), &self.core.meta);
        let hash: [u8; 32] = image.get(lexbin::HASH_AT..lexbin::HASH_AT + 32)?.try_into().ok()?;
        let prefix = windows_personal_prefix(&hash);
        let path = dir.join(format!("{prefix}.sjlx"));
        let open = || -> Option<Core> {
            // SAFETY: the file is only ever replaced by `write_atomic` (rename), never written in place.
            let staged = unsafe { crate::mmap::StagedMapped::open_bounded(&path, Some(lexbin::MAX_FILE)) }.ok()?;
            if staged.get(lexbin::HASH_AT..lexbin::HASH_AT + 32) != Some(&hash[..]) {
                return None;
            }
            let mut core = lexbin::parse(CoreBytes::Owned(OwnedBytes::Map(staged.seal()))).ok()?;
            core.image_hash = Some(hash);
            Some(core)
        };
        let core = match open() {
            Some(core) => core,
            None => {
                std::fs::create_dir_all(dir).ok()?;
                lexbin::write_atomic(&path, &image).ok()?;
                drop(image);
                match open() {
                    Some(core) => core,
                    None => {
                        let _ = std::fs::remove_file(&path);
                        return None;
                    }
                }
            }
        };
        windows_prune_personal_cache(dir, &prefix);
        if let Ok(mut dirs) = WINDOWS_PERSONAL_DIRS.lock() {
            dirs.retain(|(h, _)| h != &hash);
            dirs.push((hash, dir.to_owned()));
        }
        Some(Lexicon::over(Arc::new(core)))
    }
}

/// Cache folders of the personal cores mapped by `windows_mapped_personal_core`, by content hash.
static WINDOWS_PERSONAL_DIRS: std::sync::Mutex<Vec<([u8; 32], std::path::PathBuf)>> = std::sync::Mutex::new(Vec::new());

fn windows_personal_prefix(hash: &[u8; 32]) -> String {
    let hex: String = hash[..16].iter().map(|b| format!("{b:02x}")).collect();
    format!("personal-{hex}")
}

/// Where the prediction index of a mapped personal core and the model with SHA-256 `lm_sha` lives; `None` for any other core.
pub(crate) fn windows_personal_index_path(core: &Lexicon, lm_sha: &str) -> Option<std::path::PathBuf> {
    let hash = core.core_image_hash()?;
    let dir = WINDOWS_PERSONAL_DIRS.lock().ok()?.iter().find(|(h, _)| h == &hash).map(|(_, d)| d.clone())?;
    Some(dir.join(format!("{}-{}.sjpi", windows_personal_prefix(&hash), lm_sha.get(..16)?)))
}

/// Removes the files of other personal cores at once, so words taken out of the dictionary do not stay in the cache; a
/// file another core still maps cannot be removed and goes at a later load.
fn windows_prune_personal_cache(dir: &std::path::Path, keep: &str) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with("personal-") && !name.starts_with(keep) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}
