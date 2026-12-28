//! Removes an install from before the rename, which shares its folder with 善解輸入法 itself.
use super::{delete_key, legacy_root, purge_parked, safe_tree, scheduled_task, Leftover};
use crate::{
    profile::Result,
    registry_snapshot::{capture, Location, Tree},
};
use std::{
    fs,
    path::{Path, PathBuf},
};
use windows::Win32::System::Registry::{
    HKEY_LOCAL_MACHINE, KEY_WOW64_32KEY, KEY_WOW64_64KEY, REG_SAM_FLAGS,
};

/// 善解輸入法 itself registers its Installed Apps entry under the same name (`CArp` in
/// upstream/shanjie/windows/installer/shanjie.wxs), so only an entry that `ours` accepts is removed.
const LEGACY_APP_KEY: &str = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Shanjie";
/// The logon, update-check and cleanup tasks of builds before the rename.
const LEGACY_TASKS: [&str; 3] = ["\\ShanjieCore", "\\ShanjieUpdateCheck", "\\ShanjieCleanup"];

/// What builds before the rename put in `%ProgramFiles%\\Shanjie` besides `versions`.
/// 善解輸入法 itself installs into the same folder, so nothing else there is ours to remove.
const LEGACY_FILES: [&str; 7] = [
    "installed.json",
    "ui-path.txt",
    "manager-path.txt",
    "settings.cmd",
    "uninstall.cmd",
    ".installer-recovery",
    ".deleted_files",
];
/// Every build before the rename recorded `InstallLocation`; 善解輸入法's entry never has.
/// Neither records a version or publisher that tells them apart.
fn ours(entry: &Tree) -> bool {
    entry.values.contains_key("InstallLocation")
}

/// The Installed Apps entry a build before the rename left in this registry view, if any.
pub(super) fn app_entry(view: REG_SAM_FLAGS) -> Result<Option<Tree>> {
    Ok(capture(Location::tree(false, view, LEGACY_APP_KEY))?
        .tree
        .filter(ours))
}

/// Retires an install from before the rename (`%ProgramFiles%\\Shanjie`) once this one is in place:
/// its Installed Apps entry, scheduled tasks and files. Returns the folders to remove once empty;
/// what open programs still hold is added to `left` for the cleanup task.
pub(super) fn retire(target: &Path, left: &mut Leftover) -> Result<Vec<PathBuf>> {
    let legacy = legacy_root();
    if legacy == target {
        return Ok(Vec::new());
    }
    for view in [KEY_WOW64_64KEY, KEY_WOW64_32KEY] {
        if app_entry(view)?.is_some() {
            delete_key(HKEY_LOCAL_MACHINE, LEGACY_APP_KEY, view)?;
        }
    }
    for task in LEGACY_TASKS {
        scheduled_task::delete(task)?;
    }
    retire_files(&legacy, left)
}

fn retire_files(legacy: &Path, left: &mut Leftover) -> Result<Vec<PathBuf>> {
    if !legacy.exists() {
        return Ok(Vec::new());
    }
    safe_tree(legacy)?;
    let versions = legacy.join("versions");
    safe_tree(&versions)?;
    if versions.exists() {
        for entry in fs::read_dir(&versions)? {
            left.retire_version(&entry?.path())?;
        }
    }
    for name in LEGACY_FILES {
        left.remove(&legacy.join(name))?;
    }
    // Both succeed only when nothing is left in them.
    let _ = fs::remove_dir(&versions);
    let _ = fs::remove_dir(legacy);
    left.files += purge_parked(legacy);
    Ok(vec![versions, legacy.to_owned()])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry_snapshot::Value;

    fn entry(names: &[&str]) -> Tree {
        Tree {
            values: names
                .iter()
                .map(|name| {
                    (
                        name.to_string(),
                        Value {
                            kind: 1,
                            bytes: vec![0, 0],
                        },
                    )
                })
                .collect(),
            children: Default::default(),
            security: Vec::new(),
        }
    }

    #[test]
    fn only_the_old_installs_app_entry_is_ours() {
        // The values of `CArp` in upstream/shanjie/windows/installer/shanjie.wxs.
        let official = [
            "DisplayName",
            "DisplayVersion",
            "Publisher",
            "UninstallString",
            "ModifyPath",
            "QuietUninstallString",
            "NoRepair",
            "NoModify",
        ];
        // What `app_entry` in installer.rs wrote before the rename.
        let old = [
            "DisplayName",
            "DisplayVersion",
            "InstallLocation",
            "DisplayIcon",
            "UninstallString",
            "NoModify",
            "NoRepair",
        ];
        assert!(!ours(&entry(&official)));
        assert!(ours(&entry(&old)));
    }

    #[test]
    fn retiring_the_old_install_keeps_official_shanjie() {
        let root =
            std::env::temp_dir().join(format!("shanjie-retire-legacy-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let write = |folder: &Path, names: &[&str]| {
            for name in names {
                let file = folder.join(name);
                fs::create_dir_all(file.parent().unwrap()).unwrap();
                fs::write(file, b"x").unwrap();
            }
        };
        let ours = [
            "versions/1/x64/Shanjie.dll",
            "versions/1/tools/shanjie-core.exe",
            "installed.json",
            "ui-path.txt",
            "manager-path.txt",
            "settings.cmd",
            "uninstall.cmd",
            ".installer-recovery/1/completed.txt",
        ];
        // The layout of upstream/shanjie/windows/installer/shanjie.wxs.
        let official = [
            "shanjie_tip.dll",
            "shanjie_tip32.dll",
            "shanjie-host.exe",
            "shanjie-settings.exe",
            "shanjie-maintain.exe",
            "LICENSE",
            "LICENSES/data.md",
            "data/models.tsv",
            "data/lexicon/lexicon-core.sjlx",
        ];
        let (old, only_official, shared) =
            (root.join("old"), root.join("official"), root.join("shared"));
        write(&old, &ours);
        write(&only_official, &official);
        write(&shared, &ours);
        write(&shared, &official);
        let mut left = Leftover::default();
        for folder in [&old, &only_official, &shared] {
            retire_files(folder, &mut left).unwrap();
        }
        assert_eq!((left.files, left.paths), (0, vec![]));
        assert!(!old.exists());
        for folder in [&only_official, &shared] {
            for name in official {
                assert!(folder.join(name).is_file(), "{name}");
            }
        }
        for name in ours {
            assert!(!shared.join(name).exists(), "{name}");
        }
        assert!(!shared.join("versions").exists());
        fs::remove_dir_all(&root).unwrap();
    }
}
