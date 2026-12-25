//! Deleting retired versions and folders, without breaking programs that still hold their files.
use super::*;

pub(super) fn safe_tree(root: &Path) -> Result<()> {
    if root.exists() && fs::symlink_metadata(root)?.file_attributes() & 0x400 != 0 {
        return Err(format!("目錄是連結或 junction，未進行清理：{}", root.display()).into());
    }
    Ok(())
}
pub(super) fn children(root: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
    safe_tree(root)?;
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let path = entry.path();
        if entry.file_type()?.is_dir() {
            children(&path, out)?;
        }
        out.push(path);
    }
    Ok(())
}
/// Deletes a file or folder for good. What is still in use, such as a DLL loaded by an open
/// program, stays and is queued for Windows to delete at the next restart (that needs an
/// administrator; elsewhere it simply stays). Returns how many files stayed. Never follows
/// reparse points.
pub fn remove_tree(root: &Path) -> Result<usize> {
    if !root.exists() {
        return Ok(0);
    }
    let mut paths = Vec::new();
    if fs::symlink_metadata(root)?.is_dir() {
        children(root, &mut paths)?;
    }
    paths.push(root.to_owned());
    let mut busy = 0;
    for path in paths {
        let directory = path.is_dir();
        let remove = |path: &Path| {
            if directory {
                fs::remove_dir(path)
            } else {
                fs::remove_file(path)
            }
        };
        if remove(&path).is_ok() {
            continue;
        }
        if let Ok(metadata) = fs::metadata(&path) {
            let mut permissions = metadata.permissions();
            if permissions.readonly() {
                #[allow(clippy::permissions_set_readonly_false)]
                permissions.set_readonly(false);
                if fs::set_permissions(&path, permissions).is_ok() && remove(&path).is_ok() {
                    continue;
                }
            }
        }
        if path.exists() {
            busy += usize::from(!directory);
            let _ = delete_once_at_reboot(&path);
        }
    }
    Ok(busy)
}
/// Versions before 0.12.1 moved removed items into a `.deleted_files` folder beside them,
/// uninstalls the whole program; only those `<hex stamp>-<name>` entries are removed.
pub(super) fn purge_parked(target: &Path) -> usize {
    let (Some(parent), Some(name)) = (target.parent(), target.file_name()) else {
        return 0;
    };
    let archive = parent.join(".deleted_files");
    let suffix = format!("-{}", name.to_string_lossy());
    let Ok(entries) = fs::read_dir(&archive) else {
        return 0;
    };
    let mut busy = 0;
    for entry in entries.flatten() {
        let entry_name = entry.file_name().to_string_lossy().into_owned();
        if entry_name
            .strip_suffix(&suffix)
            .is_some_and(|stamp| !stamp.is_empty() && stamp.bytes().all(|b| b.is_ascii_hexdigit()))
        {
            busy += remove_tree(&entry.path()).unwrap_or(1);
        }
    }
    // Only an archive left empty goes; anything else in it is not ours.
    let _ = fs::remove_dir(&archive);
    busy
}
/// What a cleanup could not delete yet: files open programs still hold, and the top-level
/// paths that contain them.
#[derive(Default)]
pub(super) struct Leftover {
    pub(super) files: usize,
    pub(super) paths: Vec<PathBuf>,
}
impl Leftover {
    pub(super) fn remove(&mut self, path: &Path) -> Result<()> {
        let busy = remove_tree(path)?;
        if busy > 0 || path.exists() {
            self.files += busy;
            self.paths.push(path.to_owned());
        }
        Ok(())
    }
    /// A client DLL or an open mapped lexicon can still depend on the core and other data beside it.
    /// Keep the version together until the cleanup task can remove it at the next sign-in or boot.
    pub(super) fn retire_version(&mut self, path: &Path) -> Result<()> {
        use std::os::windows::fs::OpenOptionsExt;
        use windows::Win32::Storage::FileSystem::{
            DELETE, FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_DELETE, FILE_SHARE_READ,
            FILE_SHARE_WRITE,
        };

        safe_tree(path)?;
        let data = path.join("data");
        safe_tree(&data)?;
        let lexicon = data.join("lexicon-core.sjlx");
        // DELETE access conflicts with the mapper's FILE_SHARE_READ. Keep that access
        // until the image has been unlinked so a new mapper cannot begin in between.
        let lexicon_guard = match fs::OpenOptions::new()
            .access_mode(DELETE.0)
            .share_mode((FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE).0)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0)
            .open(&lexicon)
        {
            Ok(file) => Some(file),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(_) => {
                self.files += 1;
                self.paths.push(path.to_owned());
                return Ok(());
            }
        };

        let mut held = 0;
        for arch in ["x64", "x86", "arm64"] {
            for name in [crate::brand::DLL, crate::brand::LEGACY_DLL] {
                let dll = path.join(arch).join(name);
                if dll.exists() && fs::remove_file(&dll).is_err() {
                    held += 1;
                }
            }
        }
        if held == 0 {
            if let Some(guard) = lexicon_guard {
                let removed = fs::remove_file(&lexicon);
                drop(guard);
                if removed.is_err_and(|error| error.kind() != std::io::ErrorKind::NotFound) {
                    self.files += 1;
                    self.paths.push(path.to_owned());
                    return Ok(());
                }
            }
            return self.remove(path);
        }
        self.files += held;
        self.paths.push(path.to_owned());
        Ok(())
    }
}
/// After a fully validated update only the newest install remains: other versions, files
/// earlier versions left in the install folder, and older recovery checkpoints all go.
pub(super) fn retire_superseded(
    target: &Path,
    version: &str,
    current_backup: &Path,
) -> Result<Leftover> {
    let mut left = Leftover::default();
    for entry in fs::read_dir(target.join("versions"))? {
        let entry = entry?;
        if entry.file_name() != version {
            left.retire_version(&entry.path())?;
        }
    }
    for entry in fs::read_dir(target)? {
        let entry = entry?;
        if ![
            "versions",
            crate::model_store::MACHINE_FOLDER,
            "installed.json",
            crate::installation::TIP_VERSION,
            "ui-path.txt",
            "manager-path.txt",
            "settings.cmd",
            "uninstall.cmd",
            ".installer-recovery",
        ]
        .contains(&entry.file_name().to_string_lossy().as_ref())
        {
            left.remove(&entry.path())?;
        }
    }
    let recovery = target.join(".installer-recovery");
    if recovery.exists() {
        for entry in fs::read_dir(&recovery)? {
            let path = entry?.path();
            if path != current_backup {
                left.remove(&path)?;
            }
        }
    }
    left.files += purge_parked(target);
    Ok(left)
}
fn delete_once_at_reboot(path: &Path) -> Result<()> {
    use windows::Win32::Storage::FileSystem::{MoveFileExW, MOVEFILE_DELAY_UNTIL_REBOOT};
    // SAFETY: the path is a null-terminated buffer that lives through the call.
    unsafe {
        MoveFileExW(
            PCWSTR(crate::wide(&path.to_string_lossy()).as_ptr()),
            PCWSTR::null(),
            MOVEFILE_DELAY_UNTIL_REBOOT,
        )?;
    }
    Ok(())
}
