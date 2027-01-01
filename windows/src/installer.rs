use crate::{profile::Result, wide};
use sha2::{Digest, Sha256};
use std::{
    fs,
    os::windows::{fs::MetadataExt, process::CommandExt},
    path::{Path, PathBuf},
    process::Command,
};
use windows::{
    core::{w, BOOL, PCWSTR},
    Win32::{
        Foundation::*,
        System::{Com::*, Registry::*},
        UI::{TextServices::*, WindowsAndMessaging::*},
    },
};
mod cleanup;
mod cleanup_task;
pub mod hosts;
mod input_list;
mod journal;
mod language_list;
mod legacy;
mod logon_task;
pub mod models;
mod permissions;
mod personal_data;
pub mod progress;
mod scheduled_task;
mod staging;
mod start_menu;
#[cfg(test)]
mod tests;
mod transaction;
mod update_task;
pub use cleanup::remove_tree;
use cleanup::{children, purge_parked, retire_superseded, safe_tree, Leftover};
use input_list::{install_tips, remove_user_profiles, set_listed};
pub use input_list::{check_removable, profiles};
use staging::{stage_files, verified_package_with_hashes, worker_count};
#[cfg(test)]
use staging::{linked_copy, unchanged_data};
pub const SERVICE: &str = "{8912696E-8A31-4DF3-A7BC-0261F3B6A147}";
pub fn install_root() -> PathBuf {
    PathBuf::from(std::env::var_os("ProgramFiles").expect("Program Files")).join(crate::brand::FOLDER)
}
/// Where builds before the rename installed. An update retires it once the new install is in place.
pub fn legacy_root() -> PathBuf {
    PathBuf::from(std::env::var_os("ProgramFiles").expect("Program Files")).join(crate::brand::LEGACY_FOLDER)
}
/// A registered DLL this installer may replace or remove: the current install's or the one from before the rename.
fn owned_dll(dll: &Path, target: &Path) -> bool {
    dll.starts_with(target) || dll.starts_with(legacy_root())
}
/// The recorded choices of this install, or of the one from before the rename that it updates.
fn installed_state(target: &Path) -> Result<Option<crate::installation::Installed>> {
    match crate::installation::load(target)? {
        Some(state) => Ok(Some(state)),
        None if target == install_root() => crate::installation::load(&legacy_root()),
        None => Ok(None),
    }
}
fn files(root: &Path) -> Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    children(root, &mut out)?;
    Ok(out.into_iter().filter(|p| p.is_file()).collect())
}
fn digest(path: &Path) -> Result<String> {
    use std::io::Read;
    let mut file = fs::File::open(path)?;
    let mut hash = Sha256::new();
    let mut block = vec![0u8; 256 * 1024];
    loop {
        let read = file.read(&mut block)?;
        if read == 0 {
            break;
        }
        hash.update(&block[..read]);
    }
    Ok(format!("{:x}", hash.finalize()))
}
pub fn verified_package(package: &Path) -> Result<Vec<PathBuf>> {
    Ok(verified_package_with_hashes(package)?.0)
}
fn regsvr(dll: &Path, arch: &str, remove: bool) -> Result<()> {
    let system = if arch == "x64" {
        "System32"
    } else {
        "SysWOW64"
    };
    let executable = PathBuf::from(std::env::var_os("WINDIR").unwrap())
        .join(system)
        .join("regsvr32.exe");
    let mut command = Command::new(executable);
    command.creation_flags(0x08000000).arg("/s");
    if remove {
        command.arg("/u");
    }
    let status = command.arg(dll).status()?;
    if !status.success() {
        return Err(format!("TSF {arch} 註冊操作失敗：{status}").into());
    }
    Ok(())
}
fn registry_dll(view: REG_SAM_FLAGS) -> Result<Option<PathBuf>> {
    unsafe {
        let key = wide(&format!(
            "SOFTWARE\\Classes\\CLSID\\{SERVICE}\\InprocServer32"
        ));
        let mut handle = HKEY::default();
        let result = RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(key.as_ptr()),
            Some(0),
            KEY_READ | view,
            &mut handle,
        );
        if result == ERROR_FILE_NOT_FOUND {
            return Ok(None);
        }
        result.ok()?;
        let mut data = [0u16; 32768];
        let mut size = (data.len() * 2) as u32;
        let result = RegQueryValueExW(
            handle,
            None,
            None,
            None,
            Some(data.as_mut_ptr().cast()),
            Some(&mut size),
        );
        let _ = RegCloseKey(handle);
        result.ok()?;
        Ok(Some(PathBuf::from(String::from_utf16(
            &data[..size as usize / 2 - 1],
        )?)))
    }
}
const APP_KEY: &str = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Featherkey";
const RUN_KEY: &str = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Run";
/// Versions before the logon task started the core from this Run value; removing it keeps one launcher.
unsafe fn remove_run_entry() -> Result<()> {
    let mut key = HKEY::default();
    let status = RegOpenKeyExW(
        HKEY_LOCAL_MACHINE,
        PCWSTR(wide(RUN_KEY).as_ptr()),
        Some(0),
        KEY_SET_VALUE | KEY_WOW64_64KEY,
        &mut key,
    );
    if status == ERROR_FILE_NOT_FOUND {
        return Ok(());
    }
    status.ok()?;
    let status = RegDeleteValueW(key, w!("ShanjieCore"));
    let _ = RegCloseKey(key);
    if status == ERROR_FILE_NOT_FOUND {
        Ok(())
    } else {
        status.ok().map_err(Into::into)
    }
}
unsafe fn app_entry(target: &Path, binaries: &Path) -> Result<()> {
    let mut key = HKEY::default();
    RegCreateKeyExW(
        HKEY_LOCAL_MACHINE,
        PCWSTR(wide(APP_KEY).as_ptr()),
        Some(0),
        None,
        REG_OPTION_NON_VOLATILE,
        KEY_ALL_ACCESS | KEY_WOW64_64KEY,
        None,
        &mut key,
        None,
    )
    .ok()?;
    let result = (|| -> Result<()> {
        for (name, value) in [
            ("DisplayName", crate::brand::NAME.to_owned()),
            ("DisplayVersion", env!("CARGO_PKG_VERSION").to_owned()),
            ("InstallLocation", target.to_string_lossy().into_owned()),
            (
                "DisplayIcon",
                format!("{},0", binaries.join("ui").join("Featherkey.UI.exe").display()),
            ),
            (
                "UninstallString",
                format!(
                    "\"{}\" --uninstall",
                    binaries.join("ui").join("Featherkey.UI.exe").display()
                ),
            ),
        ] {
            let value = wide(&value);
            RegSetValueExW(
                key,
                PCWSTR(wide(name).as_ptr()),
                Some(0),
                REG_SZ,
                Some(std::slice::from_raw_parts(
                    value.as_ptr().cast(),
                    value.len() * 2,
                )),
            )
            .ok()?;
        }
        for name in ["NoModify", "NoRepair"] {
            RegSetValueExW(
                key,
                PCWSTR(wide(name).as_ptr()),
                Some(0),
                REG_DWORD,
                Some(&1u32.to_le_bytes()),
            )
            .ok()?;
        }
        Ok(())
    })();
    RegCloseKey(key).ok()?;
    result
}
pub fn resolve_list_standard(target: &Path) -> Result<bool> {
    let prior = installed_state(target)?.is_some()
        || !crate::installation::registered_profiles(KEY_WOW64_64KEY)?.is_empty();
    let listed = language_list::our_profiles(&language_list::read()?);
    Ok(crate::installation::should_list_standard(prior, &listed))
}
/// What the setup window shows before installing. Reads only, so it runs unelevated.
pub fn status(target: &Path) -> Result<serde_json::Value> {
    let locations = transaction::locations();
    let app = match crate::registry_snapshot::capture(locations[7].clone())?.tree {
        Some(tree) => Some(tree),
        // An update from before the rename still counts as an update; 善解輸入法 itself does not.
        None => legacy::app_entry(KEY_WOW64_64KEY)?,
    };
    let installed = app
        .as_ref()
        .and_then(|tree| tree.values.get("DisplayVersion"))
        .map(|value| {
            let units: Vec<u16> = value
                .bytes
                .chunks_exact(2)
                .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
                .collect();
            String::from_utf16_lossy(&units).trim_end_matches('\0').to_owned()
        });
    let registered64 = crate::installation::registered_only_standard(KEY_WOW64_64KEY)?;
    let registered32 = crate::installation::registered_only_standard(KEY_WOW64_32KEY)?;
    let listed = !language_list::our_profiles(&language_list::read()?).is_empty();
    Ok(serde_json::json!({
        "package_version": env!("CARGO_PKG_VERSION"),
        "installed_version": installed,
        "target": target,
        "registered64": registered64,
        "registered32": registered32,
        "listed": listed,
    }))
}
pub fn install(
    package: &Path,
    target: &Path,
    downloads: Option<&Path>,
) -> Result<usize> {
    reject_live_test_mutation()?;
    if !unsafe { windows::Win32::UI::Shell::IsUserAnAdmin().as_bool() } {
        return Err("請以系統管理員身分安裝輕羽注音。".into());
    }
    let _owner = install_owner()?;
    progress::step("Verify", "started", "");
    let (entries, hashes) = verified_package_with_hashes(package)?;
    progress::step("Verify", "succeeded", "");
    let list_standard = resolve_list_standard(target)?;
    safe_tree(target)?;
    safe_tree(&target.join("versions"))?;
    // Reject external registrations before staging any version.
    for view in [KEY_WOW64_64KEY, KEY_WOW64_32KEY] {
        if registry_dll(view)?
            .as_ref()
            .is_some_and(|path| !owned_dll(path, target))
        {
            return Err("既有輕羽注音 DLL 路徑超出安裝目錄。".into());
        }
    }
    fs::create_dir_all(target)?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_nanos();
    let dll64_hash = hashes
        .get(Path::new("x64/Featherkey.dll"))
        .map(String::as_str)
        .ok_or("安裝包缺少 x64/Featherkey.dll")?;
    let dll32_hash = hashes
        .get(Path::new("x86/Featherkey.dll"))
        .map(String::as_str)
        .ok_or("安裝包缺少 x86/Featherkey.dll")?;
    let version = format!("{}-{stamp:x}", &dll64_hash[..16]);
    let binaries = target.join("versions").join(&version);
    fs::create_dir_all(&binaries)?;
    if let Err(error) = stage_files(package, &entries, &binaries) {
        let _ = remove_tree(&binaries);
        return Err(error);
    }
    let placed = current_binaries()
        .and_then(|installed| models::place(package, downloads, installed.as_deref(), &binaries));
    if let Err(error) = placed {
        progress::step("Models", "failed", &error.to_string());
        let _ = remove_tree(&binaries);
        return Err(error);
    }
    let backup = target
        .join(".installer-recovery")
        .join(format!("{stamp:x}"));
    safe_tree(&target.join(".installer-recovery"))?;
    let result = transaction::execute(&mut transaction::Native {
        target,
        package,
        binaries: &binaries,
        version: &version,
        dll_hashes: (dll64_hash, dll32_hash),
        list_standard,
        backup: &backup,
        previous: None,
    });
    if let Err(error) = result {
        if transaction::rolled_back(&backup) {
            let _ = remove_tree(&binaries);
        }
        return Err(error);
    }
    // Only a fully validated transaction may retire an old version.
    progress::step("Cleanup", "started", "");
    let mut left = retire_superseded(target, &version, &backup)?;
    let empty = legacy::retire(target, &mut left)?;
    // A reinstall over an earlier uninstall replaces its cleanup with this one.
    cleanup_task::schedule(&left.paths, &empty)?;
    let pending = left.files;
    progress::step("Cleanup", "succeeded", "");
    // The downloaded packages' prediction indexes follow this version's lexicon.
    crate::model_store::reindex(&binaries.join("data"));
    Ok(pending)
}
fn install_owner() -> Result<InstallOwner> {
    use windows::Win32::System::Threading::*;
    let handle = unsafe { CreateMutexW(None, false, w!("Global\\ShanjieWindowsInstaller"))? };
    let status = unsafe { WaitForSingleObject(handle, 0) };
    if status != WAIT_OBJECT_0 && status != WAIT_ABANDONED {
        unsafe {
            CloseHandle(handle)?;
        }
        return Err("另一個輕羽注音安裝或移除作業正在進行，請稍後重試。".into());
    }
    Ok(InstallOwner(handle))
}
struct InstallOwner(HANDLE);
impl Drop for InstallOwner {
    fn drop(&mut self) {
        unsafe {
            let _ = windows::Win32::System::Threading::ReleaseMutex(self.0);
            let _ = CloseHandle(self.0);
        }
    }
}
pub enum UserData {
    Ask,
    Keep,
    Delete,
}
fn choose_data(policy: UserData) -> Option<bool> {
    match policy {
        UserData::Keep => Some(false),
        UserData::Delete => Some(true),
        UserData::Ask => unsafe {
            match MessageBoxW(None,w!("要一併移除個人詞庫、選字學習與設定嗎？\n\n是：移除程式與全部個人資料。\n否：移除程式與設定，保留詞庫和學習供重新安裝使用。\n取消：不進行解除安裝。"),w!("解除安裝輕羽注音"),MB_YESNOCANCEL|MB_ICONQUESTION|MB_DEFBUTTON3){IDYES=>Some(true),IDNO=>Some(false),_=>None}
        },
    }
}
pub(crate) fn delete_key(root: HKEY, name: &str, view: REG_SAM_FLAGS) -> Result<()> {
    unsafe {
        let mut h = HKEY::default();
        let status = RegOpenKeyExW(
            root,
            PCWSTR(wide(name).as_ptr()),
            Some(0),
            KEY_ALL_ACCESS | view,
            &mut h,
        );
        if status == ERROR_FILE_NOT_FOUND {
            return Ok(());
        }
        status.ok()?;
        let result = RegDeleteTreeW(h, None);
        let _ = RegCloseKey(h);
        result.ok()?;
        let status = RegDeleteKeyExW(root, PCWSTR(wide(name).as_ptr()), view.0, None);
        if status != ERROR_FILE_NOT_FOUND {
            status.ok()?;
        }
        Ok(())
    }
}
/// Version folder that TSF currently loads, from the 64-bit registration.
pub fn current_binaries() -> Result<Option<PathBuf>> {
    Ok(registry_dll(KEY_WOW64_64KEY)?
        .and_then(|dll| Some(dll.parent()?.parent()?.to_owned())))
}
pub fn uninstall(target: &Path, policy: UserData) -> Result<Option<usize>> {
    reject_live_test_mutation()?;
    if !unsafe { windows::Win32::UI::Shell::IsUserAnAdmin().as_bool() } {
        return Err("請以系統管理員身分解除安裝輕羽注音。".into());
    }
    let _owner = install_owner()?;
    check_removable()?;
    let Some(delete) = choose_data(policy) else {
        return Ok(None);
    };
    progress::step("Stop", "started", "");
    unsafe {
        remove_run_entry()?;
    }
    logon_task::TASK.remove()?;
    update_task::TASK.remove()?;
    if let Ok(entries) = fs::read_dir(target.join("versions")) {
        for entry in entries.flatten() {
            if entry.file_name() == ".deleted_files" {
                continue;
            }
            let core = entry.path().join("tools/featherkey-core.exe");
            if core.exists() {
                let _ = Command::new(core)
                    .arg("--stop")
                    .creation_flags(0x08000000)
                    .status();
            }
        }
    }
    progress::step("Stop", "succeeded", "");
    progress::step("Unregister", "started", "");
    safe_tree(target)?;
    profiles(true)?;
    unsafe {
        remove_user_profiles()?;
    }
    for (arch, view) in [("x64", KEY_WOW64_64KEY), ("x86", KEY_WOW64_32KEY)] {
        if let Some(dll) = registry_dll(view)? {
            if !owned_dll(&dll, target) {
                return Err("註冊 DLL 路徑超出輕羽注音安裝目錄。".into());
            }
            if dll.exists() {
                regsvr(&dll, arch, true)?;
            }
        }
        delete_key(
            HKEY_LOCAL_MACHINE,
            &format!("SOFTWARE\\Classes\\CLSID\\{SERVICE}"),
            view,
        )?;
        delete_key(HKEY_LOCAL_MACHINE, APP_KEY, view)?;
        delete_key(
            HKEY_LOCAL_MACHINE,
            &format!("SOFTWARE\\Microsoft\\CTF\\TIP\\{SERVICE}"),
            view,
        )?;
    }
    // Native TSF cleanup also works when the registered DLL has already disappeared.
    unsafe {
        let initialized = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        // The interfaces are released inside, before COM is uninitialized.
        let unregistered = (|| -> Result<()> {
            let p: ITfInputProcessorProfiles =
                CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER)?;
            let id = windows::core::GUID::from_u128(0x8912696e8a314df3a7bc0261f3b6a147);
            let _ = p.Unregister(&id);
            let categories: ITfCategoryMgr =
                CoCreateInstance(&CLSID_TF_CategoryMgr, None, CLSCTX_INPROC_SERVER)?;
            for category in crate::registration::CATEGORIES {
                let _ = categories.UnregisterCategory(&id, &category, &id);
            }
            Ok(())
        })();
        if initialized.is_ok() {
            CoUninitialize();
        }
        unregistered?;
    }
    delete_key(
        HKEY_CURRENT_USER,
        &format!("SOFTWARE\\Microsoft\\CTF\\TIP\\{SERVICE}"),
        REG_SAM_FLAGS(0),
    )?;
    progress::step("Unregister", "succeeded", "");
    progress::step("Remove", "started", "");
    let mut left = Leftover::default();
    let versions = target.join("versions");
    safe_tree(&versions)?;
    if versions.exists() {
        for entry in fs::read_dir(&versions)? {
            left.remove(&entry?.path())?;
        }
    }
    if target.exists() {
        for entry in fs::read_dir(target)? {
            let path = entry?.path();
            if path != versions {
                left.remove(&path)?;
            }
        }
    }
    let _ = fs::remove_dir(&versions);
    let _ = fs::remove_dir(target);
    let shortcut = start_menu::path()?;
    safe_tree(&shortcut)?;
    left.remove(&shortcut)?;
    start_menu::notify_change(&shortcut);
    let mut empty = vec![versions, target.to_owned()];
    empty.extend(legacy::retire(target, &mut left)?);
    // What open programs still hold goes at the next sign-in or restart, with the folders.
    cleanup_task::schedule(&left.paths, &empty)?;
    let mut pending = left.files + purge_parked(target);
    // A leftover exclusion is harmless; it must not stop the personal-data step.
    if let Err(error) = crate::wer::uninstall(pending != 0 || target.join("versions").exists()) {
        crate::runtime_log::io("wer.uninstall", &error);
    }
    progress::step("Remove", "succeeded", "");
    progress::step("Data", "started", "");
    let personal = crate::profile::folder();
    safe_tree(&personal)?;
    if delete {
        pending += remove_tree(&personal)? + purge_parked(&personal);
    } else if personal.exists() {
        pending += purge_parked(&personal) + personal_data::remove_settings(&personal)?;
    }
    progress::step("Data", "succeeded", "");
    Ok(Some(pending))
}

fn reject_live_test_mutation() -> Result<()> {
    if std::env::var("SHANJIE_TEST_PROFILE").as_deref() == Ok("1") {
        return Err("隔離驗證不可變更真實輸入法安裝或語言清單。".into());
    }
    Ok(())
}
pub fn record_manager_failure(message: &str) -> Result<PathBuf> {
    let root = crate::profile::folder().join("installer-logs");
    safe_tree(&root)?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_nanos();
    let folder = root.join(format!("{}-{stamp:x}", std::process::id()));
    fs::create_dir_all(&folder)?;
    journal::error(&folder, "Manager", message)?;
    Ok(folder)
}
