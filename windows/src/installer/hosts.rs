//! Programs of the signed-in session that still have an input method DLL loaded.
use super::owned_dll;
use crate::{brand, profile::Result, wide};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};
use windows::{
    core::{w, Owned, PCWSTR, PWSTR},
    Win32::{
        Foundation::HANDLE,
        Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW},
        System::{
            Diagnostics::ToolHelp::*,
            RemoteDesktop::ProcessIdToSessionId,
            Threading::{
                OpenProcess, QueryFullProcessImageNameW, TerminateProcess, PROCESS_NAME_WIN32,
                PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
            },
        },
    },
};

/// Shell hosts that never exit on their own and restart themselves when ended.
const SHELL_HOSTS: [&str; 4] = [
    "SearchHost.exe",
    "StartMenuExperienceHost.exe",
    "TextInputHost.exe",
    "ShellExperienceHost.exe",
];
/// Runs inside another program, whose name is the one the user knows.
const WEB_VIEW: &str = "msedgewebview2.exe";

struct Process {
    pid: u32,
    parent: u32,
    name: String,
}

/// Ends this user's shell hosts that still hold a retired DLL that cannot switch versions by itself. Runs unelevated.
pub fn restart_stale(current: &Path) -> Result<Vec<String>> {
    let mut ended = Vec::new();
    for process in session_processes()? {
        let stale = SHELL_HOSTS
            .iter()
            .any(|host| host.eq_ignore_ascii_case(&process.name))
            && loaded_dlls(process.pid)
                .iter()
                .any(|dll| !dll.starts_with(current) && !switches_versions(dll));
        if stale && terminate(process.pid) {
            ended.push(process.name);
        }
    }
    Ok(ended)
}

/// Display names of the programs that hold an installed DLL from outside `current`, sorted and without
/// repeats. Windows' own components are left out: the user cannot close or reopen them on purpose.
/// A process that cannot be inspected is skipped.
pub fn programs_in_use(target: &Path, current: Option<&Path>) -> Result<Vec<String>> {
    use std::{
        collections::HashMap,
        sync::{
            atomic::{AtomicUsize, Ordering},
            Mutex,
        },
    };
    let windows = std::env::var_os("SystemRoot").map(PathBuf::from);
    let processes = session_processes()?;
    // Filter out Windows components and our own processes before taking module snapshots,
    // and group by owner executable so multi-process apps stop scanning once one process matches.
    let mut owner_paths: HashMap<u32, Option<PathBuf>> = HashMap::new();
    let mut by_owner: HashMap<PathBuf, Vec<u32>> = HashMap::new();
    for process in &processes {
        let Some(owner) = visible_owner(process, &processes) else {
            continue;
        };
        let path = owner_paths.entry(owner.pid).or_insert_with(|| {
            executable(owner.pid).filter(|path| is_user_program(path, windows.as_deref()))
        });
        if let Some(path) = path {
            by_owner.entry(path.clone()).or_default().push(process.pid);
        }
    }
    let groups: Vec<(PathBuf, Vec<u32>)> = by_owner.into_iter().collect();
    let next = AtomicUsize::new(0);
    let names = Mutex::new(BTreeSet::new());
    let workers = super::worker_count(groups.len());
    std::thread::scope(|scope| {
        for _ in 0..workers {
            let groups = &groups;
            let next = &next;
            let names = &names;
            scope.spawn(move || loop {
                let index = next.fetch_add(1, Ordering::Relaxed);
                let Some((path, pids)) = groups.get(index) else {
                    break;
                };
                let holds_stale = pids.iter().any(|&pid| {
                    loaded_dlls(pid).iter().any(|dll| {
                        owned_dll(dll, target)
                            && !current.is_some_and(|current| dll.starts_with(current))
                    })
                });
                if holds_stale {
                    names.lock().unwrap().insert(display_name(path));
                }
            });
        }
    });
    Ok(names.into_inner().unwrap().into_iter().collect())
}

/// The program a web view belongs to, or the process itself. None when that program has already exited.
fn visible_owner<'a>(process: &'a Process, all: &'a [Process]) -> Option<&'a Process> {
    let mut owner = process;
    // Bounded by the process count: a reused process ID could otherwise form a loop.
    for _ in 0..all.len() {
        if !owner.name.eq_ignore_ascii_case(WEB_VIEW) {
            return Some(owner);
        }
        owner = all.iter().find(|other| other.pid == owner.parent)?;
    }
    None
}

