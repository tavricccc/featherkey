// Weak caches of the rerank side models, with the same ownership rules as resident_windows.rs.
impl Engine {
    pub fn load_tinylm(&mut self, path: &Path) -> Result<(), EngineError> {
        if !self.windows_resident {
            return self.load_tinylm_uncached(path);
        }
        self.catch_up_pred();
        type CachedTiny = (
            std::path::PathBuf,
            u64,
            Option<std::time::SystemTime>,
            String,
            Option<[u8; 32]>,
            AssetMode,
            Weak<TinyLm>,
        );
        static CACHE: OnceLock<Mutex<Vec<CachedTiny>>> = OnceLock::new();
        let lm = self.lm.as_ref().ok_or(EngineError::LoadFailed)?;
        let sha = lm.lm.sha256().to_owned();
        let kn = lm.lm.kn_sha256();
        let mode = self.asset_mode;
        let meta = std::fs::metadata(path).map_err(|_| EngineError::LoadFailed)?;
        let key = (
            path.to_owned(),
            meta.len(),
            meta.modified().ok(),
            sha,
            kn,
            mode,
        );
        {
            let mut cache = CACHE
                .get_or_init(Default::default)
                .lock()
                .map_err(|_| EngineError::LoadFailed)?;
            cache.retain(|e| e.6.strong_count() > 0);
            if let Some(tiny) = cache.iter().find_map(|e| {
                (e.0 == key.0
                    && e.1 == key.1
                    && e.2 == key.2
                    && e.3 == key.3
                    && e.4 == key.4
                    && e.5 == key.5)
                    .then(|| e.6.upgrade())
                    .flatten()
            }) {
                self.invalidate();
                self.set_tinylm(Some(tiny));
                return Ok(());
            }
        }
        self.load_tinylm_uncached(path)?;
        let tiny = self.tinylm.as_ref().unwrap().clone();
        let mut cache = CACHE
            .get_or_init(Default::default)
            .lock()
            .map_err(|_| EngineError::LoadFailed)?;
        cache.retain(|e| {
            e.6.strong_count() > 0
                && !(e.0 == key.0
                    && e.1 == key.1
                    && e.2 == key.2
                    && e.3 == key.3
                    && e.4 == key.4
                    && e.5 == key.5)
        });
        cache.push((
            key.0,
            key.1,
            key.2,
            key.3,
            key.4,
            key.5,
            Arc::downgrade(&tiny),
        ));
        Ok(())
    }
    /// The colloquial k mask belongs to the immutable lexicon, including personal
    /// replacements and the selected packs. Reuse the table across pack layers and
    /// reuse the full Colloquial only with the same lexicon.
    pub fn load_colloquial(&mut self, path: &Path) -> Result<(), EngineError> {
        if !self.windows_resident {
            return self.load_colloquial_uncached(path);
        }
        type CachedColloquial = (
            std::path::PathBuf,
            u64,
            Option<std::time::SystemTime>,
            Weak<Lexicon>,
            Weak<Colloquial>,
        );
        type CachedTable = (
            std::path::PathBuf,
            u64,
            Option<std::time::SystemTime>,
            Weak<ColloquialTable>,
        );
        static CACHE: OnceLock<Mutex<Vec<CachedColloquial>>> = OnceLock::new();
        static TABLE_CACHE: OnceLock<Mutex<Vec<CachedTable>>> = OnceLock::new();
        self.data_dir.as_ref().ok_or(EngineError::LoadFailed)?;
        let meta = std::fs::metadata(path).map_err(|_| EngineError::LoadFailed)?;
        let (len, modified) = (meta.len(), meta.modified().ok());
        {
            let mut cache = CACHE
                .get_or_init(Default::default)
                .lock()
                .map_err(|_| EngineError::LoadFailed)?;
            cache.retain(|e| e.3.strong_count() > 0 && e.4.strong_count() > 0);
            if let Some(col) = cache.iter().find_map(|entry| {
                (entry.0 == path
                    && entry.1 == len
                    && entry.2 == modified
                    && entry
                        .3
                        .upgrade()
                        .is_some_and(|l| Arc::ptr_eq(&l, &self.lex)))
                .then(|| entry.4.upgrade())
                .flatten()
            }) {
                self.invalidate();
                self.colloquial = Some(col);
                return Ok(());
            }
        }
        let cached_table = {
            let mut tables = TABLE_CACHE
                .get_or_init(Default::default)
                .lock()
                .map_err(|_| EngineError::LoadFailed)?;
            tables.retain(|e| e.3.strong_count() > 0);
            tables.iter().find_map(|entry| {
                (entry.0 == path && entry.1 == len && entry.2 == modified)
                    .then(|| entry.3.upgrade())
                    .flatten()
            })
        };
        if let Some(table) = cached_table {
            self.invalidate();
            self.colloquial = Some(Arc::new(self.colloquial_on(table)));
        } else {
            self.load_colloquial_uncached(path)?;
            let table = self.colloquial.as_ref().unwrap().table().clone();
            let mut tables = TABLE_CACHE
                .get_or_init(Default::default)
                .lock()
                .map_err(|_| EngineError::LoadFailed)?;
            tables.retain(|e| {
                e.3.strong_count() > 0 && !(e.0 == path && e.1 == len && e.2 == modified)
            });
            tables.push((path.to_owned(), len, modified, Arc::downgrade(&table)));
        }
        let col = self.colloquial.as_ref().unwrap().clone();
        let mut cache = CACHE
            .get_or_init(Default::default)
            .lock()
            .map_err(|_| EngineError::LoadFailed)?;
        cache.retain(|e| {
            e.3.strong_count() > 0
                && e.4.strong_count() > 0
                && !(e.0 == path
                    && e.1 == len
                    && e.2 == modified
                    && e.3.upgrade().is_some_and(|l| Arc::ptr_eq(&l, &self.lex)))
        });
        cache.push((
            path.to_owned(),
            len,
            modified,
            Arc::downgrade(&self.lex),
            Arc::downgrade(&col),
        ));
        Ok(())
    }
}
