//! The user's Windows input list: adding Standard Zhuyin and taking our entries out.
use super::*;

/// Uninstalling may not take a language's last input method: Windows would drop the language.
pub fn check_removable() -> Result<()> {
    sole_language(&language_list::read()?, "解除安裝")
}
fn sole_language(languages: &[language_list::Language], action: &str) -> Result<()> {
    if let Some(tag) = language_list::sole_language(languages) {
        let name = if tag.eq_ignore_ascii_case("zh-Hant-TW") {
            "中文（台灣）"
        } else {
            tag
        };
        return Err(format!(
            "{name}目前只有輕羽注音，移除後 Windows 會把這個語言一併拿掉。\n請先到「設定 > 時間與語言 > 語言與地區」為{name}加入其他輸入法（例如微軟注音），再{action}。沒有修改任何設定。"
        )
        .into());
    }
    Ok(())
}
/// Adds Standard Zhuyin to the user's input list (or preserves an empty list on upgrade), or removes all entries.
pub fn profiles(remove: bool) -> Result<()> {
    reject_live_test_mutation()?;
    let list_standard = if remove {
        false
    } else {
        resolve_list_standard(&install_root())?
    };
    set_listed(list_standard)
}
/// Leaves Standard Zhuyin (or nothing) in the user's input list and removes any retired entries (such as Eten).
/// Adds Standard before removing retired entries so a language never ends up without an input method midway.
pub(super) fn set_listed(list_standard: bool) -> Result<()> {
    let before = language_list::read()?;
    let current = language_list::our_profiles(&before);
    if !list_standard && !current.is_empty() {
        sole_language(&before, "移除")?;
    }
    let has_standard = current
        .iter()
        .any(|g| g.eq_ignore_ascii_case(crate::installation::STANDARD));
    if list_standard && !has_standard {
        let standard = [crate::installation::STANDARD.to_owned()];
        install_tips(&standard, false)?;
        // Nothing is taken away until Windows really lists Standard.
        if !language_list::absent_from(
            &language_list::our_profiles(&language_list::read()?),
            &standard,
        )
        .is_empty()
        {
            return Err("Windows 未將標準注音加入輸入法清單。".into());
        }
    }
    let remove: Vec<String> = current
        .into_iter()
        .filter(|g| !list_standard || !g.eq_ignore_ascii_case(crate::installation::STANDARD))
        .collect();
    if !remove.is_empty() {
        install_tips(&remove, true)?;
    }
    crate::registration::sync_profiles(list_standard)?;
    let after = language_list::our_profiles(&language_list::read()?);
    let expected: Vec<String> = if list_standard {
        vec![crate::installation::STANDARD.to_owned()]
    } else {
        Vec::new()
    };
    if after != expected {
        return Err(format!(
            "Windows 輸入法清單未更新：預期 {:?}，實際 {:?}。",
            expected, after
        )
        .into());
    }
    Ok(())
}
pub(super) fn install_tips(guids: &[String], remove: bool) -> Result<()> {
    if guids.is_empty() {
        return Ok(());
    }
    // SAFETY: the address is InstallLayoutOrTip from the loaded system DLL, called with its documented signature before the DLL is freed.
    unsafe {
        use windows::{
            core::PCSTR,
            Win32::System::LibraryLoader::{
                GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32,
            },
        };
        let module = LoadLibraryExW(w!("input.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32)?;
        let address = GetProcAddress(module, PCSTR(c"InstallLayoutOrTip".as_ptr().cast()))
            .ok_or("Windows 缺少 InstallLayoutOrTip。")?;
        let install: unsafe extern "system" fn(PCWSTR, u32) -> BOOL = std::mem::transmute(address);
        let result = install(
            PCWSTR(wide(&crate::installation::tips(guids)).as_ptr()),
            remove as u32,
        );
        FreeLibrary(module)?;
        if !result.as_bool() {
            return Err("Windows 無法更新輕羽注音清單。".into());
        }
    }
    Ok(())
}
pub(super) unsafe fn remove_user_profiles() -> Result<()> {
    use windows::core::PWSTR;
    let mut root = HKEY::default();
    let status = RegOpenKeyExW(
        HKEY_CURRENT_USER,
        w!("Control Panel\\International\\User Profile"),
        Some(0),
        KEY_READ,
        &mut root,
    );
    if status == ERROR_FILE_NOT_FOUND {
        return Ok(());
    }
    status.ok()?;
    let result = (|| -> Result<()> {
        let mut index = 0;
        loop {
            let mut language = [0u16; 256];
            let mut length = language.len() as u32;
            let status = RegEnumKeyExW(
                root,
                index,
                Some(PWSTR(language.as_mut_ptr())),
                &mut length,
                None,
                None,
                None,
                None,
            );
            if status == ERROR_NO_MORE_ITEMS {
                break;
            }
            status.ok()?;
            index += 1;
            let mut key = HKEY::default();
            RegOpenKeyExW(
                root,
                PCWSTR(language.as_ptr()),
                Some(0),
                KEY_QUERY_VALUE | KEY_SET_VALUE,
                &mut key,
            )
            .ok()?;
            let result = (|| -> Result<()> {
                let mut index = 0;
                loop {
                    let mut name = [0u16; 16384];
                    let mut length = name.len() as u32;
                    let status = RegEnumValueW(
                        key,
                        index,
                        Some(PWSTR(name.as_mut_ptr())),
                        &mut length,
                        None,
                        None,
                        None,
                        None,
                    );
                    if status == ERROR_NO_MORE_ITEMS {
                        break;
                    }
                    status.ok()?;
                    if String::from_utf16(&name[..length as usize])?
                        .to_ascii_uppercase()
                        .contains(&format!(":{SERVICE}"))
                    {
                        RegDeleteValueW(key, PCWSTR(name.as_ptr())).ok()?;
                    } else {
                        index += 1;
                    }
                }
                Ok(())
            })();
            RegCloseKey(key).ok()?;
            result?;
        }
        Ok(())
    })();
    RegCloseKey(root).ok()?;
    result
}
