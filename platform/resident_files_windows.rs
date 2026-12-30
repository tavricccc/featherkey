/// Every Windows engine maps the bundled files whole. Upstream's default reads them in blocks to keep the resident set
/// small; here that doubled the core's CPU time and p95 latency per key and used more private memory.
const WINDOWS_ASSET_MODE: AssetMode = AssetMode::SpeedFirst;

type FileStamp = Vec<(std::path::PathBuf, u64, Option<std::time::SystemTime>)>;
/// The main model with the files that load with it (`Lm::load` reads them beside it).
fn model_stamp(path: &Path) -> Result<FileStamp, EngineError> {
    let folder = path.parent().ok_or(EngineError::LoadFailed)?;
    let mut paths = vec![path.to_owned()];
    if folder.join("classes.sjc").exists() {
        paths.push(folder.join("classes.sjc"));
    }
    for side in ["kn.sjkn", "trigram.sjt3", "trigram-chat.sjt3"].map(|name| folder.join(name)) {
        if side.exists() {
            paths.push(side);
        }
    }
    stamp_files(paths)
}
fn stamp_files(paths: Vec<std::path::PathBuf>) -> Result<FileStamp, EngineError> {
    paths
        .into_iter()
        .map(|p| {
            let m = std::fs::metadata(&p).map_err(|_| EngineError::LoadFailed)?;
            Ok((p, m.len(), m.modified().ok()))
        })
        .collect()
}
fn core_resource_stamp(data: &Path, personal: Option<&Path>) -> Result<FileStamp, EngineError> {
    let mut paths: Vec<_> = [
        "bopomola-data.txt",
        "overlay-add.tsv",
        "sandhi-add.tsv",
        "names-add.tsv",
        "demote.tsv",
        "variant-order.tsv",
        "rerank-protect.tsv",
        "std-exempt.tsv",
    ]
    .iter()
    .map(|name| data.join(name))
    .collect();
    if let Some(p) = personal {
        paths.push(p.to_owned());
    }
    // Optional like the pack: present files are part of the key, a missing one is not an error.
    for name in [
        "digits.tsv",
        "mixed-words.tsv",
        "english-next.tsv",
        "english.tsv",
        ENGAUTO_BIN_FILE,
        WORD_BOOST_FILE,
    ] {
        let file = data.join(name);
        if file.is_file() {
            paths.push(file);
        }
    }
    let mut stamp = stamp_files(paths)?;
    let image = data.join(LEXICON_BIN_FILE);
    match std::fs::symlink_metadata(&image) {
        Ok(_) => {
            // Identify real targets as well as the lookup paths. A development
            // symlink can be retargeted while its former target is still mapped.
            let mut targets = Vec::new();
            for (i, name) in crate::lexbin::SOURCES.into_iter().enumerate() {
                let p = data.join(name);
                if i < crate::lexbin::REQUIRED_SOURCES || p.exists() {
                    targets.push(p.canonicalize().map_err(|_| EngineError::LoadFailed)?);
                }
            }
            targets.push(image.canonicalize().map_err(|_| EngineError::LoadFailed)?);
            stamp.extend(stamp_files(targets)?);
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return Err(EngineError::LoadFailed),
    }
    Ok(stamp)
}
fn resource_stamp(data: &Path, packs: u32, mut stamp: FileStamp) -> Result<FileStamp, EngineError> {
    let mut pack_paths = Vec::new();
    // A missing pack file contributes nothing, so it is absent from the stamp rather than an error.
    for (flag, name) in PACK_FILES {
        let pack = data.join("packs").join(name);
        if packs & flag != 0 && pack.is_file() {
            pack_paths.push(pack);
        }
    }
    stamp.extend(stamp_files(pack_paths)?);
    Ok(stamp)
}
