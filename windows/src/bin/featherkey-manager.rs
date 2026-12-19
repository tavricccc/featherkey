use featherkey_windows::{
    data_access,
    installer::{self, progress, UserData},
    profile::{self, Result},
    wide,
};
use windows::{
    core::{w, PCWSTR},
    Win32::{
        Foundation::*,
        UI::{Shell::*, WindowsAndMessaging::*},
    },
};

fn elevate(action: &str) -> Result<()> {
    unsafe {
        let executable = std::env::current_exe()?;
        let arguments = wide(&format!(
            "{action} --user-sid {}",
            featherkey_windows::installation::user_sid()?
        ));
        let file = wide(&executable.to_string_lossy());
        let mut info = SHELLEXECUTEINFOW {
            cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
            lpVerb: w!("runas"),
            lpFile: PCWSTR(file.as_ptr()),
            lpParameters: PCWSTR(arguments.as_ptr()),
            nShow: 0,
            ..Default::default()
        };
        ShellExecuteExW(&mut info)?;
        let process = info.hProcess; // SHELLEXECUTEINFOW is packed on x86.
        // This thread may own Shell/TSF windows. Keep dispatching messages and
        // stop waiting after ten minutes without terminating an active install.
        let waited = featherkey_windows::process_wait::wait_for_exit(
            process,
            std::time::Duration::from_secs(600),
        );
        if !process.is_invalid() {
            let _ = CloseHandle(process);
        }
        let code = waited?;
        if code != 0 {
            return Err(format!("操作未完成（退出碼 {code}）。").into());
        }
        Ok(())
    }
}
/// Elevated runs write into the user's data folder; what they and earlier versions leave there must
/// stay usable without elevation. The install goes on when this fails.
fn prepare_data_folder() {
    match data_access::ensure(&profile::folder()) {
        Ok(report) if report.failed > 0 => {
            eprintln!("個人資料夾有 {} 個項目未能修復權限。", report.failed);
        }
        Ok(_) => {}
        Err(error) => eprintln!("未能檢查個人資料夾的權限：{error}"),
    }
}
/// Unelevated follow-up: the elevated installer cannot start a user-level core.
fn after_update() {
    let Ok(Some(binaries)) = installer::current_binaries() else {
        return;
    };
    if let Err(error) = featherkey_windows::broker::start_installed(&binaries.join("data")) {
        eprintln!("常駐核心未能啟動：{error}");
    }
    if let Err(error) = profile::changed() {
        eprintln!("未能通知已開啟的視窗重新載入設定：{error}");
    }
    match installer::hosts::restart_stale(&binaries) {
        Ok(ended) if !ended.is_empty() => println!("已重新啟動仍使用舊版的系統元件：{}", ended.join("、")),
        Err(error) => eprintln!("未能重新啟動系統元件：{error}"),
        _ => {}
    }
}
/// Tells the setup window which programs still hold a DLL outside `current`; without a window, returns the line to
/// add to the outcome. The change itself is already done, so a failed lookup only leaves the list out.
fn report_in_use(target: &std::path::Path, current: Option<&std::path::Path>) -> String {
    let programs = installer::hosts::programs_in_use(target, current).unwrap_or_else(|error| {
        eprintln!("未能查詢使用中的程式：{error}");
        Vec::new()
    });
    if programs.is_empty() {
        return String::new();
    }
    if progress::connected() {
        progress::in_use(&programs);
        return String::new();
    }
    format!("\n仍在使用{}的程式：{}。", if current.is_some() { "舊版" } else { "輕羽注音" }, programs.join("、"))
}
fn announce(text: &str, dialog: bool) {
    println!("{text}");
    if progress::connected() {
        progress::finish(
            if text.starts_with("已取消") { "cancelled" } else { "succeeded" },
            text,
        );
    } else if dialog {
        unsafe {
            MessageBoxW(
                None,
                PCWSTR(wide(text).as_ptr()),
                w!("輕羽注音"),
                MB_OK | MB_ICONINFORMATION,
            );
        }
    }
}
fn run() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if let Some(at) = args.iter().position(|value| value == "--user-sid") {
        if args.get(at + 1).map(String::as_str)
            != Some(featherkey_windows::installation::user_sid()?.as_str())
        {
            return Err("請使用同一登入帳號提升權限，以便更新該帳號的輸入法清單。".into());
        }
    }
    if args.first().is_some_and(|action| action == "install") {
        prepare_data_folder();
    }
    if args.iter().any(|a|a=="install") {
        // Only tidies the file; the core migrates on every read, so a failure here must not stop the install.
        let profile=featherkey_windows::profile::path();
        if let Err(error)=featherkey_windows::profile::upgrade_file(&profile) {eprintln!("設定檔未改寫成新格式：{error}");}
        if let Err(error)=featherkey_windows::model_store::retire_unsupported(&profile) {eprintln!("未能檢查所選模型：{error}");}
    }
    // Where the setup window downloaded the built-in models the package leaves out, by SHA-256.
    let downloads = match args.iter().position(|value| value == "--models") {
        Some(at) => Some(std::path::PathBuf::from(
            args.get(at + 1).ok_or("--models 請指定下載資料夾。")?,
        )),
        None => None,
    };
    let forward_downloads = downloads
        .as_ref()
        .map_or(String::new(), |folder| format!(" --models \"{}\"", folder.display()));
    // The WinUI setup window reads results from its pipe instead of message boxes.
    let pipe = match args.iter().position(|value| value == "--progress") {
        Some(at) => {
            let name = args.get(at + 1).ok_or("--progress 請指定管道名稱。")?;
            if !progress::valid(name) {
                return Err("安裝進度管道名稱不合法。".into());
            }
            Some(name.clone())
        }
        None => None,
    };
    let report = pipe
        .as_ref()
        .map_or(" --dialog".to_owned(), |name| format!(" --progress {name}"));
    if args.first().is_some_and(|s| s == "--elevate") {
        if args.get(1).is_some_and(|action| action == "install") {
            elevate(&format!("install{forward_downloads}{report}"))?;
            after_update();
            return Ok(());
        }
        if args.get(1).is_some_and(|action| action == "model-add") {
            // The download folder is a path, which may hold spaces.
            let source = args.get(2).ok_or("請指定模型下載資料夾。")?;
            return elevate(&format!("model-add \"{source}\"{report}"));
        }
        if args.get(1).is_some_and(|action| action == "uninstall") {
            // Before UAC, so nothing is asked for a removal that cannot go ahead.
            installer::check_removable()?;
        }
        let mut forwarded = Vec::new();
        let mut rest = args[1..].iter();
        while let Some(value) = rest.next() {
            if value == "--progress" {
                rest.next();
            } else {
                forwarded.push(value.as_str());
            }
        }
        return elevate(&(forwarded.join(" ") + &report));
    }
    if let Some(name) = &pipe {
        progress::connect(name)?;
    }
    let dialog = args.iter().any(|s| s == "--dialog");
    let target = installer::install_root();
    if cfg!(target_pointer_width = "32")
        && args
            .first()
            .is_some_and(|s| s == "install" || s == "uninstall")
    {
        return Err("請使用 64 位元輕羽注音安裝工具。".into());
    }
    match args.first().map(String::as_str) {
        Some("verify-package") => {
            let path=args.get(1).ok_or("請指定安裝包目錄。")?;
            let files=installer::verified_package(std::path::Path::new(path))?;
            println!("PASS: {} verified package files, latest model only",files.len());
        }
        Some("install-status") => println!("{}", installer::status(&target)?),
        Some("models-needed") => {
            let package=std::env::current_exe()?.parent().unwrap().parent().unwrap().to_owned();
            let installed=installer::current_binaries()?;
            println!("{}",serde_json::to_string(&installer::models::needed(&package,installed.as_deref())?)?);
        }
        Some("models") => println!("{}",serde_json::to_string(&featherkey_windows::model_store::scan())?),
        Some("model-add") => {
            let source=args.get(1).ok_or("請指定模型下載資料夾。")?;
            let data=std::env::current_exe()?.parent().unwrap().parent().unwrap().join("data");
            let item=featherkey_windows::model_store::add(std::path::Path::new(source),&data)?;
            if progress::connected(){announce(&format!("已加入模型「{}」。",item.spec.name),false);}
            else{println!("{}",serde_json::to_string(&item)?);}
        }
        Some("model-remove") => {
            let id=args.get(1).ok_or("請指定模型識別。")?;
            featherkey_windows::model_store::remove(id)?;
            announce("已刪除模型。",dialog);
        }
        Some("apply-profile") => {
            let path=args.get(1).ok_or("請指定操作範本。")?;
            profile::apply_preset(std::path::Path::new(path))?;
            announce("已套用操作設定；詞庫、學習與外觀已保留。",dialog);
        }
        Some("refresh-runtime") => after_update(),
        Some("profiles") => installer::profiles(args.iter().any(|s|s=="--remove"))?,
        Some("install") => {
            let package=std::env::current_exe()?.parent().unwrap().parent().unwrap().to_owned();
            let was_installed = installer::current_binaries()?.is_some();
            let pending = installer::install(&package, &target, downloads.as_deref())?;
            // Without the new version's path every holder would count as outdated.
            let in_use = installer::current_binaries().ok().flatten().map_or(String::new(), |current| report_in_use(&target, Some(&current)));
            let mut summary = if was_installed {
                "已更新輕羽注音，並設定登入後啟動常駐核心。".to_owned()
            } else {
                "已完成輕羽注音安裝，並設定登入後啟動常駐核心。".to_owned()
            };
            if pending > 0 {
                summary.push_str(&format!("\n另有 {pending} 個仍被開啟中程式使用的檔案，會在重新登入或重新開機後自動刪除。"));
            }
            summary.push_str(&in_use);
            announce(&summary,dialog);
        }
        Some("uninstall") => {
            let delete=args.iter().any(|s|s=="--delete-user-data");let keep=args.iter().any(|s|s=="--keep-user-data");
            if delete&&keep{return Err("請只選一種個人資料處理方式。".into());}
            let policy=if delete{UserData::Delete}else if keep{UserData::Keep}else{UserData::Ask};
            let removed=installer::uninstall(&target,policy)?;
            let in_use=if removed.is_some(){report_in_use(&target,None)}else{String::new()};
            match removed {
                Some(0)=>announce("已移除輕羽注音、系統註冊與登入自動啟動設定，程式檔案已全部刪除。",dialog),
                Some(pending)=>announce(&format!("已移除輕羽注音、系統註冊與登入自動啟動設定。\n另有 {pending} 個仍被開啟中程式使用的檔案，會在重新登入或重新開機後自動刪除。{in_use}"),dialog),
                None=>announce("已取消解除安裝，沒有修改任何資料。",dialog),
            }
        }
        _=>return Err("用法：featherkey-manager [--elevate] install [--models 下載資料夾]；models-needed；model-add 下載資料夾；model-remove 模型識別；uninstall [--keep-user-data|--delete-user-data]；可加 --progress 管道；另支援 install-status、verify-package、apply-profile、profiles、refresh-runtime。".into()),
    }
    Ok(())
}
fn main() {
    if let Err(error) = run() {
        let recorded = installer::record_manager_failure(&error.to_string());
        if std::env::args().any(|value| value == "--user-sid") {
            // The log may be the first thing in the folder, created by this elevated run.
            prepare_data_folder();
        }
        let message = match recorded {
            Ok(folder) => {
                if error.to_string().contains("紀錄：") {
                    error.to_string()
                } else {
                    format!("{error}\n紀錄：{}", folder.display())
                }
            }
            Err(log) => format!("{error}\n另有紀錄保存失敗：{log}"),
        };
        eprintln!("{message}");
        progress::finish("failed", &message);
        if std::env::args().any(|s| s == "--dialog") {
            unsafe {
                MessageBoxW(
                    None,
                    PCWSTR(wide(&message).as_ptr()),
                    w!("輕羽注音操作未完成"),
                    MB_OK | MB_ICONERROR,
                );
            }
        }
        std::process::exit(1);
    }
}
