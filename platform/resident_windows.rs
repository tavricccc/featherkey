// Only immutable lexicon/model resources are shared. Composition and learning
// policy stay in each Engine, so two clients cannot see each other's text.
// Caches hold weak references to live engines' immutable arcs so shared cores,
// models and active pack layers are reused while retired sessions release memory.
use std::sync::{Mutex, OnceLock, Weak};
static WINDOWS_LEX_LOADS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static WINDOWS_MODEL_LOADS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
// Unit tests run in parallel threads: count this thread's loads too, so another
// test's cache miss cannot leak into an exact reuse assertion.
#[cfg(test)]
thread_local! { static THREAD_LOADS: std::cell::Cell<(u64, u64)> = const { std::cell::Cell::new((0, 0)) }; }
fn count_windows_load(model: bool) {
    let counter = if model { &WINDOWS_MODEL_LOADS } else { &WINDOWS_LEX_LOADS };
    counter.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    #[cfg(test)]
    THREAD_LOADS.with(|loads| {
        let (lex, lm) = loads.get();
        loads.set(if model { (lex, lm + 1) } else { (lex + 1, lm) });
    });
}
/// (lexicon, model) loads made by the current thread.
#[cfg(test)]
fn thread_loads() -> (u64, u64) {
    THREAD_LOADS.with(std::cell::Cell::get)
}

pub struct WindowsBenchmarkSettings {
    pub tinylm_sha256: String,
    pub colloquial_enabled: bool,
    pub cells: [(f64, f64, f64); 3],
    pub header_cells: [(f64, f64, f64); 3],
    pub levels: u32,
    pub strength: &'static str,
    pub profile: &'static str,
}
impl Engine {
    // Read the very same pairing decision and cells used when creating a job.
    pub fn windows_benchmark_settings(&self) -> Option<WindowsBenchmarkSettings> {
        let model = self.tinylm.as_ref()?;
        let colloquial = self.colloquial.is_some() && colloquial::applies(self.profile, model);
        let levels = [RerankLevel::Conservative, RerankLevel::Standard, RerankLevel::Aggressive];
        let cells = levels
            .map(|level| if colloquial { colloquial::cell(level) } else { model.params(self.profile, level) });
        Some(WindowsBenchmarkSettings {
            tinylm_sha256: model.file_sha256().to_owned(), colloquial_enabled: colloquial, cells,
            header_cells: levels.map(|level| model.params(self.profile, level)), levels: self.rerank_levels(),
            strength: match self.rerank_level { RerankLevel::Conservative=>"conservative",RerankLevel::Standard=>"standard",RerankLevel::Aggressive=>"aggressive" },
            profile: if self.profile==Profile::Chat {"chat"}else{"formal"},
        })
    }

    pub fn windows_benchmark_idle(&self) -> bool {
        self.syls.is_empty() && self.pend.iter().all(Option::is_none) && self.run.is_empty()
            && self.mixed_raw.is_empty() && self.pending_literal.is_empty() && self.drun.is_none()
            && self.cands.is_none() && self.pred.is_empty() && self.fixed.is_empty()
            && self.left.is_empty() && self.left_full.is_empty() && !self.left_cut && !self.left_fresh && self.recur.len() == 0
            && self.rerank_job.is_none() && self.learner.records().is_empty()
            && self.windows_learning_prefix.is_none()
    }
}