fn is_user_program(path: &Path, windows: Option<&Path>) -> bool {
    let lower = |path: &Path| PathBuf::from(path.to_string_lossy().to_lowercase());
    let path = lower(path);
    let ours = path.file_name().is_none_or(|name| {
        let name = name.to_string_lossy();
        [brand::FOLDER, brand::LEGACY_FOLDER]
            .iter()
            .any(|brand| name.starts_with(&brand.to_lowercase()))
    });
    !ours && !windows.is_some_and(|windows| path.starts_with(lower(windows)))
}

fn display_name(path: &Path) -> String {
    file_description(path).unwrap_or_else(|| {
        path.file_stem()
            .unwrap_or(path.as_os_str())
            .to_string_lossy()
            .into_owned()
    })
}

/// The name Task Manager shows, from the executable's version resource.
fn file_description(path: &Path) -> Option<String> {
    let file = wide(&path.to_string_lossy());
    // SAFETY: `file` is NUL-terminated and outlives both calls, and `block` has room for the `size`
    // bytes the system asked for. VerQueryValueW returns pointers into `block`, which stays alive
    // and unmoved while they are read; lengths come from the same call. Both values are u16 data.
    unsafe {
        let size = GetFileVersionInfoSizeW(PCWSTR(file.as_ptr()), None);
        if size == 0 {
            return None;
        }
        let mut block = vec![0u32; (size as usize).div_ceil(4)];
        GetFileVersionInfoW(PCWSTR(file.as_ptr()), None, size, block.as_mut_ptr().cast()).ok()?;
        let query = |key: PCWSTR| {
            let mut value = std::ptr::null_mut();
            let mut length = 0;
            (VerQueryValueW(block.as_ptr().cast(), key, &mut value, &mut length).as_bool()
                && !value.is_null()
                && length > 0)
                .then_some((value.cast::<u16>().cast_const(), length as usize))
        };
        let (translation, bytes) = query(w!("\\VarFileInfo\\Translation"))?;
        if bytes < 4 {
            return None;
        }
        let (language, code_page) = (translation.read(), translation.add(1).read());
        let key = wide(&format!(
            "\\StringFileInfo\\{language:04x}{code_page:04x}\\FileDescription"
        ));
        let (text, length) = query(PCWSTR(key.as_ptr()))?;
        let text = until_nul(std::slice::from_raw_parts(text, length));
        let text = text.trim();
        (!text.is_empty()).then(|| text.to_owned())
    }
}

/// A DLL that exports `FeatherkeyCreateTipV1` hands its loaded instances over to the published version when they are idle.
/// A DLL that can no longer be read is treated as one that cannot, so its host restarts as before.
fn switches_versions(dll: &Path) -> bool {
    const EXPORT: &[u8] = b"FeatherkeyCreateTipV1\0";
    std::fs::read(dll).is_ok_and(|bytes| bytes.windows(EXPORT.len()).any(|window| window == EXPORT))
}

fn until_nul(text: &[u16]) -> String {
    let length = text.iter().position(|&c| c == 0).unwrap_or(text.len());
    String::from_utf16_lossy(&text[..length])
}

fn session(pid: u32) -> Option<u32> {
    let mut id = 0;
    // SAFETY: `id` is a valid output for the duration of the call.
    unsafe { ProcessIdToSessionId(pid, &mut id) }.ok()?;
    Some(id)
}

fn session_processes() -> Result<Vec<Process>> {
    let mine = session(std::process::id()).ok_or("無法取得目前的登入工作階段。")?;
    let mut found = Vec::new();
    // SAFETY: the snapshot is owned here and closed on drop; `entry` carries its size as required
    // and is only written by the calls it is passed to.
    unsafe {
        let snapshot = Owned::new(CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)?);
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut more = Process32FirstW(*snapshot, &mut entry).is_ok();
        while more {
            if session(entry.th32ProcessID) == Some(mine) {
                found.push(Process {
                    pid: entry.th32ProcessID,
                    parent: entry.th32ParentProcessID,
                    name: until_nul(&entry.szExeFile),
                });
            }
            more = Process32NextW(*snapshot, &mut entry).is_ok();
        }
    }
    Ok(found)
}

