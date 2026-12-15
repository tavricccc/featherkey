use std::{
    fs,
    path::{Path, PathBuf},
};
use windows::{
    core::PCWSTR,
    Win32::{
        Foundation::HWND,
        UI::WindowsAndMessaging::{PostMessageW, RegisterWindowMessageW},
    },
};

pub use shanjie_shell::profile::*;

pub(crate) const CHANGED_MESSAGE: &str = "Shanjie.ProfileChanged.v2";
pub(crate) const RESTART_MESSAGE: &str = "Shanjie.Restart.v2";

pub fn folder() -> PathBuf {
    // Only explicit, owned test fixtures can redirect user data via environment.
    if std::env::var("SHANJIE_TEST_PROFILE").as_deref()==Ok("1") {
        return PathBuf::from(std::env::var_os("LOCALAPPDATA").expect("test LOCALAPPDATA")).join(crate::brand::FOLDER);
    }
    static USER:std::sync::OnceLock<PathBuf>=std::sync::OnceLock::new();
    USER.get_or_init(user_folder).clone()
}
pub(crate) fn user_folder()->PathBuf {
    use windows::Win32::{UI::Shell::*,System::{Com::CoTaskMemFree,Threading::*},Security::*,Foundation::*};
    unsafe {
        // An explicit process token makes Shell use this user's profile rather
        // than expanding a host-supplied USERPROFILE environment variable.
        let mut token=HANDLE::default();
        OpenProcessToken(GetCurrentProcess(),TOKEN_QUERY|TOKEN_IMPERSONATE,&mut token).expect("Windows user token unavailable");
        struct Token(HANDLE);impl Drop for Token{fn drop(&mut self){unsafe{let _=CloseHandle(self.0);}}}
        let _token=Token(token);
        let flags=KF_FLAG_NO_PACKAGE_REDIRECTION|KF_FLAG_DONT_VERIFY;
        let result=SHGetKnownFolderPath(&FOLDERID_LocalAppData,flags,Some(token));
        match result {
            Ok(value)=>{
                let path=PathBuf::from(value.to_string().expect("known folder UTF-16"));
                CoTaskMemFree(Some(value.0.cast()));
                adopt_legacy(&path)
            },
            Err(e)=>{
                crate::runtime_log::io("profile.known_folder",&std::io::Error::from_raw_os_error(e.code().0));
                // A trusted profile path still avoids a packaged/systemprofile
                // environment inherited from a host. Do not create the folder.
                let value=SHGetKnownFolderPath(&FOLDERID_Profile,flags,Some(token)).expect("Windows user profile unavailable");
                let path=PathBuf::from(value.to_string().expect("profile UTF-16"));
                CoTaskMemFree(Some(value.0.cast()));
                path.join("AppData/Local").join(crate::brand::FOLDER)
            }
        }
    }
}
/// Moves the data folder of a build from before the rename (`Shanjie`) to `Featherkey` under `local`.
/// The whole folder moves when it can, keeping everything together. While an old process still holds
/// a file in it, this process keeps using the old folder and a later start tries again. When the new
/// folder already exists, each entry it does not have yet moves on its own.
pub(crate) fn adopt_legacy(local: &Path) -> PathBuf {
    use std::os::windows::fs::MetadataExt;
    let new = local.join(crate::brand::FOLDER);
    let old = local.join(crate::brand::LEGACY_FOLDER);
    let Ok(metadata) = std::fs::symlink_metadata(&old) else { return new };
    // Never follow a reparse point; a link is not ours to move.
    if !metadata.is_dir() || metadata.file_attributes() & 0x400 != 0 {
        return new;
    }
    if !new.exists() {
        return match std::fs::rename(&old, &new) {
            Ok(()) => new,
            Err(error) => {
                crate::runtime_log::io("profile.adopt_legacy", &error);
                old
            }
        };
    }
    if let Ok(entries) = std::fs::read_dir(&old) {
        for entry in entries.flatten() {
            let destination = new.join(entry.file_name());
            if !destination.exists() {
                if let Err(error) = std::fs::rename(entry.path(), &destination) {
                    crate::runtime_log::io("profile.adopt_legacy", &error);
                }
            }
        }
    }
    let _ = std::fs::remove_dir(&old);
    new
}

