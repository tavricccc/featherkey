//! Start Menu (App List) shortcut for opening Featherkey settings without the taskbar menu.
use super::{remove_tree, safe_tree};
use crate::{profile::Result, wide};
use std::{
    fs,
    path::{Path, PathBuf},
};
use windows::{
    core::{Interface, PCWSTR},
    Win32::{
        Foundation::RPC_E_CHANGED_MODE,
        System::Com::{
            CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, IPersistFile,
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, STGM_READ,
        },
        UI::Shell::{
            FOLDERID_CommonPrograms, IShellLinkW, SHChangeNotify, SHGetKnownFolderPath, ShellLink,
            KF_FLAG_NO_PACKAGE_REDIRECTION, SHCNE_UPDATEDIR, SHCNF_PATHW, SLGP_RAWPATH,
        },
    },
};

const SHORTCUT_NAME: &str = "輕羽注音設定.lnk";
const DESCRIPTION: &str = "輕羽注音設定";

struct Com(bool);
impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: A successful CoInitializeEx on this thread owns one matching release.
            unsafe { CoUninitialize() };
        }
    }
}

fn init_com() -> Result<Com> {
    // SAFETY: Initializes COM on the current thread; the returned guard matches CoUninitialize.
    unsafe {
        let result = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        if result != RPC_E_CHANGED_MODE {
            result.ok()?;
        }
        Ok(Com(result.is_ok()))
    }
}

fn from_wide(buffer: &[u16]) -> String {
    let end = buffer
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..end])
}

fn normalize_path(path: &str) -> String {
    path.replace('/', "\\")
}

fn same_path(actual: &str, expected: &Path) -> bool {
    normalize_path(actual).eq_ignore_ascii_case(&normalize_path(&expected.to_string_lossy()))
}

/// Machine-wide Start Menu Programs shortcut path so the settings app appears in the App List.
pub(super) fn path() -> Result<PathBuf> {
    // SAFETY: SHGetKnownFolderPath allocates a CoTaskMem UTF-16 string freed below.
    unsafe {
        let folder = SHGetKnownFolderPath(
            &FOLDERID_CommonPrograms,
            KF_FLAG_NO_PACKAGE_REDIRECTION,
            None,
        )?;
        let base = folder.to_string();
        CoTaskMemFree(Some(folder.0.cast()));
        Ok(PathBuf::from(base?).join(SHORTCUT_NAME))
    }
}

/// Writes or atomically replaces a `.lnk` shortcut pointing to the current `Featherkey.UI.exe`.
pub(super) fn write(shortcut: &Path, ui_exe: &Path) -> Result<()> {
    safe_tree(shortcut)?;
    if let Some(parent) = shortcut.parent() {
        fs::create_dir_all(parent)?;
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_nanos();
    let temporary = shortcut.with_extension(format!("tmp-{}-{stamp:x}.lnk", std::process::id()));
    let result = (|| -> Result<()> {
        let _com = init_com()?;
        // SAFETY: All COM interfaces are created, used, and dropped within this STA guard.
        unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            let target = wide(&normalize_path(&ui_exe.to_string_lossy()));
            link.SetPath(PCWSTR(target.as_ptr()))?;
            if let Some(dir) = ui_exe.parent() {
                let workdir = wide(&normalize_path(&dir.to_string_lossy()));
                link.SetWorkingDirectory(PCWSTR(workdir.as_ptr()))?;
            }
            link.SetIconLocation(PCWSTR(target.as_ptr()), 0)?;
            let desc = wide(DESCRIPTION);
            link.SetDescription(PCWSTR(desc.as_ptr()))?;
            let persist: IPersistFile = link.cast()?;
            let dest = wide(&normalize_path(&temporary.to_string_lossy()));
            persist.Save(PCWSTR(dest.as_ptr()), true)?;
        }
        fs::rename(&temporary, shortcut)?;
        Ok(())
    })();
    if temporary.exists() {
        let _ = remove_tree(&temporary);
    }
    if result.is_ok() {
        notify_change(shortcut);
    }
    result
}