type UpgradedTables = (
    Option<Arc<DigitTable>>,
    Option<Option<Arc<MixedTable>>>,
    Option<Arc<EnglishTable>>,
    Option<Arc<AutoTable>>,
    Option<Arc<WordBoost>>,
);
#[derive(Clone)]
struct WeakTables {
    digit: Option<Weak<DigitTable>>,
    mixed: Option<Weak<MixedTable>>,
    en: Option<Weak<EnglishTable>>,
    auto: Option<Weak<AutoTable>>,
    word_boost: Option<Weak<WordBoost>>,
}
impl WeakTables {
    fn from_engine(engine: &Engine) -> Self {
        Self {
            digit: engine.digit_table.as_ref().map(Arc::downgrade),
            mixed: engine.mixed.as_ref().map(Arc::downgrade),
            en: engine.en_table.as_ref().map(Arc::downgrade),
            auto: engine.auto_table.as_ref().map(Arc::downgrade),
            word_boost: engine.word_boost_file.as_ref().map(Arc::downgrade),
        }
    }
    fn upgrade(&self) -> Option<UpgradedTables> {
        let digit = match &self.digit { Some(w) => Some(w.upgrade()?), None => None };
        let mixed = match &self.mixed { Some(w) => Some(w.upgrade()?), None => None };
        let en = match &self.en { Some(w) => Some(w.upgrade()?), None => None };
        let auto = match &self.auto { Some(w) => Some(w.upgrade()?), None => None };
        let word_boost = match &self.word_boost { Some(w) => Some(w.upgrade()?), None => None };
        Some((digit, Some(mixed), en, auto, word_boost))
    }
}
type CoreCache = Vec<(FileStamp, crate::WeakCore, WeakTables)>;
type LexCache = Vec<((u32, FileStamp), Weak<Lexicon>, WeakTables)>;
type LmCache = Vec<(FileStamp, Weak<Lm>)>;
type CappedCoreCache = Vec<(
    FileStamp,
    crate::WeakCore,
    Weak<Lm>,
    Weak<crate::lm::CappedCore>,
    Option<Weak<crate::reading::ReadingDecode>>,
)>;
type SessionModelCache = Vec<(
    (FileStamp, Option<String>),
    Weak<Lexicon>,
    Weak<Lm>,
    Weak<CappedLexicon>,
    Option<(Weak<DigitTable>, Weak<DigitCache>)>,
)>;

static CORE_CACHE: OnceLock<Mutex<CoreCache>> = OnceLock::new();
static LEX_CACHE: OnceLock<Mutex<LexCache>> = OnceLock::new();
static LM_CACHE: OnceLock<Mutex<LmCache>> = OnceLock::new();
static CAPPED_CORE_CACHE: OnceLock<Mutex<CappedCoreCache>> = OnceLock::new();
static SESSION_MODEL_CACHE: OnceLock<Mutex<SessionModelCache>> = OnceLock::new();

/// The main model of `path`: the copy another engine holds, else loaded from its files.
fn resident_lm(
    path: &Path, stamp: &FileStamp, profile: Profile, mode: AssetMode, usable: impl Fn(&Lm) -> bool,
) -> Result<Arc<Lm>, crate::lm::LmError> {
    let cache = || LM_CACHE.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
    let held = |(key, lm): &(FileStamp, Weak<Lm>)| if key == stamp { lm.upgrade().filter(|lm| usable(lm)) } else { None };
    if let Some(lm) = cache().iter().find_map(held) {
        return Ok(lm);
    }
    // A model without a class table beside it loads without the class term, as before (fixtures, user packages).
    // Upstream S2k: a model without its classes.sjc is a failed load, never a class-less model.
    let forced = LMIDX_BIN.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let idx = forced.as_deref().map_or(crate::lm::LmIdxFrom::Beside, crate::lm::LmIdxFrom::File);
    let loaded = Arc::new(Lm::load_indexed_for_profile_mode(path, idx, profile, mode)?);
    count_windows_load(true);
    let mut cache = cache();
    cache.retain(|entry| entry.1.strong_count() > 0 && held(entry).is_none());
    cache.push((stamp.clone(), Arc::downgrade(&loaded)));
    Ok(loaded)
}
/// Loads the main model while the lexicon is still being read; `load_lm` finds it as long as the result is held.
/// A failure is left for that load to report.
pub fn windows_preload_lm(path: &Path, profile: Profile) -> Option<Arc<Lm>> {
    let stamp = model_stamp(path).ok()?;
    resident_lm(path, &stamp, profile, WINDOWS_ASSET_MODE, |_| true).ok()
}
/// The reading table, built beside the prediction index, which takes as long.
struct ReadingAhead(Option<std::thread::JoinHandle<Result<crate::reading::ReadingDecode, LoadError>>>);
impl ReadingAhead {
    fn start(lex: &Arc<Lexicon>, data: Option<&Path>) -> Self {
        let (lex, data) = (lex.clone(), data.map(Path::to_owned));
        let build = move || load_reading_decode(&lex, &data.unwrap_or_default());
        Self(std::thread::Builder::new().name("Featherkey reading table".into()).spawn(build).ok())
    }
    fn finish(self, lex: &Lexicon, data: &Path) -> Result<crate::reading::ReadingDecode, LoadError> {
        match self.0.map(|building| building.join()) {
            Some(Ok(table)) => table,
            _ => load_reading_decode(lex, data),
        }
    }
}

