//! Checkpoint every install effect before touching registration or launch paths.
use super::*;
#[path = "rollback.rs"]
mod rollback;
use crate::registry_snapshot::{self, Location, Saved};
use serde::{Deserialize, Serialize};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Register,
    Profiles,
    LaunchPaths,
    AppEntry,
    Login,
    Validate,
}
const PHASES: [Phase; 6] = [
    Phase::Register,
    Phase::Profiles,
    Phase::LaunchPaths,
    Phase::AppEntry,
    Phase::Login,
    Phase::Validate,
];
pub trait Effects {
    type Checkpoint;
    fn checkpoint(&mut self) -> Result<Self::Checkpoint>;
    fn apply(&mut self, phase: Phase) -> Result<()>;
    fn restore(&mut self, checkpoint: &Self::Checkpoint) -> Result<()>;
    fn failed(&mut self, _phase: Option<Phase>, _message: &str) -> Result<()> {
        Ok(())
    }
    fn succeeded(&mut self, _phase: Phase) -> Result<()> {
        Ok(())
    }
    fn log_directory(&self) -> Option<&Path> {
        None
    }
}
pub fn execute<E: Effects>(effects: &mut E) -> Result<()> {
    let checkpoint = match effects.checkpoint() {
        Ok(saved) => saved,
        Err(error) => {
            let logged = effects.failed(None, &error.to_string());
            return Err(format!(
                "安裝初始化未完成：{error}{}{}",
                log_failure(logged),
                log_path(effects)
            )
            .into());
        }
    };
    for phase in PHASES {
        if let Err(error) = effects.apply(phase).and_then(|_| effects.succeeded(phase)) {
            let logged = effects.failed(Some(phase), &error.to_string());
            let logging = log_failure(logged);
            return match effects.restore(&checkpoint) {
                Ok(()) => Err(format!("安裝未完成，已回復安裝前狀態：{error}{logging}{}",log_path(effects)).into()),
                Err(rollback) => Err(format!(
                    "安裝未完成：{error}；回復仍有失敗項目：{rollback}。相關版本與回復紀錄已保留。{logging}{}",log_path(effects)
                )
                .into()),
            };
        }
    }
    Ok(())
}
fn log_failure(result: Result<()>) -> String {
    result.err().map_or(String::new(), |error| {
        format!("\n另有紀錄保存失敗：{error}")
    })
}
fn log_path<E: Effects>(effects: &E) -> String {
    effects
        .log_directory()
        .map_or(String::new(), |path| format!("\n紀錄：{}", path.display()))
}
#[derive(Clone, Serialize, Deserialize)]
struct FileState {
    path: PathBuf,
    bytes: Option<Vec<u8>>,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Checkpoint {
    registry: Vec<Saved>,
    files: Vec<FileState>,
    /// Featherkey's profile GUIDs in the user's input list (the list itself is in `registry`).
    languages: Vec<String>,
    /// Task Scheduler XML of the logon task, absent in checkpoints written before it existed.
    #[serde(default)]
    task: Option<String>,
    /// Task Scheduler XML of the update check, absent in checkpoints written before it existed.
    #[serde(default)]
    update_task: Option<String>,
}
pub struct Native<'a> {
    pub target: &'a Path,
    pub package: &'a Path,
    pub binaries: &'a Path,
    pub version: &'a str,
    pub dll_hashes: (&'a str, &'a str),
    pub list_standard: bool,
    pub backup: &'a Path,
    pub previous: Option<Checkpoint>,
}
pub fn locations() -> Vec<Location> {
    let mut paths = Vec::new();
    for view in [KEY_WOW64_64KEY, KEY_WOW64_32KEY] {
        paths.push(Location::tree(
            false,
            view,
            format!("SOFTWARE\\Classes\\CLSID\\{SERVICE}"),
        ));
        paths.push(Location::tree(
            false,
            view,
            format!("SOFTWARE\\Microsoft\\CTF\\TIP\\{SERVICE}"),
        ));
        paths.push(Location::tree(
            true,
            view,
            format!("SOFTWARE\\Microsoft\\CTF\\TIP\\{SERVICE}"),
        ));
    }
    paths.push(Location::tree(
        true,
        REG_SAM_FLAGS(0),
        "Control Panel\\International\\User Profile",
    ));
    paths.push(Location::tree(false, KEY_WOW64_64KEY, APP_KEY));
    paths.push(Location::value(
        false,
        KEY_WOW64_64KEY,
        RUN_KEY,
        "ShanjieCore",
    ));
    // International settings and legacy TSF notifications maintain these lists.
    for path in [
        "Keyboard Layout\\Preload",
        "Keyboard Layout\\Substitutes",
        "SOFTWARE\\Microsoft\\CTF\\SortOrder",
        "SOFTWARE\\Microsoft\\CTF\\Assemblies",
    ] {
        paths.push(Location::tree(true, REG_SAM_FLAGS(0), path));
    }
    paths
}
pub fn atomic_file(path: &Path, bytes: &[u8]) -> Result<()> {
    use std::io::Write;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_nanos();
    let temporary = path.with_extension(format!("tmp-{}-{stamp:x}", std::process::id()));
    let result = (|| -> Result<()> {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temporary, path)?;
        Ok(())
    })();
    if temporary.exists() {
        let _ = remove_tree(&temporary);
    }
    result
}
fn save_files(target: &Path) -> Result<Vec<FileState>> {
    let mut paths: Vec<PathBuf> = [
        "installed.json",
        crate::installation::TIP_VERSION,
        "ui-path.txt",
        "manager-path.txt",
        "settings.cmd",
        "uninstall.cmd",
    ]
    .iter()
    .map(|name| target.join(name))
    .collect();
    paths.push(start_menu::path()?);
    paths
        .into_iter()
        .map(|path| {
            safe_tree(&path)?;
            let bytes = if path.try_exists()? {
                Some(fs::read(&path)?)
            } else {
                None
            };
            Ok(FileState { path, bytes })
        })
        .collect()
}
fn restore_file(state: &FileState) -> Result<()> {
    let actual = if state.path.try_exists()? {
        Some(fs::read(&state.path)?)
    } else {
        None
    };
    if actual == state.bytes {
        return Ok(());
    }
    if state.path.exists() && remove_tree(&state.path)? != 0 {
        return Err(format!("啟動檔案仍在使用中：{}", state.path.display()).into());
    }
    if let Some(bytes) = &state.bytes {
        atomic_file(&state.path, bytes)?;
    }
    let actual = if state.path.try_exists()? {
        Some(fs::read(&state.path)?)
    } else {
        None
    };
    if actual != state.bytes {
        return Err("安裝檔案回復校驗失敗。".into());
    }
    if state.path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("lnk")) {
        start_menu::notify_change(&state.path);
    }
    Ok(())
}
impl Effects for Native<'_> {
    type Checkpoint = Checkpoint;
    fn checkpoint(&mut self) -> Result<Checkpoint> {
        journal::event(
            self.backup,
            "Checkpoint",
            "started",
            "保存註冊、語言清單及啟動檔案",
        )?;
        let registry = locations()
            .into_iter()
            .map(registry_snapshot::capture)
            .collect::<Result<Vec<_>>>()?;
        let registry = permissions::repair(self.target, self.backup, registry)?;
        let checkpoint = Checkpoint {
            registry,
            files: save_files(self.target)?,
            languages: language_list::our_profiles(&language_list::read()?),
            task: logon_task::TASK.read()?,
            update_task: update_task::TASK.read()?,
        };
        fs::create_dir_all(self.backup)?;
        atomic_file(
            &self.backup.join("checkpoint.json"),
            &serde_json::to_vec_pretty(&checkpoint)?,
        )?;
        self.previous = Some(checkpoint.clone());
        journal::event(self.backup, "Checkpoint", "succeeded", "")?;
        Ok(checkpoint)
    }
    fn apply(&mut self, phase: Phase) -> Result<()> {
        fs::write(self.backup.join("phase.txt"), format!("{phase:?}"))?;
        journal::event(self.backup, &format!("{phase:?}"), "started", "")?;
        match phase {
            Phase::Register => {
                // The checkpoint precedes the attempt, including partial regsvr failure.
                for arch in ["x64", "x86"] {
                    regsvr(&self.binaries.join(arch).join("Featherkey.dll"), arch, false)?;
                }
            }
            Phase::Profiles => set_listed(self.list_standard)?,
            Phase::LaunchPaths => {
                atomic_file(
                    &self.target.join("ui-path.txt"),
                    format!("versions\\{}\\ui\\Featherkey.UI.exe", self.version).as_bytes(),
                )?;
                atomic_file(
                    &self.target.join("manager-path.txt"),
                    format!("versions\\{}\\tools\\featherkey-manager.exe", self.version).as_bytes(),
                )?;
                for name in ["settings.cmd", "uninstall.cmd"] {
                    atomic_file(&self.target.join(name), &fs::read(self.package.join("scripts").join(name))?)?;
                }
                let installed = crate::installation::Installed {
                    version: self.version.into(),
                };
                atomic_file(
                    &self.target.join("installed.json"),
                    &serde_json::to_vec_pretty(&installed)?,
                )?;
                let shortcut = start_menu::path()?;
                start_menu::write(&shortcut, &self.binaries.join("ui/Featherkey.UI.exe"))?;
            }
            Phase::AppEntry => unsafe {
                app_entry(self.target, self.binaries)?;
            },
            Phase::Login => {
                logon_task::TASK.register(&logon_task::definition(
                    &self.binaries.join("tools/featherkey-core.exe"),
                ))?;
                update_task::TASK.register(&update_task::definition(
                    &self.binaries.join("ui/Featherkey.UI.exe"),
                ))?;
                unsafe { remove_run_entry()? };
            }
            Phase::Validate => {
                let listed = language_list::our_profiles(&language_list::read()?);
                let registered64 = crate::installation::registered_profiles(KEY_WOW64_64KEY)?;
                let registered32 = crate::installation::registered_profiles(KEY_WOW64_32KEY)?;
                atomic_file(
                    &self.backup.join("validation.json"),
                    &serde_json::to_vec_pretty(
                        &serde_json::json!({"expected_listed":self.list_standard,"registered64":registered64,"registered32":registered32,"listed":listed,"dll64":registry_dll(KEY_WOW64_64KEY)?,"dll32":registry_dll(KEY_WOW64_32KEY)?}),
                    )?,
                )?;
                for (arch, view, expected_hash) in [("x64", KEY_WOW64_64KEY, self.dll_hashes.0), ("x86", KEY_WOW64_32KEY, self.dll_hashes.1)] {
                    let dll = self.binaries.join(arch).join("Featherkey.dll");
                    if registry_dll(view)?.as_ref() != Some(&dll)
                        || !crate::installation::registered_only_standard(view)?
                        || digest(&dll)? != expected_hash
                    {
                        return Err(format!("{arch} 安裝註冊校驗失敗。").into());
                    }
                }
                let expected: Vec<String> = if self.list_standard {
                    vec![crate::installation::STANDARD.to_owned()]
                } else {
                    Vec::new()
                };
                if listed != expected {
                    return Err(format!("Windows 輸入法清單校驗失敗：預期 {:?}，實際 {:?}。", expected, listed).into());
                }
                let state = crate::installation::load(self.target)?.ok_or("安裝配置尚未保存。")?;
                if state.version != self.version {
                    return Err("安裝配置校驗失敗。".into());
                }
                for (name, expected) in [
                    (
                        "ui-path.txt",
                        format!("versions\\{}\\ui\\Featherkey.UI.exe", self.version),
                    ),
                    (
                        "manager-path.txt",
                        format!("versions\\{}\\tools\\featherkey-manager.exe", self.version),
                    ),
                ] {
                    if fs::read_to_string(self.target.join(name))? != expected
                        || !self.target.join(expected).is_file()
                    {
                        return Err("啟動程式路徑校驗失敗。".into());
                    }
                }
                let shortcut = start_menu::path()?;
                if !start_menu::matches(&shortcut, &self.binaries.join("ui/Featherkey.UI.exe"))? {
                    return Err("開始選單捷徑校驗失敗。".into());
                }
                let app =
                    registry_snapshot::capture(Location::tree(false, KEY_WOW64_64KEY, APP_KEY))?;
                if app
                    .tree
                    .as_ref()
                    .and_then(|tree| tree.values.get("DisplayVersion"))
                    .map(|v| v.bytes.clone())
                    != Some(
                        crate::wide(env!("CARGO_PKG_VERSION"))
                            .into_iter()
                            .flat_map(u16::to_le_bytes)
                            .collect(),
                    )
                {
                    return Err("Installed Apps 版本校驗失敗。".into());
                }
                let run = registry_snapshot::capture(Location::value(
                    false,
                    KEY_WOW64_64KEY,
                    RUN_KEY,
                    "ShanjieCore",
                ))?;
                if run
                    .tree
                    .as_ref()
                    .is_some_and(|tree| tree.values.contains_key("ShanjieCore"))
                    || !logon_task::TASK.read()?.is_some_and(|xml| {
                        logon_task::matches(&xml, &self.binaries.join("tools/featherkey-core.exe"))
                    })
                {
                    return Err("登入啟動排程校驗失敗。".into());
                }
                let stored = update_task::TASK.read()?;
                if !stored.as_deref().is_some_and(|xml| {
                    update_task::matches(xml, &self.binaries.join("ui/Featherkey.UI.exe"))
                }) {
                    // Rollback removes the task, so keep what Task Scheduler actually stored.
                    atomic_file(
                        &self.backup.join("update-task.xml"),
                        stored.unwrap_or_default().as_bytes(),
                    )?;
                    return Err("更新檢查排程校驗失敗。".into());
                }
                atomic_file(&self.backup.join("completed.txt"), b"committed")?;
            }
        }
        Ok(())
    }
    fn restore(&mut self, checkpoint: &Checkpoint) -> Result<()> {
        journal::event(self.backup, "Rollback", "started", "")?;
        let (mut failures, exact) = rollback::entries(
            checkpoint.languages.is_empty(),
            || rollback::all(&checkpoint.registry[..rollback::LIST], rollback::keeping_added),
            || language_list::restore(&checkpoint.languages, &mut || Ok(language_list::our_profiles(&language_list::read()?)), &mut install_tips),
        );
        // Exact metadata comes last, after the list notification.
        let from = if exact { 0 } else { rollback::LIST + 1 };
        failures.extend(rollback::all(&checkpoint.registry[from..], registry_snapshot::restore));
        if let Err(error) = logon_task::TASK.restore(checkpoint.task.as_deref()) {
            failures.push(format!("登入啟動排程：{error}"));
        }
        if let Err(error) = update_task::TASK.restore(checkpoint.update_task.as_deref()) {
            failures.push(format!("更新檢查排程：{error}"));
        }
        for file in &checkpoint.files {
            if let Err(error) = restore_file(file) {
                failures.push(error.to_string());
            }
        }
        match language_list::read() {
            Ok(actual) if language_list::our_profiles(&actual) == checkpoint.languages => {}
            Ok(_) => failures.push("回復後 Windows 輸入法清單仍與安裝前不同。".into()),
            Err(error) => failures.push(format!("回復後輸入法清單校驗：{error}")),
        }
        // Do not archive either version unless every rollback check succeeds.
        if failures.is_empty() {
            atomic_file(&self.backup.join("completed.txt"), b"rolled back")?;
            journal::event(self.backup, "Rollback", "succeeded", "")?;
            Ok(())
        } else {
            atomic_file(
                &self.backup.join("rollback-errors.txt"),
                failures.join("\n").as_bytes(),
            )?;
            journal::event(self.backup, "Rollback", "failed", &failures.join("；"))?;
            Err(failures.join("；").into())
        }
    }
    fn failed(&mut self, phase: Option<Phase>, message: &str) -> Result<()> {
        journal::error(
            self.backup,
            &phase.map_or("Checkpoint".into(), |phase| format!("{phase:?}")),
            message,
        )
    }
    fn succeeded(&mut self, phase: Phase) -> Result<()> {
        journal::event(self.backup, &format!("{phase:?}"), "succeeded", "")?;
        if phase == Phase::Validate {
            // The last fallible step publishes the complete version to loaded TSF instances.
            atomic_file(&self.target.join(crate::installation::TIP_VERSION), self.version.as_bytes())?;
        }
        Ok(())
    }
    fn log_directory(&self) -> Option<&Path> {
        Some(self.backup)
    }
}
pub fn rolled_back(backup: &Path) -> bool {
    fs::read(backup.join("completed.txt")).ok().as_deref() == Some(b"rolled back")
}
#[cfg(test)]
mod tests;