/// The learning folder and its pre-rename sibling, which `adopt_legacy` could move back.
fn learning_folders(folder: &Path) -> [PathBuf; 2] {
    let sibling = if folder.ends_with(crate::brand::LEGACY_FOLDER) {
        crate::brand::FOLDER
    } else {
        crate::brand::LEGACY_FOLDER
    };
    [folder.to_owned(), folder.with_file_name(sibling)]
}

pub fn path() -> PathBuf {
    folder().join("profile.ini")
}
pub(crate) fn uses_remote_profile() -> bool {
    crate::broker::app_container() || (std::env::var("SHANJIE_TEST_PROFILE").as_deref() == Ok("1")
        && std::env::var("SHANJIE_TEST_REMOTE_PROFILE").as_deref() == Ok("1"))
}
pub fn load(path: &Path) -> Result<Document> {
    // Only a completed reply can tell a sandboxed host that there is no user profile.
    if path == self::path() && uses_remote_profile() {
        if let Some(mut doc) = crate::broker::remote_profile()?.and_then(|text| Document::parse(&text).ok()) {
            doc.migrate();
            return Ok(doc);
        }
        return Document::parse(include_str!("../../profiles/windows.ini"));
    }
    if !path.exists() {
        return Document::parse(include_str!("../../profiles/windows.ini"));
    }
    let original = match fs::read_to_string(path) {
        // Sandboxed hosts cannot read the user profile; type with defaults instead of failing.
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
            return Document::parse(include_str!("../../profiles/windows.ini"));
        }
        other => other?,
    };
    let mut doc = Document::parse(&original)?;
    // TSF reads this on notification callbacks. Persisting a migration here
    // makes old/new DLLs rewrite each other's schema and broadcast forever.
    doc.migrate();
    Ok(doc)
}
fn write_profile(path: &Path, text: &str) -> Result<()> {
    let mut doc = Document::parse(text)?;
    if doc.number("profile", "schema", 1) > SCHEMA {
        return Err("設定檔由較新版本建立，請更新輕羽注音後再儲存。".into());
    }
    if path.exists() {
        let original = fs::read_to_string(path)?;
        let schema = Document::parse(&original)
            .map(|d| d.number("profile", "schema", 1))
            .unwrap_or(0);
        if schema > SCHEMA {
            return Err("設定檔已由較新版本更新，請更新輕羽注音後再儲存。".into());
        }
        // Back up the on-disk legacy settings only when the user saves.
        if schema < SCHEMA {
            let backup = path.with_extension(format!("ini.schema{}.bak", schema));
            if !backup.exists() {
                fs::copy(path, backup)?;
            }
        }
    }
    doc.migrate();
    fs::create_dir_all(path.parent().unwrap())?;
    let temporary = path.with_extension("ini.tmp");
    fs::write(&temporary, doc.content())?;
    use windows::Win32::Storage::FileSystem::{
        MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
    };
    unsafe {
        MoveFileExW(
            PCWSTR(crate::wide(&temporary.to_string_lossy()).as_ptr()),
            PCWSTR(crate::wide(&path.to_string_lossy()).as_ptr()),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )?;
    }
    Ok(())
}
fn notify(name: &str) -> Result<()> {
    if std::env::var("SHANJIE_TEST_PROFILE").as_deref() == Ok("1") {
        return Ok(());
    }
    unsafe {
        let message = RegisterWindowMessageW(PCWSTR(crate::wide(name).as_ptr()));
        // Old DLLs must not receive a save/restart that makes them migrate back.
        // Post even to our own thread to avoid re-entering the settings callback.
        PostMessageW(
            Some(HWND(0xffffusize as _)),
            message,
            Default::default(),
            Default::default(),
        )?;
    }
    Ok(())
}
pub fn save(path: &Path, text: &str) -> Result<()> {
    let _guard = crate::word_store::lock(path)?;
    write_profile(path, text)?;
    if path == self::path() { notify(CHANGED_MESSAGE) } else { Ok(()) }
}
/// Installing a new version writes an older profile in the current schema, with the usual backup, so the
/// file names what the core already uses. Nothing is broadcast: the new DLLs read it as they load.
pub fn upgrade_file(path: &Path) -> Result<()> {
    if !path.exists() {
        return Ok(());
    }
    let _guard = crate::word_store::lock(path)?;
    let original = fs::read_to_string(path)?;
    if Document::parse(&original)?.number("profile", "schema", 1) >= SCHEMA {
        return Ok(());
    }
    write_profile(path, &original)
}
/// Changes only the chosen model, keeping every other saved value.
pub fn set_model(path: &Path, id: &str) -> Result<()> {
    let _guard = crate::word_store::lock(path)?;
    let mut doc = load(path)?;
    doc.set("engine", "model_id", id);
    write_profile(path, &doc.content())
}
/// Atomically updates `path` in place under the profile lock, notifying active instances when saved.
pub fn update(path: &Path, edit: impl FnOnce(&mut Document) -> bool) -> Result<bool> {
    let _guard = crate::word_store::lock(path)?;
    let mut doc = load(path)?;
    if !edit(&mut doc) {
        return Ok(false);
    }
    write_profile(path, &doc.content())?;
    if path == self::path() {
        notify(CHANGED_MESSAGE)?;
    }
    Ok(true)
}
pub fn restart() -> Result<()> {
    notify(RESTART_MESSAGE)
}
pub fn changed() -> Result<()> {
    notify(CHANGED_MESSAGE)
}
pub fn save_dictionary(text: &str, folder: &Path) -> Result<String> {
    use sha2::{Digest, Sha256};
    let content = dictionary_content(text)?;
    let name = format!("dictionary-{:x}.tsv", Sha256::digest(content.as_bytes()));
    crate::dictionary_store::publish(folder, &name, content.as_bytes())?;
    Ok(name)
}
/// Publishes the user's own English writings beside the dictionary; no writings, no file.
pub(crate) fn save_english_writings(
    writings: &shanjie_shell::writings::Writings,
    folder: &Path,
) -> Result<String> {
    use sha2::{Digest, Sha256};
    if writings.is_empty() {
        return Ok(String::new());
    }
    let content = shanjie_shell::writings::content(writings);
    let name = format!(
        "english-writings-{:x}.txt",
        Sha256::digest(content.as_bytes())
    );
    crate::dictionary_store::publish(folder, &name, content.as_bytes())?;
    Ok(name)
}

