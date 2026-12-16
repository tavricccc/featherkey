//! Moves the user's data of a build from before the rename (`Shanjie`) to `Featherkey`.
//! 善解輸入法 itself keeps its data in the same `Shanjie` folder, so only the names those builds
//! wrote are ours to move; everything else there stays.
use crate::{
    brand,
    profile::{Document, CONFIRMED_WORDS},
};
use std::{
    ffi::OsStr,
    fs, io,
    os::windows::fs::MetadataExt,
    path::{Component, Path, PathBuf},
};

const REPARSE_POINT: u32 = 0x400;
const OWN: [&str; 18] = [
    "learning.tsv",
    "learning.tsv.tmp",
    "learning.tsv.corrupt",
    "learning.epoch",
    CONFIRMED_WORDS,
    shanjie_core::engine::WINDOWS_PERSONAL_CACHE,
    "dictionary.tsv",
    "quick-setup.txt",
    "model-retired.txt",
    "update-channel.txt",
    "update-auto.txt",
    "update-notice.txt",
    "updates",
    "Models",
    "InputDiagnostics",
    "installer-logs",
    "Logs",
    ".deleted_files",
];
/// The settings with their backups, and the personal files named by content hash.
const OWN_PREFIXES: [&str; 3] = ["profile.ini", "dictionary-", "english-writings-"];

fn is_own(name: &OsStr, dictionaries: &[String]) -> bool {
    let name = name.to_string_lossy();
    OWN.iter().any(|own| name.eq_ignore_ascii_case(own))
        || OWN_PREFIXES.iter().any(|prefix| name.starts_with(prefix))
        || dictionaries
            .iter()
            .any(|own| name.eq_ignore_ascii_case(own))
}

/// The dictionary a profile names: early builds let the user pick any file name in the folder.
fn named_dictionary(folder: &Path) -> Option<String> {
    let text = fs::read_to_string(folder.join("profile.ini")).ok()?;
    let name = Document::parse(&text)
        .ok()?
        .get("input", "dictionary", "")
        .to_owned();
    let mut parts = Path::new(&name).components();
    let plain = matches!(
        (parts.next(), parts.next()),
        (Some(Component::Normal(_)), None)
    );
    (plain && name.ends_with(".tsv")).then_some(name)
}

/// Moves our data under `local` and returns the folder to use. A folder holding only our data moves
/// whole when it can, keeping everything together; while an old process still holds a file in it,
/// this process keeps using the old folder and a later start tries again. When the new folder
/// already exists, or 善解輸入法 shares the old one, each entry the new folder lacks moves on its own.
pub(crate) fn adopt(local: &Path) -> PathBuf {
    let new = local.join(brand::FOLDER);
    let old = local.join(brand::LEGACY_FOLDER);
    let Ok(metadata) = fs::symlink_metadata(&old) else {
        return new;
    };
    // Never follow a reparse point; a link is not ours to move.
    if !metadata.is_dir() || metadata.file_attributes() & REPARSE_POINT != 0 {
        return new;
    }
    let names = match entry_names(&old) {
        Ok(names) => names,
        Err(error) => {
            log(&error);
            return new;
        }
    };
    let dictionaries: Vec<_> = [&old, &new]
        .into_iter()
        .filter_map(|folder| named_dictionary(folder))
        .collect();
    let (own, others): (Vec<_>, Vec<_>) = names
        .into_iter()
        .partition(|name| is_own(name, &dictionaries));
    if own.is_empty() {
        return new;
    }
    if others.is_empty() && !new.exists() {
        return match fs::rename(&old, &new) {
            Ok(()) => new,
            Err(error) => {
                log(&error);
                old
            }
        };
    }
    if let Err(error) = fs::create_dir_all(&new) {
        log(&error);
        return old;
    }
    for name in own {
        let destination = new.join(&name);
        if destination.exists() {
            continue;
        }
        match fs::rename(old.join(&name), &destination) {
            // Another process starting at the same time moved it first.
            Err(error) if error.kind() != io::ErrorKind::NotFound => log(&error),
            _ => (),
        }
    }
    // Succeeds only when nothing is left in it.
    let _ = fs::remove_dir(&old);
    new
}