/// Whether `path` is the main model `shared` was built from: the session cache knows the file under its current stamp,
/// otherwise its SHA-256 is compared once.
fn model_matches_shared(path: &Path, lm: &Arc<Lm>) -> bool {
    if path.extension().is_none_or(|x| x != "sjlm") {
        return false;
    }
    let Ok(stamp) = model_stamp(path) else { return false };
    let cached = LM_CACHE.get_or_init(Default::default).lock().ok().and_then(|cache| {
        cache.iter().find(|(key, _)| key == &stamp).and_then(|(_, weak)| weak.upgrade())
    });
    if cached.is_some_and(|cached| Arc::ptr_eq(&cached, lm)) {
        return true;
    }
    std::fs::read(path).is_ok_and(|bytes| crate::eval::sha256_hex(&bytes) == lm.sha256())
}
fn remember_lex_entry(core_stamp: FileStamp, full_stamp: (u32, FileStamp), engine: &Engine) -> Result<(), EngineError> {
    let tables = WeakTables::from_engine(engine);
    {
        let mut core_cache = CORE_CACHE.get_or_init(Default::default).lock().map_err(|_| EngineError::LoadFailed)?;
        core_cache.retain(|(k, core, _)| core.is_alive() && k != &core_stamp);
        core_cache.push((core_stamp, engine.lex.windows_weak_core(), tables.clone()));
    }
    {
        let mut lex_cache = LEX_CACHE.get_or_init(Default::default).lock().map_err(|_| EngineError::LoadFailed)?;
        lex_cache.retain(|(k, lex, _)| lex.strong_count() > 0 && k != &full_stamp);
        lex_cache.push((full_stamp, Arc::downgrade(&engine.lex), tables));
    }
    Ok(())
}
impl Engine {
    pub fn new_with_personal(
        data: &Path,
        layout: Layout,
        personal: Option<&Path>,
        packs: u32,
    ) -> Result<Engine, EngineError> {
        if packs & !PACK_ALL != 0 {
            return Err(EngineError::LoadFailed);
        }
        let core_stamp = core_resource_stamp(data, personal)?;
        let full_stamp = (packs, resource_stamp(data, packs, core_stamp.clone())?);
        {
            let mut cache = LEX_CACHE.get_or_init(Default::default).lock().map_err(|_| EngineError::LoadFailed)?;
            cache.retain(|(_, lex, _)| lex.strong_count() > 0);
            if let Some(index) = cache.iter().position(|(key, _, _)| key == &full_stamp) {
                let entry = cache.remove(index);
                if let (Some(lex), Some((digit, mixed, en, auto, word_boost))) = (entry.1.upgrade(), entry.2.upgrade()) {
                    let mut engine = Engine::with_lexicon(lex, layout);
                    engine.asset_mode = WINDOWS_ASSET_MODE;
                    engine.data_dir = Some(data.to_owned());
                    engine.windows_personal_lexicon = personal.is_some();
                    engine.windows_resident = true;
                    engine.digit_table = digit;
                    engine.mixed = mixed.flatten();
                    engine.en_table = en;
                    engine.auto_table = auto;
                    (engine.word_boost_file, engine.word_boost) = load_word_boosts(
                        data, Some((&data.join("packs"), packs)), true, word_boost.as_ref(),
                    ).map_err(|_| EngineError::LoadFailed)?;
                    cache.push(entry);
                    return Ok(engine);
                }
            }
        }
        let cached_core = {
            let mut cache = CORE_CACHE.get_or_init(Default::default).lock().map_err(|_| EngineError::LoadFailed)?;
            cache.retain(|(_, core, _)| core.is_alive());
            cache.iter().position(|(key, _, _)| key == &core_stamp).and_then(|index| {
                let entry = cache.remove(index);
                let upgraded = entry.1.upgrade().zip(entry.2.upgrade());
                if upgraded.is_some() {
                    cache.push(entry);
                }
                upgraded
            })
        };
        let engine = if let Some((core, tables)) = cached_core {
            Engine::new_with_personal_over(data, layout, personal, packs, Some(&core), Some(tables))?
        } else {
            let engine = Engine::new_with_personal_uncached(data, layout, personal, packs)?;
            count_windows_load(false);
            engine
        };
        if full_stamp.1 != resource_stamp(data, packs, core_resource_stamp(data, personal)?)? {
            return Err(EngineError::LoadFailed);
        }
        remember_lex_entry(core_stamp, full_stamp, &engine)?;
        Ok(engine)
    }
    pub fn load_lm(&mut self, path: &Path) -> Result<(), EngineError> {
        if !self.windows_resident {
            return self.load_lm_uncached(path);
        }
        self.load_lm_with_shared(path, None, false)
    }
    /// Loads `path` for a session writing in `profile`, reusing a live copy whatever styles it serves: scoring
    /// reads only the trigram table of the engine's own profile. `load_lm` keeps upstream's contract instead,
    /// where a load maps one table and leaves the other deferred, so it takes no copy that holds both.
    pub fn windows_load_lm(&mut self, path: &Path, profile: Profile) -> Result<(), EngineError> {
        self.windows_resident = true;
        self.set_profile(profile)?;
        self.load_lm_with_shared(path, None, true)
    }
    pub fn new_with_personal_shared(
        shared: &Shared, model: &Path, layout: Layout, personal: Option<&Path>, packs: u32,
    ) -> Result<Engine, EngineError> {
        if packs & !PACK_ALL != 0 || !model_matches_shared(model, &shared.lm) {
            return Err(EngineError::LoadFailed);
        }
        let mut e = if personal.is_none() {
            let core_stamp = core_resource_stamp(&shared.data_dir, None)?;
            let full_stamp = (packs, resource_stamp(&shared.data_dir, packs, core_stamp.clone())?);
            let cached_lex = {
                let mut cache = LEX_CACHE.get_or_init(Default::default).lock().map_err(|_| EngineError::LoadFailed)?;
                cache.retain(|(_, lex, _)| lex.strong_count() > 0);
                cache.iter().position(|(key, _, _)| key == &full_stamp).and_then(|index| {
                    let entry = cache.remove(index);
                    let upgraded = entry.1.upgrade().zip(entry.2.upgrade());
                    if upgraded.is_some() {
                        cache.push(entry);
                    }
                    upgraded
                })
            };
            if let Some((lex, (digit, mixed, en, auto, word_boost))) = cached_lex {
                let mut engine = Engine::with_lexicon(lex, layout);
                engine.asset_mode = shared.asset_mode;
                engine.data_dir = Some(shared.data_dir.clone());
                engine.windows_resident = true;
                engine.digit_table = digit;
                engine.mixed = mixed.flatten();
                engine.en_table = en;
                engine.auto_table = auto;
                (engine.word_boost_file, engine.word_boost) = load_word_boosts(
                    &shared.data_dir, Some((&shared.data_dir.join("packs"), packs)), true, word_boost.as_ref(),
                ).map_err(|_| EngineError::LoadFailed)?;
                engine
            } else {
                // Reuse a shared core only when it belongs to the currently stamped sources.
                // A shared engine backed by text may predate a newly published SJLX.
                let cached_mixed = {
                    let mut cache = CORE_CACHE.get_or_init(Default::default).lock().map_err(|_| EngineError::LoadFailed)?;
                    cache.retain(|(_, core, _)| core.is_alive());
                    cache.iter().find(|(k, core, _)| k == &core_stamp && core.matches(&shared.lex_core))
                        .map(|(_, _, tables)| tables.mixed.as_ref().and_then(Weak::upgrade))
                };
                if let Some(mixed) = cached_mixed {
                    // A dead weak table is regenerated by new_with_personal_over.
                    let tables = (shared.digit_table.clone(), mixed.map(Some), shared.en_table.clone(), shared.auto_table.clone(), shared.word_boost.clone());
                    let engine = Engine::new_with_personal_over(
                        &shared.data_dir, layout, None, packs, Some(&shared.lex_core), Some(tables),
                    )?;
                    if full_stamp.1 != resource_stamp(&shared.data_dir, packs, core_resource_stamp(&shared.data_dir, None)?)? {
                        return Err(EngineError::LoadFailed);
                    }
                    remember_lex_entry(core_stamp, full_stamp, &engine)?;
                    engine
                } else {
                    Engine::new_with_personal(&shared.data_dir, layout, None, packs)?
                }
            }
        } else {
            Engine::new_with_personal(&shared.data_dir, layout, personal, packs)?
        };
        e.load_lm_with_shared(model, Some(shared), true)?;
        e.set_tinylm(shared.tinylm.clone());
        if let Some(table) = &shared.colloquial {
            e.colloquial = Some(Arc::new(e.colloquial_on(table.clone())));
        }
        Ok(e)
    }
    fn load_lm_with_shared(&mut self, path: &Path, shared: Option<&Shared>, any_style: bool) -> Result<(), EngineError> {
        self.catch_up_pred();
        self.predidx_error = None;
        self.lmidx_error = None;
        if self.data_dir.is_none() {
            return Err(EngineError::LoadFailed);
        }
        // Models under other names (test fixtures) are not shared.
        if path.extension().is_none_or(|x| x != "sjlm") {
            return self.load_lm_uncached(path);
        }
        // The class pairing and side files are part of the load contract, even after another session already holds the model.
        let lm_stamp = model_stamp(path)?;
        let mut stamp = lm_stamp.clone();
        let folder = path.parent().ok_or(EngineError::LoadFailed)?;
        let index = folder.join(PREDIDX_BIN_FILE);
        let map_index = !self.windows_personal_lexicon
            && !matches!(std::fs::symlink_metadata(&index), Err(e) if e.kind() == std::io::ErrorKind::NotFound);
        if map_index {
            stamp.extend(stamp_files(vec![index])?);
        }
        // The lexicon stamp only tracks metadata. Include the checked boost
        // content so a same-size update cannot reuse a stale capped table.
        let boost_sha = self.word_boost.as_ref().map(|table| table.sha256().to_owned());
        let other = if self.profile == Profile::Chat { Profile::Formal } else { Profile::Chat };
        // Unified v1.4+ trigram.sjt3 populates both profile slots at once; only a separate
        // trigram-chat.sjt3 file needs strict per-profile isolation for upstream `load_lm`.
        let separate_chat_tri = folder.join("trigram-chat.sjt3").exists();
        let usable = |lm: &Lm| any_style || !separate_chat_tri || !lm.tri_loaded(other);
        {
            let mut cache = SESSION_MODEL_CACHE.get_or_init(Default::default).lock().map_err(|_| EngineError::LoadFailed)?;
            cache.retain(|(_, lex, lm, capped, _)| lex.strong_count() > 0 && lm.strong_count() > 0 && capped.strong_count() > 0);
            if let Some(index) = cache.iter().position(|((key, sha), lex, lm, _, _)| {
                key == &stamp && sha == &boost_sha && lex.upgrade().is_some_and(|l| Arc::ptr_eq(&l, &self.lex))
                    && lm.upgrade().is_some_and(|l| usable(&l))
            }) {
                let entry = cache.remove(index);
                if let (Some(lm), Some(capped)) = (entry.2.upgrade(), entry.3.upgrade()) {
                    // The copy may have been loaded for the other style only.
                    lm.ensure_tri(self.profile).map_err(|_| EngineError::LoadFailed)?;
                    self.invalidate();
                    self.lm = Some(LmState { lm, capped });
                    self.set_tinylm(None);
                    self.digit_cache = entry.4.as_ref().and_then(|(table, dc)| {
                        let table = table.upgrade()?;
                        let dc = dc.upgrade()?;
                        self.digit_table.as_ref().is_some_and(|own| Arc::ptr_eq(own, &table)).then_some(dc)
                    });
                    self.en_words = None;
                    self.en_cache();
                    self.digit_env();
                    cache.push(entry);
                    return Ok(());
                }
            }
        }
        let lm = if let Some(shared) = shared {
            shared.lm.clone()
        } else {
            resident_lm(path, &lm_stamp, self.profile, self.asset_mode, usable).map_err(|e| {
                if let crate::lm::LmError::Index(kind) = e { self.lmidx_error = Some(kind); }
                EngineError::LoadFailed
            })?
        };
        // Only pass `shared` into `install_lm` when both engines share the same lexicon core,
        // so a personal dictionary with single-syllable rows never reuses a non-personal reading table.
        // Mapped cores are reused through the file-stamped cache below.
        if let Some(shared) = shared.filter(|s| s.lex_core.same_core(&self.lex)
            && !map_index && s.capped_core.index_source() == "text") {
            self.install_lm_with_index(lm.clone(), Some(shared), Some(folder))?;
        } else {
            let reused_core = {
                let mut cache = CAPPED_CORE_CACHE.get_or_init(Default::default).lock().map_err(|_| EngineError::LoadFailed)?;
                cache.retain(|(_, core, clm, capped_core, _)| {
                    core.is_alive() && clm.strong_count() > 0 && capped_core.strong_count() > 0
                });
                cache.iter().find_map(|(key, core, clm, capped_core, reading)| {
                    if key != &stamp || !core.matches(&self.lex) {
                        return None;
                    }
                    let clm = clm.upgrade()?;
                    if !Arc::ptr_eq(&clm, &lm) {
                        return None;
                    }
                    let capped_core = capped_core.upgrade()?;
                    let reading = reading.as_ref().and_then(Weak::upgrade);
                    Some((capped_core, reading))
                })
            };
            if let Some((capped_core, reading)) = reused_core {
                let dir = self.data_dir.clone().ok_or(EngineError::LoadFailed)?;
                let temp_shared = Shared {
                    data_dir: dir,
                    asset_mode: self.asset_mode,
                    lex_core: Arc::new(self.lex.core_view()),
                    capped_core,
                    lm: lm.clone(),
                    tinylm: None,
                    colloquial: None,
                    reading,
                    src_pack_single: false,
                    digit_table: None,
                    en_table: None,
                    auto_table: None,
                    word_boost: self.word_boost_file.clone(),
                };
                self.install_lm_with_index(lm.clone(), Some(&temp_shared), Some(folder))?;
            } else {
                self.install_lm_with_index(lm.clone(), None, Some(folder))?;
            }
        }
        // A downloaded set (outside the data folder) whose index was missing or stale: write one for the next load.
        if !self.windows_personal_lexicon && self.predidx_source() == "text" {
            if let Some(data) = self.data_dir.as_deref().filter(|data| !folder.starts_with(data)) {
                windows_refresh_index(data, path);
            }
        }
        let state = self.lm.as_ref().unwrap();
        {
            let mut cache = LM_CACHE.get_or_init(Default::default).lock().map_err(|_| EngineError::LoadFailed)?;
            cache.retain(|(key, clm)| clm.strong_count() > 0 && key != &lm_stamp);
            cache.push((lm_stamp, Arc::downgrade(&state.lm)));
        }
        {
            let base_reading = (!self.lex.layer_has_single()).then(|| state.capped.reading_table().map(Arc::downgrade)).flatten();
            let mut cache = CAPPED_CORE_CACHE.get_or_init(Default::default).lock().map_err(|_| EngineError::LoadFailed)?;
            cache.retain(|(_, core, clm, capped_core, _)| {
                core.is_alive() && clm.strong_count() > 0 && capped_core.strong_count() > 0
            });
            if let Some(existing) = cache.iter_mut().find(|(key, core, clm, _, _)| {
                key == &stamp && core.matches(&self.lex) && clm.upgrade().is_some_and(|l| Arc::ptr_eq(&l, &state.lm))
            }) {
                if existing.4.as_ref().and_then(Weak::upgrade).is_none() && base_reading.is_some() {
                    existing.4 = base_reading;
                }
            } else {
                cache.push((
                    stamp.clone(),
                    self.lex.windows_weak_core(),
                    Arc::downgrade(&state.lm),
                    Arc::downgrade(state.capped.core()),
                    base_reading,
                ));
            }
        }
        {
            let digits = self.digit_table.as_ref().zip(self.digit_cache.as_ref()).map(|(t, d)| (Arc::downgrade(t), Arc::downgrade(d)));
            let mut cache = SESSION_MODEL_CACHE.get_or_init(Default::default).lock().map_err(|_| EngineError::LoadFailed)?;
            cache.retain(|((key, sha), lex, clm, capped, _)| {
                lex.strong_count() > 0 && clm.strong_count() > 0 && capped.strong_count() > 0
                    && !(key == &stamp && sha == &boost_sha && lex.upgrade().is_some_and(|l| Arc::ptr_eq(&l, &self.lex)))
            });
            cache.push(((stamp, boost_sha), Arc::downgrade(&self.lex), Arc::downgrade(&state.lm), Arc::downgrade(&state.capped), digits));
        }
        Ok(())
    }
    /// Whether two engines use the same digit tables (tests).
    #[doc(hidden)]
    pub fn windows_shares_digit_cache(&self, other: &Engine) -> bool {
        self.digit_cache.as_ref().zip(other.digit_cache.as_ref()).is_some_and(|(a, b)| Arc::ptr_eq(a, b))
    }
}

/// Read-only word checks share the same immutable resources as input sessions.
/// The base lexicon excludes personal additions and LM vocabulary expansion.
pub fn windows_base_lexicon(data:&Path)->Result<Arc<Lexicon>,EngineError> {
    Ok(Engine::new_with_personal(data,Layout::Standard,None,PACK_ALL)?.lex.clone())
}
pub fn windows_model_contains(data:&Path,path:&Path,word:&str)->Result<bool,EngineError> {
    let mut engine=Engine::new_with_personal(data,Layout::Standard,None,PACK_ALL)?;
    engine.load_lm(path)?;
    Ok(engine.lm.as_ref().is_some_and(|state|state.lm.count(word)>0))
}