pub fn clear_learning() -> Result<()> {
    clear_learning_from(&folder())
}

/// The core keeps confirmed words in this subfolder of the learning folder, in a store of its own.
pub(crate) const CONFIRMED_WORDS: &str = "confirmed";

fn clear_learning_from(folder: &Path) -> Result<()> {
    use shanjie_core::learn_store::{CORRUPT, FILE, TMP};
    use std::os::windows::fs::MetadataExt;
    use windows::Win32::{
        Foundation::{CloseHandle, WAIT_ABANDONED, WAIT_OBJECT_0},
        Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT,
        System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject},
    };
    let name = format!(
        "Local\\ShanjieLearning-{}",
        folder.to_str().unwrap().to_uppercase().replace('\\', "_")
    );
    unsafe {
        let mutex = CreateMutexW(None, false, PCWSTR(crate::wide(&name).as_ptr()))?;
        let acquired = WaitForSingleObject(mutex, 2000);
        if acquired != WAIT_OBJECT_0 && acquired != WAIT_ABANDONED {
            CloseHandle(mutex)?;
            return Err("其他程式正在更新選字學習，請稍後再試。".into());
        }
        let result = (|| -> Result<()> {
            fs::create_dir_all(folder)?;
            // A retained pre-rename file can otherwise be adopted at the next start.
            for dir in learning_folders(folder).into_iter().flat_map(|dir| [dir.join(CONFIRMED_WORDS), dir]) {
                let metadata = match fs::symlink_metadata(&dir) {
                    Ok(metadata) => metadata,
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                    Err(error) => return Err(error.into()),
                };
                if !metadata.is_dir() || metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 {
                    return Err("學習資料夾的類型異常，清除操作未完成。".into());
                }
                for name in [FILE, TMP, CORRUPT] {
                    let p = dir.join(name);
                    match fs::symlink_metadata(&p) {
                        Ok(metadata) if metadata.is_file() => (),
                        Ok(_) => return Err("學習資料的檔案類型異常，清除操作未完成。".into()),
                        Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                        Err(error) => return Err(error.into()),
                    }
                    if crate::installer::remove_tree(&p)? != 0 {
                        return Err("部分學習資料仍在使用中，清除操作未完成；請稍後重試。".into());
                    }
                }
            }
            fs::write(
                folder.join("learning.epoch"),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)?
                    .as_nanos()
                    .to_string(),
            )?;
            Ok(())
        })();
        ReleaseMutex(mutex)?;
        CloseHandle(mutex)?;
        result
    }
}

