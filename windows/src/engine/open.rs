//! Building an engine: in the resident core, in this process, or from the immutable parts of a live one.
use super::*;

#[derive(Clone, PartialEq, Eq)]
pub(super) struct ModelStamp {
    path: PathBuf,
    files: [Option<(u64, u64)>; 7],
}
impl ModelStamp {
    fn read(path: PathBuf) -> Self {
        let stamp = |p: &Path| {
            std::fs::metadata(p)
                .ok()
                .map(|m| (m.file_size(), m.last_write_time()))
        };
        let [classes, kn, trigram, chat, tiny, colloquial] = [
            "classes.sjc",
            "kn.sjkn",
            "trigram.sjt3",
            "trigram-chat.sjt3",
            "tinylm.sjtl",
            "colloquial.sjlm",
        ]
        .map(|name| stamp(&path.with_file_name(name)));
        let files = [stamp(&path), classes, kn, trigram, chat, tiny, colloquial];
        Self { path, files }
    }
}
pub(crate) struct SharedModel {
    handle: *mut ShanjieShared,
    model: ModelStamp,
}
// §5.4: only the immutable shared parts cross threads. No operation borrows the source engine.
// SAFETY: the shared parts are immutable and reference counted by the core.
unsafe impl Send for SharedModel {}
// SAFETY: no operation mutates the shared parts through this handle.
unsafe impl Sync for SharedModel {}
impl Drop for SharedModel {
    fn drop(&mut self) {
        // SAFETY: the handle came from `shanjie_engine_share` and is freed only here.
        unsafe { shanjie_shared_free(self.handle) }
    }
}
pub(crate) enum BuildSource {
    Local(SharedModel),
    Remote(String),
}

impl Engine {
    /// An engine in the resident core (SHANJIE_CORE_LOCAL: in this process instead).
    pub fn open(data: &Path, config: &crate::broker::Config) -> Option<Self> {
        Self::open_reusing(data, config, None)
    }
    pub(crate) fn open_reusing(
        data: &Path,
        config: &crate::broker::Config,
        source: Option<BuildSource>,
    ) -> Option<Self> {
        if std::env::var_os("SHANJIE_CORE_LOCAL").is_some() {
            return Self::open_local_reusing(
                data,
                config,
                match &source {
                    Some(BuildSource::Local(shared)) => Some(shared),
                    _ => None,
                },
            );
        }
        let remote = crate::broker::Client::open(
            data,
            config.clone(),
            match source {
                Some(BuildSource::Remote(id)) => Some(id),
                _ => None,
            },
        )?;
        let mut engine = Self::default();
        engine.remote = Some(remote);
        Some(engine)
    }
    pub(crate) fn build_source(&self) -> Option<BuildSource> {
        if let Some(client) = &self.remote {
            return Some(BuildSource::Remote(client.id().to_owned()));
        }
        self.share_local().map(BuildSource::Local)
    }
    pub(crate) fn share_local(&self) -> Option<SharedModel> {
        let model = self.model.as_ref()?.clone();
        let mut handle = ptr::null_mut();
        // SAFETY: `self.handle` is a live engine owned exclusively by `self`, and the output slot is exclusive.
        (unsafe { shanjie_engine_share(self.handle, &mut handle) } == 0)
            .then_some(SharedModel { handle, model })
    }
    /// Builds the engine in this process, in the order of upstream's Shell.build(): a failing side
    /// model only turns its feature off, as there.
    pub fn open_local(data: &Path, config: &crate::broker::Config) -> Option<Self> {
        Self::open_local_reusing(data, config, None)
    }
    pub(crate) fn open_local_reusing(
        data: &Path,
        config: &crate::broker::Config,
        source: Option<&SharedModel>,
    ) -> Option<Self> {
        let model = ModelStamp::read(crate::model_store::resolve(data, &config.model));
        let mut e = Self::default();
        let folder = crate::profile::folder();
        let personal = folder.join(&config.dictionary);
        if config.dictionary != "dictionary.tsv" && !personal.exists() {
            return None;
        }
        let personal =
            (personal.exists() && personal.metadata().ok()?.len() != 0).then_some(personal);
        // SAFETY: each handle is live and each string outlives the call that borrows it; the output slots are exclusive.
        unsafe {
            if let Some(source) = source.filter(|s| {
                s.model == model && model.path.extension().is_some_and(|ext| ext == "sjlm")
            }) {
                e.handle = windows_engine_new_shared(
                    &*source.handle,
                    &model.path,
                    personal.as_deref(),
                    config.packs(),
                )?;
            } else {
                // The model needs nothing from the lexicon, so both are read at once.
                let (path, ranking) = (model.path.clone(), config.ranking);
                let ahead = std::thread::Builder::new()
                    .name("Featherkey model".into())
                    .spawn(move || windows_preload_model(&path, ranking));
                let dictionary = match personal.as_deref() {
                    Some(path) => Some(CString::new(path.to_str()?).ok()?),
                    None => None,
                };
                if shanjie_windows_engine_new(
                    CString::new(data.to_str()?).ok()?.as_ptr(),
                    dictionary.as_ref().map_or(ptr::null(), |d| d.as_ptr()),
                    config.packs(),
                    &mut e.handle,
                ) != 0
                {
                    return None;
                }
                let _ahead = ahead.ok().and_then(|loading| loading.join().ok());
                if !windows_engine_load_lm(&mut *e.handle, &model.path, config.ranking) {
                    return None;
                }
                let side =
                    |name: &str| CString::new(model.path.with_file_name(name).to_str()?).ok();
                // Missing or failed: the n-gram alone. 常談 only serves the small model's rerank.
                if side("tinylm.sjtl")
                    .is_some_and(|t| shanjie_engine_load_tinylm(e.handle, t.as_ptr()) == 0)
                {
                    if let Some(table) = side("colloquial.sjlm") {
                        shanjie_engine_load_colloquial(e.handle, table.as_ptr());
                    }
                }
            }
            // A new engine starts with the core's defaults, so every switch is sent each time.
            e.operation(|h, o| shanjie_engine_set_prediction(h, config.prediction as u32, o))?;
            e.operation(|h, o| shanjie_engine_set_abbreviation(h, config.abbreviation as u32, o))?;
            e.operation(|h, o| shanjie_engine_set_fuzzy(h, config.fuzzy, o))?;
            e.operation(|h, o| shanjie_engine_set_tone3(h, config.tone3 as u32, o))?;
            e.operation(|h, o| shanjie_engine_set_rerank(h, config.rerank as u32, o))?;
            e.operation(|h, o| shanjie_engine_set_rerank_level(h, config.rerank_level, o))?;
            e.operation(|h, o| shanjie_engine_set_profile(h, config.ranking, o))?;
            // Both key schemes expand a vertical list into 3 columns on Windows.
            e.operation(|h, o| shanjie_engine_set_key_scheme(h, config.key_scheme, o))?;
            e.operation(|h, o| shanjie_engine_set_vertical_expand(h, 1, o))?;
            e.apply_english_writings(&folder, &config.english_writings);
            if config.learning {
                let owner = folder.to_str()?.to_uppercase().replace('\\', "_");
                let name = format!("Local\\ShanjieLearning-{owner}");
                e.mutex =
                    Some(CreateMutexW(None, false, PCWSTR(crate::wide(&name).as_ptr())).ok()?);
                e.folder = folder;
                if !e.begin(250) {
                    return None;
                }
                let result = shanjie_engine_set_learning(e.handle, 1);
                e.end();
                if result != 0 {
                    return None;
                }
            }
        }
        e.model = Some(model);
        Some(e)
    }
}
