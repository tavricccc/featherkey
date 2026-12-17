//! What uninstalling with "keep personal data" leaves in the user's data folder: the words and the
//! learning, without the settings.
use super::{files, remove_tree, transaction::atomic_file};
use crate::profile::{Document, Result};
use std::{fs, io, path::Path};

/// The profile keys naming the personal files in use. The names are content hashes, so without
/// these keys a later install could not tell which file holds the words.
const WORD_FILES: [(&str, &str); 2] = [("input", "dictionary"), ("input", "english_writings")];

/// Removes everything but the personal files; returns how many files stayed because they are in use.
pub(super) fn remove_settings(personal: &Path) -> Result<usize> {
    // Backups that versions before 0.12.1 kept of retired files.
    let mut pending = remove_tree(&personal.join(".deleted_files"))?;
    // Rebuilt from the dictionary at the next load.
    pending += remove_tree(&personal.join(shanjie_core::engine::WINDOWS_PERSONAL_CACHE))?;
    let profile = personal.join("profile.ini");
    let keep_profile = reset_profile(&profile).unwrap_or_else(|error| {
        // Leftover settings are harmless; losing the words is not.
        crate::runtime_log::io(
            "uninstall.keep_profile",
            &io::Error::other(error.to_string()),
        );
        true
    });
    for file in files(personal)? {
        if keep_profile && file == profile {
            continue;
        }
        if goes_with_settings(&file.file_name().unwrap_or_default().to_string_lossy()) {
            pending += remove_tree(&file)?;
        }
    }
    Ok(pending)
}

/// Replaces the settings with the defaults of a new install that still name the personal files.
/// Returns false, writing nothing, when there are no words to find again.
fn reset_profile(path: &Path) -> Result<bool> {
    if !path.try_exists()? {
        return Ok(false);
    }
    let folder = path.parent().ok_or("設定路徑有誤")?;
    let _guard = crate::word_store::lock(path)?;
    let saved = Document::parse(&fs::read_to_string(path)?)?;
    let mut fresh = Document::parse(include_str!("../../../profiles/windows.ini"))?;
    let mut names_words = false;
    for (section, key) in WORD_FILES {
        let name = saved.get(section, key, "");
        if !name.is_empty() && holds_words(&folder.join(name))? {
            fresh.set(section, key, name);
            names_words = true;
        }
    }
    if names_words {
        atomic_file(path, fresh.content().as_bytes())?;
    }
    Ok(names_words)
}

/// Saving the settings without any words still publishes an empty dictionary.
fn holds_words(file: &Path) -> Result<bool> {
    match fs::metadata(file) {
        Ok(metadata) => Ok(metadata.len() > 0),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error.into()),
    }
}

/// Quick Setup's marker goes with the settings, so a reinstall starts over.
fn goes_with_settings(name: &str) -> bool {
    name.starts_with("profile.") || name == "quick-setup.txt"
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile;
    use shanjie_shell::{words, writings};
    use std::path::PathBuf;

    fn folder(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "shanjie-uninstall-{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&root).unwrap();
        root
    }
    fn profile_naming(folder: &Path, dictionary: &str, english: &str) {
        fs::write(
            folder.join("profile.ini"),
            format!("[profile]\nschema=12\n[input]\ncjk_spacing=1\ndictionary={dictionary}\nenglish_writings={english}\n"),
        )
        .unwrap();
    }

    #[test]
    fn a_reinstall_finds_the_kept_words_but_not_the_old_settings() {
        let folder = folder("words");
        let rows = "ㄋㄧˇ\t你\t-0.01\n";
        let dictionary = profile::save_dictionary(rows, &folder).unwrap();
        profile::save_dictionary("ㄐㄧㄡˋ\t舊\t-0.01\n", &folder).unwrap();
        fs::write(folder.join("english-writings-1.txt"), "Foo Works\n").unwrap();
        profile_naming(&folder, &dictionary, "english-writings-1.txt");
        for name in [
            "profile.ini.schema5.bak",
            "quick-setup.txt",
            "learning.tsv",
            "update-channel.txt",
        ] {
            fs::write(folder.join(name), "x").unwrap();
        }
        assert_eq!(remove_settings(&folder).unwrap(), 0);

        let doc = profile::load(&folder.join("profile.ini")).unwrap();
        assert_eq!(words::current(&folder, &doc).unwrap(), rows);
        assert_eq!(writings::current(&folder, &doc).unwrap(), "Foo Works\n");
        assert_eq!(doc.number("input", "cjk_spacing", 9), 0);
        for (name, stays) in [
            ("profile.ini.schema5.bak", false),
            ("quick-setup.txt", false),
            ("learning.tsv", true),
            ("update-channel.txt", true),
        ] {
            assert_eq!(folder.join(name).exists(), stays, "{name}");
        }
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn settings_without_words_are_removed() {
        let folder = folder("no-words");
        let empty = profile::save_dictionary("", &folder).unwrap();
        profile_naming(&folder, &empty, "english-writings-gone.txt");
        assert_eq!(remove_settings(&folder).unwrap(), 0);
        assert!(!folder.join("profile.ini").exists());
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn an_unreadable_profile_stays_rather_than_losing_the_words() {
        let folder = folder("unreadable");
        fs::write(folder.join("profile.ini"), "not a profile").unwrap();
        assert_eq!(remove_settings(&folder).unwrap(), 0);
        assert_eq!(
            fs::read_to_string(folder.join("profile.ini")).unwrap(),
            "not a profile"
        );
        fs::remove_dir_all(folder).unwrap();
    }
}