pub fn apply_preset(source: &Path) -> Result<()> {
    let mut preset = Document::parse(&fs::read_to_string(source)?)?;
    if path().exists() {
        return save(&path(), &merge_preset(&load(&path())?, preset));
    }
    preset.migrate();
    save(&path(), &preset.content())
}
#[cfg(test)]
mod tests {
    use super::*;
    fn fixture(name: &str) -> PathBuf {
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let root = std::env::temp_dir().join(format!("shanjie-profile-{name}-{}-{stamp}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        root.join("profile.ini")
    }
    #[test]
    fn load_migrates_in_memory_without_rewriting_or_backing_up() {
        let path = fixture("read-only");
        let legacy = "[profile]\nschema=5\n[input]\nplain_punctuation=1\ndictionary=mine.tsv\n[appearance]\nfont_size=24\n";
        fs::write(&path, legacy).unwrap();
        for _ in 0..32 {
            let doc = load(&path).unwrap();
            assert_eq!(doc.number("profile", "schema", 0), SCHEMA);
            assert_eq!(doc.get("input", "dictionary", ""), "mine.tsv");
            assert_eq!(doc.number("appearance", "font_size", 0), 24);
            assert_eq!(fs::read_to_string(&path).unwrap(), legacy);
        }
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
    }
    #[test]
    fn explicit_save_backs_up_legacy_profile_and_preserves_first_backup() {
        let path = fixture("explicit-save");
        let legacy = "[profile]\nschema=5\n[input]\nplain_punctuation=1\ndictionary=mine.tsv\n";
        fs::write(&path, legacy).unwrap();
        let draft = load(&path).unwrap();
        write_profile(&path, &draft.content()).unwrap();
        let backup = path.with_extension("ini.schema5.bak");
        assert_eq!(fs::read_to_string(&backup).unwrap(), legacy);
        assert_eq!(Document::parse(&fs::read_to_string(&path).unwrap()).unwrap().number("profile", "schema", 0), SCHEMA);
        fs::write(&path, "[profile]\nschema=5\n").unwrap();
        write_profile(&path, &draft.content()).unwrap();
        assert_eq!(fs::read_to_string(&backup).unwrap(), legacy);
    }
    #[test]
    fn install_upgrade_writes_the_current_schema_once() {
        let path = fixture("install-upgrade");
        let legacy = "[profile]\nschema=7\ninteraction=windows\n[engine]\nmodel_id=model-v6-classes-v5\n[appearance]\nfont_size=24\n";
        fs::write(&path, legacy).unwrap();
        upgrade_file(&path).unwrap();
        let doc = Document::parse(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(doc.number("profile", "schema", 0), SCHEMA);
        assert_eq!(doc.model_id(), shanjie_shell::profile::BUILTIN);
        assert_eq!(doc.number("appearance", "font_size", 0), 24);
        assert_eq!(fs::read_to_string(path.with_extension("ini.schema7.bak")).unwrap(), legacy);
        let current = fs::read_to_string(&path).unwrap();
        upgrade_file(&path).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), current);
        upgrade_file(&path.with_file_name("missing.ini")).unwrap();
        assert!(!path.with_file_name("missing.ini").exists());
    }
    #[test]
    fn future_schema_is_not_downgraded_or_overwritten() {
        let path = fixture("future");
        let future = "[profile]\nschema=99\n[future]\nchoice=keep\n";
        fs::write(&path, future).unwrap();
        let doc = load(&path).unwrap();
        assert_eq!(doc.number("profile", "schema", 0), 99);
        assert_eq!(doc.get("future", "choice", ""), "keep");
        assert!(write_profile(&path, future).is_err());
        assert!(write_profile(&path, "[profile]\nschema=6\n").is_err());
        assert_eq!(fs::read_to_string(path).unwrap(), future);
    }
    #[test]
    fn update_writes_atomically_only_when_changed_and_rejects_future_schema() {
        let path = fixture("update");
        assert!(!update(&path, |_| false).unwrap());
        assert!(!path.exists(), "no-op update must not create a file");
        assert!(update(&path, |doc| { doc.set("engine", "rerank", 0); true }).unwrap());
        assert!(!load(&path).unwrap().flag("engine", "rerank", true));
        let future = "[profile]\nschema=99\n";
        fs::write(&path, future).unwrap();
        assert!(update(&path, |doc| { doc.set("engine", "rerank", 1); true }).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), future);
    }

