//! Package verification and parallel file staging into a new version folder.
use super::{current_binaries, digest, models, progress, Result};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicUsize, Ordering},
        Mutex,
    },
};

const REQUIRED_FILES: &[&str] = &[
    "x64/Featherkey.dll",
    "x86/Featherkey.dll",
    "ui/Featherkey.UI.exe",
    // The built-in model set of MODEL-SOURCES.json comes with the offline installer or is
    // downloaded (models.rs); the index this build derived from it always ships.
    "MODEL-SOURCES.json",
    "data/models/builtin/predidx-core.sjpi",
    // Optional to the core (a missing file silently turns its feature off), so the package must
    // carry them, as upstream's check-app requires the image and digits.tsv.
    "data/lexicon-core.sjlx",
    "data/digits.tsv",
    "data/english.tsv",
    "data/english-auto.sjea",
    "data/packs/acg-add.tsv",
    "data/packs/quotes-add.tsv",
    "data/packs/it-add.tsv",
    "data/packs/beauty-add.tsv",
    "data/packs/meme-add.tsv",
    "data/packs/medical-add.tsv",
    "data/packs/medical-boost.tsv",
    "data/packs/astro-add.tsv",
    "data/packs/astro-boost.tsv",
    "data/packs/acgmeme-add.tsv",
    "data/mixed-words.tsv",
    "tools/featherkey-manager.exe",
    "tools/featherkey-core.exe",
    "安裝輕羽注音.exe",
    // Copied beside the installed versions as launchers.
    "scripts/settings.cmd",
    "scripts/uninstall.cmd",
];

pub(super) fn worker_count(items: usize) -> usize {
    std::thread::available_parallelism()
        .map(usize::from)
        .unwrap_or(4)
        .clamp(1, 8)
        .min(items.max(1))
}

/// `name  hash` lines of a SHA256SUMS.txt as name -> hash; empty when it cannot be read.
pub(super) fn sums(folder: &Path) -> HashMap<String, String> {
    fs::read_to_string(folder.join("SHA256SUMS.txt"))
        .unwrap_or_default()
        .lines()
        .filter_map(|line| {
            line.split_once("  ")
                .map(|(hash, name)| (name.to_owned(), hash.to_owned()))
        })
        .collect()
}

/// The package's data files that the current install already has with the same SHA-256 (most of them between versions):
/// name -> (installed file, hash). Linking them instead of copying lets an old version's core, still running for an App
/// that holds the old DLL, share the mapped lexicon and index pages with the new one, and saves the disk space.
pub(super) fn unchanged_data(
    package: &Path,
    installed: Option<&Path>,
) -> HashMap<String, (PathBuf, String)> {
    let Some(installed) = installed else {
        return Default::default();
    };
    let previous = sums(installed);
    sums(package)
        .into_iter()
        .filter(|(name, hash)| {
            (name.starts_with("data/") || name.starts_with("data\\"))
                && previous.get(name) == Some(hash)
        })
        .map(|(name, hash)| (installed.join(&name), name, hash))
        .filter(|(path, _, _)| path.is_file())
        .map(|(path, name, hash)| (name, (path, hash)))
        .collect()
}

/// Hard-links `previous` to `destination` when it still has `hash`; false (and nothing left behind) otherwise.
pub(super) fn linked_copy(previous: &Path, destination: &Path, hash: &str) -> bool {
    if fs::hard_link(previous, destination).is_err() {
        return false;
    }
    if digest(destination).is_ok_and(|actual| actual == hash) {
        return true;
    }
    let _ = fs::remove_file(destination);
    false
}

fn parse_manifest(package: &Path) -> Result<Vec<(PathBuf, String, String)>> {
    let manifest = fs::read_to_string(package.join("SHA256SUMS.txt"))?;
    let mut items = Vec::new();
    for line in manifest.lines() {
        let (hash, name) = line.split_once("  ").ok_or("校驗清單格式有誤。")?;
        let relative = PathBuf::from(name);
        if relative.is_absolute()
            || relative
                .components()
                .any(|p| !matches!(p, std::path::Component::Normal(_)))
        {
            return Err("安裝包含有不合法的路徑。".into());
        }
        items.push((relative, hash.to_owned(), name.to_owned()));
    }
    Ok(items)
}