/// Input method DLLs, 64-bit or 32-bit, loaded in a process; empty when it may not be inspected.
fn loaded_dlls(pid: u32) -> Vec<PathBuf> {
    let mut found = Vec::new();
    // SAFETY: as in `session_processes`, with a module snapshot.
    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPMODULE | TH32CS_SNAPMODULE32, pid)
        else {
            return found;
        };
        let snapshot = Owned::new(snapshot);
        let mut module = MODULEENTRY32W {
            dwSize: std::mem::size_of::<MODULEENTRY32W>() as u32,
            ..Default::default()
        };
        let mut more = Module32FirstW(*snapshot, &mut module).is_ok();
        while more {
            let path = PathBuf::from(until_nul(&module.szExePath));
            if path.file_name().is_some_and(brand::is_dll) {
                found.push(path);
            }
            more = Module32NextW(*snapshot, &mut module).is_ok();
        }
    }
    found
}

fn executable(pid: u32) -> Option<PathBuf> {
    let mut path = vec![0u16; 32768];
    let mut length = path.len() as u32;
    // SAFETY: the process handle is owned here and closed on drop; `length` states the capacity of `path`.
    unsafe {
        let process: Owned<HANDLE> =
            Owned::new(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?);
        QueryFullProcessImageNameW(
            *process,
            PROCESS_NAME_WIN32,
            PWSTR(path.as_mut_ptr()),
            &mut length,
        )
        .ok()?;
    }
    Some(PathBuf::from(String::from_utf16_lossy(
        &path[..length as usize],
    )))
}

fn terminate(pid: u32) -> bool {
    // SAFETY: the handle is owned here and closed on drop. Callers only pass shell hosts that restart themselves.
    unsafe {
        OpenProcess(PROCESS_TERMINATE, false, pid)
            .map(|process| Owned::new(process))
            .is_ok_and(|process| TerminateProcess(*process, 0).is_ok())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use windows::Win32::{Foundation::FreeLibrary, System::LibraryLoader::LoadLibraryW};

    fn process(pid: u32, parent: u32, name: &str) -> Process {
        Process {
            pid,
            parent,
            name: name.to_owned(),
        }
    }
    #[test]
    fn a_loaded_dll_is_found_until_it_is_released() {
        let root = std::env::temp_dir().join(format!("featherkey-hosts-{}", std::process::id()));
        let dll = root.join("versions/old/x64").join(brand::DLL);
        fs::create_dir_all(dll.parent().unwrap()).unwrap();
        let system = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32");
        fs::copy(system.join("version.dll"), &dll).unwrap();
        let held = || {
            loaded_dlls(std::process::id())
                .iter()
                .any(|path| path.ends_with(Path::new("versions/old/x64").join(brand::DLL)))
        };
        assert!(!held());
        // SAFETY: a copy of a system DLL without its own state, released before its file is deleted.
        unsafe {
            let module = LoadLibraryW(PCWSTR(wide(&dll.to_string_lossy()).as_ptr())).unwrap();
            assert!(held());
            FreeLibrary(module).unwrap();
        }
        assert!(!held());
        fs::remove_dir_all(&root).unwrap();
    }
    #[test]
    fn a_web_view_is_reported_as_the_program_it_runs_in() {
        let all = [
            process(1, 0, "Chat.exe"),
            process(2, 1, WEB_VIEW),
            process(3, 2, WEB_VIEW),
            process(4, 99, WEB_VIEW),
            process(5, 6, WEB_VIEW),
            process(6, 5, WEB_VIEW),
        ];
        assert_eq!(visible_owner(&all[0], &all).unwrap().pid, 1);
        assert_eq!(visible_owner(&all[2], &all).unwrap().pid, 1);
        assert!(visible_owner(&all[3], &all).is_none());
        assert!(visible_owner(&all[4], &all).is_none());
    }
    #[test]
    fn windows_components_and_this_product_are_not_listed() {
        let windows = Some(Path::new(r"C:\WINDOWS"));
        for hidden in [
            r"C:\Windows\explorer.exe",
            r"C:\Windows\SystemApps\Client\SearchHost.exe",
            r"C:\Program Files\Featherkey\versions\a\ui\Featherkey.UI.exe",
            r"C:\Users\me\AppData\Local\Temp\ShanjieSetup-1\tools\featherkey-manager.exe",
        ] {
            assert!(!is_user_program(Path::new(hidden), windows), "{hidden}");
        }
        assert!(is_user_program(
            Path::new(r"C:\Program Files\Google\Chrome\Application\chrome.exe"),
            windows
        ));
    }
    #[test]
    fn names_come_from_the_version_resource_or_the_file_name() {
        let windows = PathBuf::from(std::env::var_os("SystemRoot").unwrap());
        assert!(file_description(&windows.join("explorer.exe")).is_some());
        assert_eq!(
            display_name(Path::new(r"C:\missing\Some App.exe")),
            "Some App"
        );
    }
}