    #[test]
    fn legacy_data_folder_moves_whole_or_merges_into_an_existing_one() {
        let local = std::env::temp_dir().join(format!("shanjie-adopt-{}", std::process::id()));
        let (old, new) = (local.join("Shanjie"), local.join("Featherkey"));
        fs::create_dir_all(old.join("Models/m")).unwrap();
        fs::write(old.join("learning.tsv"), "learned").unwrap();
        assert_eq!(adopt_legacy(&local), new);
        assert!(!old.exists());
        assert_eq!(fs::read_to_string(new.join("learning.tsv")).unwrap(), "learned");
        assert!(new.join("Models/m").is_dir());

        // Another process created the new folder first: what it lacks moves, what it has stays.
        fs::create_dir_all(&old).unwrap();
        fs::write(old.join("learning.tsv"), "stale").unwrap();
        fs::write(old.join("personal.tsv"), "words").unwrap();
        assert_eq!(adopt_legacy(&local), new);
        assert_eq!(fs::read_to_string(new.join("learning.tsv")).unwrap(), "learned");
        assert_eq!(fs::read_to_string(new.join("personal.tsv")).unwrap(), "words");
        assert!(old.join("learning.tsv").exists());

        fs::remove_dir_all(&local).unwrap();
        assert_eq!(adopt_legacy(&local), new);
        assert!(!new.exists());
    }

    #[test]
    fn clearing_learning_does_not_readopt_the_legacy_copy() {
        const RESTART_PROFILE: &str = "FEATHERKEY_RESTART_LEARNING_FIXTURE";
        if let Some(local) = std::env::var_os(RESTART_PROFILE) {
            let local = PathBuf::from(local);
            let new = local.join("Featherkey");
            assert_eq!(adopt_legacy(&local), new);
            for name in ["learning.tsv", "learning.tsv.tmp", "learning.tsv.corrupt"] {
                assert!(!new.join(name).exists(), "restart restored {name}");
            }
            assert!(fs::read_to_string(new.join("learning.epoch")).unwrap().parse::<u128>().is_ok());
            assert_eq!(fs::read_to_string(new.join("profile.ini")).unwrap(), "kept");
            assert_eq!(fs::read_to_string(new.join("personal.tsv")).unwrap(), "合成個人詞");
            return;
        }
        let local = std::env::temp_dir().join(format!("shanjie-clear-legacy-{}", std::process::id()));
        let (old, new) = (local.join("Shanjie"), local.join("Featherkey"));
        for folder in [&old, &new] {
            for dir in [folder.clone(), folder.join(CONFIRMED_WORDS)] {
                fs::create_dir_all(&dir).unwrap();
                for name in ["learning.tsv", "learning.tsv.tmp", "learning.tsv.corrupt"] {
                    fs::write(dir.join(name), folder.file_name().unwrap().to_str().unwrap()).unwrap();
                }
            }
        }
        fs::write(old.join("personal.tsv"), "合成個人詞").unwrap();
        fs::write(new.join("profile.ini"), "kept").unwrap();
        assert_eq!(adopt_legacy(&local), new);
        assert!(old.join("learning.tsv").is_file());
        clear_learning_from(&new).unwrap();
        for folder in [&old, &new] {
            for dir in [folder.clone(), folder.join(CONFIRMED_WORDS)] {
                for name in ["learning.tsv", "learning.tsv.tmp", "learning.tsv.corrupt"] {
                    assert!(!dir.join(name).exists());
                }
            }
        }
        let restart = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "profile::tests::clearing_learning_does_not_readopt_the_legacy_copy"])
            .env(RESTART_PROFILE, &local)
            .output().unwrap();
        assert!(restart.status.success(), "{}", String::from_utf8_lossy(&restart.stdout));
        fs::remove_dir_all(local).unwrap();
    }
}
