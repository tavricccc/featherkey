/// The refusals of a model folder's `predidx-core.sjpi` that mean it was built for other inputs (another lexicon,
/// model, capping or derivation), which an app update causes; a damaged file is still a failed load.
fn windows_stale_index(error: crate::predidx::PredidxError) -> bool {
    use crate::predidx::PredidxError::*;
    matches!(
        error,
        DeriveVersion | UnseenCeil | ZeroLexHash | LexHash | LmHash
    )
}
/// Builds `predidx-core.sjpi` beside `model` once per process on a background thread, replacing the file
/// atomically; the next load maps it. Failures leave the in-memory tables, as before.
fn windows_refresh_index(data: &std::path::Path, model: &std::path::Path) {
    static STARTED: Mutex<Vec<std::path::PathBuf>> = Mutex::new(Vec::new());
    let index = model.with_file_name(crate::predidx::FILE);
    {
        let Ok(mut started) = STARTED.lock() else {
            return;
        };
        if started.contains(&index) {
            return;
        }
        started.push(index.clone());
    }
    let (data, model) = (data.to_owned(), model.to_owned());
    let _ = std::thread::Builder::new()
        .name("Featherkey prediction index".into())
        .spawn(move || {
            if let Ok(image) = crate::predidx::build_image(&data, &model) {
                let _ = crate::lexbin::write_atomic(&index, &image);
            }
        });
}
/// Loads a mapped personal core's capped core and prediction index from the personal cache, writing the file first when
/// it is missing or was built for another model or capping. Any failure leaves the tables in memory, as for a
/// core built from the text.
fn windows_load_personal_capped_core(
    view: &Lexicon,
    data_dir: &std::path::Path,
    lm: &Lm,
    demote: Option<&Demote>,
    mode: AssetMode,
) -> Result<crate::lm::CappedCore, Option<crate::predidx::PredidxError>> {
    let base = Arc::new(view.core_view());
    if let Some(path) = crate::windows_personal_index_path(view, lm.sha256()) {
        if let Ok(mut mapped) = crate::predidx::open_mode(&path, base.clone(), lm, demote, mode) {
            if let Ok(cap) = stream_curated_word_bits(&base, data_dir, true) {
                mapped.set_curated(&cap);
                return Ok(mapped);
            }
        }
        let capped = capped_core_streamed(view, data_dir, lm, demote).map_err(|_| None)?;
        let bind = crate::predidx::Bind::of(&base, lm);
        let image = crate::predidx::encode(
            &capped,
            &capped.index_core(base.clone(), lm),
            &bind,
            crate::predidx::TOOL,
        );
        if crate::lexbin::write_atomic(&path, &image).is_ok() {
            drop(image);
            if let Ok(mut mapped) = crate::predidx::open_mode(&path, base.clone(), lm, demote, mode)
            {
                if let Ok(cap) = stream_curated_word_bits(&base, data_dir, true) {
                    mapped.set_curated(&cap);
                    return Ok(mapped);
                }
            } else {
                let _ = std::fs::remove_file(&path);
            }
        }
        return Ok(capped);
    }
    capped_core_streamed(view, data_dir, lm, demote).map_err(|_| None)
}

impl Engine {
    fn windows_load_capped_core(
        &self,
        data_dir: &std::path::Path,
        index_dir: Option<&std::path::Path>,
        lm: &Lm,
        demote: Option<&Demote>,
    ) -> Result<crate::lm::CappedCore, Option<crate::predidx::PredidxError>> {
        let view = self.lex.core_view();
        let mode = self.asset_mode;
        if self.windows_personal_lexicon {
            return windows_load_personal_capped_core(&view, data_dir, lm, demote, self.asset_mode);
        }
        let Some(model_dir) = index_dir.filter(|d| *d != data_dir) else {
            return load_capped_core_mode(&view, data_dir, lm, demote, self.asset_mode);
        };
        let forced = PREDIDX_BIN
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        if forced.is_some() {
            return load_capped_core_mode(&view, data_dir, lm, demote, self.asset_mode);
        }
        let path = model_dir.join(PREDIDX_BIN_FILE);
        if matches!(
            std::fs::symlink_metadata(&path),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound
        ) {
            return load_capped_core_mode(&view, data_dir, lm, demote, self.asset_mode);
        }
        let base = Arc::new(view.core_view());
        match crate::predidx::open_mode(&path, base.clone(), lm, demote, mode) {
            Ok(mut mapped) => {
                let cap = stream_curated_word_bits(&base, data_dir, true).map_err(|_| None)?;
                mapped.set_curated(&cap);
                Ok(mapped)
            }
            Err(e) if windows_stale_index(e) => {
                capped_core_streamed(&view, data_dir, lm, demote).map_err(|_| None)
            }
            Err(e) => Err(Some(e)),
        }
    }
}