fn entry_names(folder: &Path) -> io::Result<Vec<std::ffi::OsString>> {
    fs::read_dir(folder)?
        .map(|entry| Ok(entry?.file_name()))
        .collect()
}

fn log(error: &io::Error) {
    crate::runtime_log::io("profile.adopt_legacy", error);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folders(name: &str) -> (PathBuf, PathBuf, PathBuf) {
        let local = std::env::temp_dir().join(format!("shanjie-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&local);
        let (old, new) = (local.join("Shanjie"), local.join("Featherkey"));
        fs::create_dir_all(&old).unwrap();
        (local, old, new)
    }
    /// What 善解輸入法 1.x for Windows keeps in the folder.
    fn write_official(old: &Path) {
        fs::create_dir_all(old.join("learning")).unwrap();
        for name in ["host.lock", "learning/learning.tsv", "shuangpin-custom.dat"] {
            fs::write(old.join(name), "official").unwrap();
        }
    }
    fn assert_official_kept(old: &Path, new: &Path) {
        for name in ["host.lock", "learning/learning.tsv", "shuangpin-custom.dat"] {
            assert_eq!(
                fs::read_to_string(old.join(name)).unwrap(),
                "official",
                "{name}"
            );
            assert!(!new.join(name).exists(), "{name}");
        }
    }

    #[test]
    fn legacy_data_folder_moves_whole_or_merges_into_an_existing_one() {
        let (local, old, new) = folders("adopt");
        fs::create_dir_all(old.join("Models/m")).unwrap();
        fs::write(old.join("learning.tsv"), "learned").unwrap();
        assert_eq!(adopt(&local), new);
        assert!(!old.exists());
        assert_eq!(
            fs::read_to_string(new.join("learning.tsv")).unwrap(),
            "learned"
        );
        assert!(new.join("Models/m").is_dir());

        // Another process created the new folder first: what it lacks moves, what it has stays.
        fs::create_dir_all(&old).unwrap();
        fs::write(old.join("learning.tsv"), "stale").unwrap();
        fs::write(old.join("dictionary-1.tsv"), "words").unwrap();
        assert_eq!(adopt(&local), new);
        assert_eq!(
            fs::read_to_string(new.join("learning.tsv")).unwrap(),
            "learned"
        );
        assert_eq!(
            fs::read_to_string(new.join("dictionary-1.tsv")).unwrap(),
            "words"
        );
        assert!(old.join("learning.tsv").exists());

        fs::remove_dir_all(&local).unwrap();
        assert_eq!(adopt(&local), new);
        assert!(!new.exists());
    }

    #[test]
    fn official_shanjie_data_stays_where_it_is() {
        let (local, old, new) = folders("adopt-official");
        write_official(&old);
        assert_eq!(adopt(&local), new);
        assert!(!new.exists());
        // The same once our folder exists.
        fs::create_dir_all(&new).unwrap();
        assert_eq!(adopt(&local), new);
        assert_official_kept(&old, &new);
        fs::remove_dir_all(&local).unwrap();
    }

    #[test]
    fn only_our_data_leaves_a_folder_shared_with_official_shanjie() {
        let (local, old, new) = folders("adopt-shared");
        write_official(&old);
        let profile = "[profile]\nschema=5\n[input]\ndictionary=mine.tsv\n";
        fs::write(old.join("profile.ini"), profile).unwrap();
        for name in [
            "mine.tsv",
            "profile.ini.schema2.bak",
            "learning.tsv",
            "update-channel.txt",
        ] {
            fs::write(old.join(name), "ours").unwrap();
        }
        assert_eq!(adopt(&local), new);
        assert_eq!(
            fs::read_to_string(new.join("profile.ini")).unwrap(),
            profile
        );
        for name in [
            "mine.tsv",
            "profile.ini.schema2.bak",
            "learning.tsv",
            "update-channel.txt",
        ] {
            assert_eq!(
                fs::read_to_string(new.join(name)).unwrap(),
                "ours",
                "{name}"
            );
            assert!(!old.join(name).exists(), "{name}");
        }
        assert_official_kept(&old, &new);
        fs::remove_dir_all(&local).unwrap();
    }
}