/// Verifies the shortcut exists and points to `ui_exe` with no extra arguments.
pub(super) fn matches(shortcut: &Path, ui_exe: &Path) -> Result<bool> {
    if !shortcut.is_file() {
        return Ok(false);
    }
    let _com = init_com()?;
    // SAFETY: All COM interfaces are created, used, and dropped within this STA guard.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        let persist: IPersistFile = link.cast()?;
        let source = wide(&normalize_path(&shortcut.to_string_lossy()));
        persist.Load(PCWSTR(source.as_ptr()), STGM_READ)?;

        let mut target = [0u16; 4096];
        link.GetPath(&mut target, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32)?;
        let mut args = [0u16; 1024];
        link.GetArguments(&mut args)?;
        let mut workdir = [0u16; 4096];
        link.GetWorkingDirectory(&mut workdir)?;
        let mut icon = [0u16; 4096];
        let mut icon_index = 0i32;
        link.GetIconLocation(&mut icon, &mut icon_index)?;

        Ok(same_path(&from_wide(&target), ui_exe)
            && from_wide(&args).is_empty()
            && ui_exe
                .parent()
                .is_none_or(|dir| same_path(&from_wide(&workdir), dir))
            && same_path(&from_wide(&icon), ui_exe)
            && icon_index == 0)
    }
}

pub(super) fn notify_change(shortcut: &Path) {
    if let Some(parent) = shortcut.parent() {
        let dir = wide(&parent.to_string_lossy());
        // SAFETY: `dir` is a valid NUL-terminated UTF-16 path for the duration of the call.
        unsafe {
            SHChangeNotify(
                SHCNE_UPDATEDIR,
                SHCNF_PATHW,
                Some(dir.as_ptr().cast()),
                None,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn common_programs_shortcut_path_ends_with_settings_lnk() {
        let shortcut = path().unwrap();
        assert_eq!(
            shortcut.file_name().and_then(|name| name.to_str()),
            Some(SHORTCUT_NAME)
        );
        assert!(shortcut.parent().is_some_and(Path::exists));
    }

    #[test]
    fn write_update_and_verify_shortcut_in_temp_dir() {
        let root = std::env::temp_dir().join(format!("shanjie-shortcut-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let old_ui = root.join("Program Files/Featherkey/versions/old/ui/Featherkey.UI.exe");
        let new_ui = root.join("Program Files/Featherkey/versions/new/ui/Featherkey.UI.exe");
        fs::create_dir_all(old_ui.parent().unwrap()).unwrap();
        fs::create_dir_all(new_ui.parent().unwrap()).unwrap();
        fs::write(&old_ui, b"old").unwrap();
        fs::write(&new_ui, b"new").unwrap();

        let shortcut = root.join(SHORTCUT_NAME);
        assert!(!matches(&shortcut, &old_ui).unwrap());

        write(&shortcut, &old_ui).unwrap();
        assert!(matches(&shortcut, &old_ui).unwrap());
        assert!(!matches(&shortcut, &new_ui).unwrap());

        // Snapshot bytes as transaction rollback does, then update to the new version.
        let saved_old = fs::read(&shortcut).unwrap();
        write(&shortcut, &new_ui).unwrap();
        assert!(matches(&shortcut, &new_ui).unwrap());
        assert!(!matches(&shortcut, &old_ui).unwrap());

        // Restoring the saved bytes points the shortcut back to the previous version.
        fs::write(&shortcut, &saved_old).unwrap();
        assert!(matches(&shortcut, &old_ui).unwrap());

        assert_eq!(remove_tree(&shortcut).unwrap(), 0);
        assert!(!shortcut.exists());
        fs::remove_dir_all(&root).unwrap();
    }
}