fn verify_hashes(package: &Path, items: &[(PathBuf, String, String)]) -> Result<()> {
    let next = AtomicUsize::new(0);
    let failed: Mutex<Option<String>> = Mutex::new(None);
    let workers = worker_count(items.len());
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| loop {
                if failed.lock().unwrap().is_some() {
                    break;
                }
                let index = next.fetch_add(1, Ordering::Relaxed);
                let Some((relative, hash, name)) = items.get(index) else {
                    break;
                };
                match digest(&package.join(relative)) {
                    Ok(actual) if actual == *hash => {}
                    Ok(_) => {
                        let mut slot = failed.lock().unwrap();
                        if slot.is_none() {
                            *slot = Some(format!("安裝包檔案校驗失敗：{name}"));
                        }
                        break;
                    }
                    Err(error) => {
                        let mut slot = failed.lock().unwrap();
                        if slot.is_none() {
                            *slot = Some(error.to_string());
                        }
                        break;
                    }
                }
            });
        }
    });
    if let Some(error) = failed.into_inner().unwrap() {
        return Err(error.into());
    }
    Ok(())
}

pub(super) fn verified_package_with_hashes(
    package: &Path,
) -> Result<(Vec<PathBuf>, HashMap<PathBuf, String>)> {
    let items = parse_manifest(package)?;
    verify_hashes(package, &items)?;
    let listed: Vec<PathBuf> = items.iter().map(|(r, _, _)| r.clone()).collect();
    let hashes: HashMap<PathBuf, String> = items.into_iter().map(|(r, h, _)| (r, h)).collect();
    for required in REQUIRED_FILES {
        if !hashes.contains_key(Path::new(required)) {
            return Err(format!("安裝包缺少 {required}").into());
        }
    }
    if listed
        .iter()
        .any(|p| p.starts_with("data/models") && !p.starts_with("data/models/builtin/"))
    {
        return Err("安裝包只內建一套模型；其他配套由使用者另行取得。".into());
    }
    models::check_package(&listed, &models::listed(package)?)?;
    Ok((listed, hashes))
}

pub(super) fn stage_files(package: &Path, entries: &[PathBuf], binaries: &Path) -> Result<()> {
    progress::step("Copy", "started", "");
    let unchanged = unchanged_data(package, current_binaries().ok().flatten().as_deref());
    let mut dirs = HashSet::new();
    for relative in entries {
        if let Some(parent) = binaries.join(relative).parent() {
            if dirs.insert(parent.to_owned()) {
                fs::create_dir_all(parent)?;
            }
        }
    }
    let next = AtomicUsize::new(0);
    let completed = AtomicUsize::new(0);
    let failed: Mutex<Option<String>> = Mutex::new(None);
    let workers = worker_count(entries.len());
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| loop {
                if failed.lock().unwrap().is_some() {
                    break;
                }
                let index = next.fetch_add(1, Ordering::Relaxed);
                let Some(relative) = entries.get(index) else {
                    break;
                };
                let destination = binaries.join(relative);
                let linked = unchanged
                    .get(&*relative.to_string_lossy())
                    .is_some_and(|(previous, hash)| linked_copy(previous, &destination, hash));
                if !linked {
                    if let Err(error) = fs::copy(package.join(relative), &destination) {
                        let mut slot = failed.lock().unwrap();
                        if slot.is_none() {
                            *slot = Some(error.to_string());
                        }
                        break;
                    }
                }
                let done = completed.fetch_add(1, Ordering::Relaxed) + 1;
                if done.is_multiple_of(15) || done == entries.len() {
                    progress::count("Copy", done, entries.len());
                }
            });
        }
    });
    if let Some(error) = failed.into_inner().unwrap() {
        return Err(error.into());
    }
    fs::copy(
        package.join("SHA256SUMS.txt"),
        binaries.join("SHA256SUMS.txt"),
    )?;
    progress::step("Copy", "succeeded", "");
    Ok(())
}
