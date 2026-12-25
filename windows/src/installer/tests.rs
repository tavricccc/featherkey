use super::*;

#[test]
fn only_unchanged_data_files_are_linked_from_the_current_install() {
    let root = std::env::temp_dir().join(format!("shanjie-unchanged-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let (package, installed) = (root.join("package"), root.join("installed"));
    let write = |folder: &Path, files: &[(&str, &[u8])]| {
        let mut list = String::new();
        for (name, bytes) in files {
            let path = folder.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, bytes).unwrap();
            list.push_str(&format!("{}  {name}\n", digest(&path).unwrap()));
        }
        fs::write(folder.join("SHA256SUMS.txt"), list).unwrap();
    };
    write(
        &package,
        &[
            ("data/same.sjlx", b"same"),
            ("data/changed.tsv", b"new"),
            ("x64/Featherkey.dll", b"dll"),
        ],
    );
    write(
        &installed,
        &[
            ("data/same.sjlx", b"same"),
            ("data/changed.tsv", b"old"),
            ("x64/Featherkey.dll", b"dll"),
        ],
    );
    let unchanged = unchanged_data(&package, Some(&installed));
    assert_eq!(unchanged.keys().collect::<Vec<_>>(), ["data/same.sjlx"]);
    assert!(unchanged_data(&package, None).is_empty());

    let (previous, hash) = &unchanged["data/same.sjlx"];
    let staged = root.join("staged");
    fs::create_dir_all(&staged).unwrap();
    assert!(linked_copy(previous, &staged.join("same.sjlx"), hash));
    assert_eq!(fs::read(staged.join("same.sjlx")).unwrap(), b"same");
    // Changed since its SHA256SUMS line: not linked, nothing left behind.
    fs::write(previous, b"tampered").unwrap();
    assert!(!linked_copy(previous, &staged.join("again.sjlx"), hash));
    assert!(!staged.join("again.sjlx").exists());
    fs::remove_dir_all(&root).unwrap();
}
#[test]
fn cleanup_removes_retired_nested_payload() {
    let root = std::env::temp_dir().join(format!("shanjie-cleanup-{}", std::process::id()));
    fs::create_dir_all(root.join("old/data/models/model-v1")).unwrap();
    fs::write(root.join("old/data/models/model-v1/model"), b"old").unwrap();
    assert_eq!(remove_tree(&root).unwrap(), 0);
    assert!(!root.exists());
}
#[test]
fn removal_deletes_the_tree_and_counts_files_in_use() {
    use std::os::windows::fs::OpenOptionsExt;
    let root = std::env::temp_dir().join(format!("shanjie-purge-tree-{}", std::process::id()));
    fs::create_dir_all(root.join("versions/1/tools")).unwrap();
    fs::write(root.join("versions/1/tools/a.exe"), b"a").unwrap();
    fs::write(root.join("installed.json"), b"{}").unwrap();
    let locked = root.join("versions/1/Featherkey.dll");
    fs::write(&locked, b"dll").unwrap();
    let readonly = root.join("versions/1/readonly.txt");
    fs::write(&readonly, b"r").unwrap();
    let mut permissions = fs::metadata(&readonly).unwrap().permissions();
    permissions.set_readonly(true);
    fs::set_permissions(&readonly, permissions).unwrap();
    // No FILE_SHARE_DELETE: deleting fails like a DLL loaded by an open program.
    let hold = fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(&locked)
        .unwrap();
    assert_eq!(remove_tree(&root).unwrap(), 1);
    assert!(locked.exists() && !readonly.exists());
    assert!(!root.join("versions/1/tools").exists() && !root.join("installed.json").exists());
    drop(hold);
    assert_eq!(remove_tree(&root).unwrap(), 0);
    assert!(!root.exists());
}
#[test]
fn a_version_in_use_leaves_only_the_files_in_use_and_is_reported() {
    use std::os::windows::fs::OpenOptionsExt;
    let version = std::env::temp_dir()
        .join(format!("shanjie-retire-{}", std::process::id()))
        .join("versions/old");
    fs::create_dir_all(version.join("ui")).unwrap();
    fs::write(version.join("ui/Featherkey.UI.exe"), b"ui").unwrap();
    fs::write(version.join("Featherkey.dll"), b"dll").unwrap();
    let hold = fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(version.join("Featherkey.dll"))
        .unwrap();
    let mut left = Leftover::default();
    left.remove(&version).unwrap();
    assert_eq!((left.files, left.paths), (1, vec![version.clone()]));
    assert!(version.join("Featherkey.dll").exists() && !version.join("ui").exists());
    drop(hold);
    fs::remove_dir_all(version.parent().unwrap().parent().unwrap()).unwrap();
}
#[test]
fn a_retired_version_whose_dll_is_loaded_stays_whole() {
    use std::os::windows::fs::OpenOptionsExt;
    let root = std::env::temp_dir().join(format!("shanjie-retire-whole-{}", std::process::id()));
    let (held, free) = (root.join("held"), root.join("free"));
    for version in [&held, &free] {
        fs::create_dir_all(version.join("x64")).unwrap();
        fs::create_dir_all(version.join("tools")).unwrap();
        fs::write(version.join("x64/Featherkey.dll"), b"dll").unwrap();
        fs::write(version.join("tools/featherkey-core.exe"), b"core").unwrap();
    }
    let hold = fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(held.join("x64/Featherkey.dll"))
        .unwrap();
    let mut left = Leftover::default();
    left.retire_version(&held).unwrap();
    left.retire_version(&free).unwrap();
    assert_eq!((left.files, left.paths), (1, vec![held.clone()]));
    assert!(held.join("tools/featherkey-core.exe").exists() && !free.exists());
    drop(hold);
    fs::remove_dir_all(&root).unwrap();
}
#[test]
fn a_retired_version_with_an_open_lexicon_stays_whole_until_it_closes() {
    use std::os::windows::fs::OpenOptionsExt;
    use windows::Win32::Storage::FileSystem::FILE_SHARE_READ;

    let version =
        std::env::temp_dir().join(format!("shanjie-retire-lexicon-{}", std::process::id()));
    for folder in ["data/models/builtin", "tools", "x64"] {
        fs::create_dir_all(version.join(folder)).unwrap();
    }
    let image = version.join("data/lexicon-core.sjlx");
    let index = version.join("data/models/builtin/predidx-core.sjpi");
    let model = version.join("data/models/builtin/bigram.sjlm");
    let resident = version.join("tools/featherkey-core.exe");
    let dll = version.join("x64/Featherkey.dll");
    for file in [&image, &index, &model, &resident, &dll] {
        fs::write(file, b"fixture").unwrap();
    }
    let hold = fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ.0)
        .open(&image)
        .unwrap();
    let mut left = Leftover::default();
    left.retire_version(&version).unwrap();
    assert_eq!((left.files, left.paths), (1, vec![version.clone()]));
    assert!(
        image.exists() && index.exists() && model.exists() && resident.exists() && dll.exists()
    );
    drop(hold);

    let mut left = Leftover::default();
    left.retire_version(&version).unwrap();
    assert_eq!((left.files, left.paths), (0, vec![]));
    assert!(!version.exists());
}
#[test]
fn parked_uninstalls_are_removed_but_other_archived_items_stay() {
    let parent = std::env::temp_dir().join(format!("shanjie-parked-{}", std::process::id()));
    let archive = parent.join(".deleted_files");
    for name in [
        "18f2a3b4c5-Featherkey/versions",
        "18f2a3b4c6-Featherkey",
        "18f2a3b4c7-Other",
        "note-Featherkey",
    ] {
        fs::create_dir_all(archive.join(name)).unwrap();
    }
    assert_eq!(purge_parked(&parent.join("Featherkey")), 0);
    let mut left: Vec<_> = fs::read_dir(&archive)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    left.sort();
    assert_eq!(left, ["18f2a3b4c7-Other", "note-Featherkey"]);
    for name in left {
        fs::remove_dir(archive.join(name)).unwrap();
    }
    assert_eq!(purge_parked(&parent.join("Featherkey")), 0);
    assert!(!archive.exists());
    fs::remove_dir(&parent).unwrap();
}
#[test]
fn update_keeps_only_the_newest_install() {
    let target = std::env::temp_dir().join(format!("shanjie-retire-all-{}", std::process::id()));
    let _ = fs::remove_dir_all(&target);
    for old in [
        "versions/old/tools",
        "versions/.deleted_files/a",
        ".deleted_files/b",
        "ui",
    ] {
        fs::create_dir_all(target.join(old)).unwrap();
        fs::write(target.join(old).join("f"), b"x").unwrap();
    }
    fs::create_dir_all(target.join("versions/current")).unwrap();
    fs::write(target.join("installed.json"), b"{}").unwrap();
    for id in ["1", "2", "3"] {
        fs::create_dir_all(target.join(".installer-recovery").join(id)).unwrap();
    }
    let keep = target.join(".installer-recovery/3");
    let left = retire_superseded(&target, "current", &keep).unwrap();
    assert_eq!((left.files, left.paths.len()), (0, 0));
    let names = |p: PathBuf| {
        let mut v: Vec<_> = fs::read_dir(p)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        v.sort();
        v
    };
    assert_eq!(names(target.join("versions")), ["current"]);
    assert_eq!(names(target.join(".installer-recovery")), ["3"]);
    assert_eq!(
        names(target.clone()),
        [".installer-recovery", "installed.json", "versions"]
    );
    fs::remove_dir_all(&target).unwrap();
}
