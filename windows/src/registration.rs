use crate::installation::{PROFILE, STANDARD};
use windows::{
    core::{Result, GUID, PCWSTR},
    Win32::{
        Foundation::*,
        System::{Com::*, LibraryLoader::GetModuleFileNameW, Registry::*},
        UI::TextServices::*,
    },
};

pub const SERVICE: GUID = GUID::from_u128(0x8912696e8a314df3a7bc0261f3b6a147);

// Immersive/COM-less are required before WinUI, Store and Windows Terminal hosts list the TIP.
pub(crate) const CATEGORIES: [GUID; 7] = [
    GUID_TFCAT_TIP_KEYBOARD,
    GUID_TFCAT_TIPCAP_UIELEMENTENABLED,
    GUID_TFCAT_TIPCAP_INPUTMODECOMPARTMENT,
    GUID_TFCAT_TIPCAP_SYSTRAYSUPPORT,
    GUID_TFCAT_TIPCAP_IMMERSIVESUPPORT,
    GUID_TFCAT_TIPCAP_COMLESS,
    GUID_TFCAT_DISPLAYATTRIBUTEPROVIDER,
];

unsafe fn value(path: &str, name: PCWSTR, text: &str) -> Result<()> {
    let mut key = HKEY::default();
    RegCreateKeyExW(
        HKEY_LOCAL_MACHINE,
        PCWSTR(crate::wide(path).as_ptr()),
        Some(0),
        None,
        REG_OPTION_NON_VOLATILE,
        KEY_WRITE,
        None,
        &mut key,
        None,
    )
    .ok()?;
    let wide = crate::wide(text);
    let bytes = std::slice::from_raw_parts(wide.as_ptr().cast(), wide.len() * 2);
    let result = RegSetValueExW(key, name, Some(0), REG_SZ, Some(bytes));
    let _ = RegCloseKey(key);
    result.ok()
}

fn parse_guid(text: &str) -> Option<GUID> {
    let hex: String = text
        .trim_matches(['{', '}'])
        .chars()
        .filter(|c| *c != '-')
        .collect();
    if hex.len() != 32 {
        return None;
    }
    u128::from_str_radix(&hex, 16).ok().map(GUID::from_u128)
}

pub unsafe fn register(module: HMODULE, remove: bool) -> Result<()> {
    let initialized = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    let result = (|| -> Result<()> {
        let profiles: ITfInputProcessorProfiles =
            CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER)?;
        let categories: ITfCategoryMgr =
            CoCreateInstance(&CLSID_TF_CategoryMgr, None, CLSCTX_INPROC_SERVER)?;
        let path = format!("Software\\Classes\\CLSID\\{}", crate::installer::SERVICE);
        if remove {
            let result = profiles.Unregister(&SERVICE);
            for category in CATEGORIES {
                let _ = categories.UnregisterCategory(&SERVICE, &category, &SERVICE);
            }
            let _ = RegDeleteTreeW(HKEY_LOCAL_MACHINE, PCWSTR(crate::wide(&path).as_ptr()));
            return result;
        }
        let mut buffer = [0u16; 32768];
        let count = GetModuleFileNameW(Some(module), &mut buffer);
        if count == 0 || count as usize == buffer.len() {
            return Err(windows::core::Error::from_thread());
        }
        let file = String::from_utf16(&buffer[..count as usize]).unwrap();
        value(&path, PCWSTR::null(), crate::brand::NAME)?;
        value(&(path.clone() + "\\InprocServer32"), PCWSTR::null(), &file)?;
        value(
            &(path + "\\InprocServer32"),
            PCWSTR(crate::wide("ThreadingModel").as_ptr()),
            "Apartment",
        )?;
        profiles.Register(&SERVICE)?;
        let name = crate::wide(crate::brand::NAME);
        profiles.AddLanguageProfile(
            &SERVICE,
            0x0404,
            &PROFILE,
            &name,
            &buffer[..count as usize + 1],
            0,
        )?;
        // Registered machine-wide; enabled for a user only when listed in their input list.
        profiles.EnableLanguageProfileByDefault(&SERVICE, 0x0404, &PROFILE, false)?;
        for category in CATEGORIES {
            categories.RegisterCategory(&SERVICE, &category, &SERVICE)?;
        }
        Ok(())
    })();
    if initialized.is_ok() {
        CoUninitialize();
    }
    result
}

/// Matches the current user's enabled state to the input list, then drops the profiles earlier versions
/// registered or left enabled (such as Eten). Runs after the list changed, so nothing listed loses its
/// registration.
pub fn sync_profiles(enable_standard: bool) -> crate::profile::Result<()> {
    let registered = crate::installation::registered_profiles(KEY_WOW64_64KEY)?;
    // SAFETY: COM is uninitialized only when this call initialized it, after the interface is released.
    unsafe {
        let initialized = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let result = update_profiles(&registered, enable_standard);
        if initialized.is_ok() {
            CoUninitialize();
        }
        result?;
    }
    let base = format!(
        "SOFTWARE\\Microsoft\\CTF\\TIP\\{}\\LanguageProfile\\0x00000404",
        crate::installer::SERVICE
    );
    for view in [KEY_WOW64_64KEY, KEY_WOW64_32KEY] {
        for (user, root) in [(false, HKEY_LOCAL_MACHINE), (true, HKEY_CURRENT_USER)] {
            let location = crate::registry_snapshot::Location::tree(user, view, base.clone());
            let Some(tree) = crate::registry_snapshot::capture(location)?.tree else {
                continue;
            };
            for guid in tree.children.keys() {
                if !guid.eq_ignore_ascii_case(STANDARD) {
                    crate::installer::delete_key(root, &format!("{base}\\{guid}"), view)?;
                }
            }
        }
    }
    Ok(())
}

unsafe fn update_profiles(registered: &[String], enable_standard: bool) -> Result<()> {
    let profiles: ITfInputProcessorProfiles =
        CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER)?;
    // TSF refuses to change a profile that is not registered; an uninstall may find it already gone.
    if enable_standard
        || registered
            .iter()
            .any(|guid| guid.eq_ignore_ascii_case(STANDARD))
    {
        profiles.EnableLanguageProfile(&SERVICE, 0x0404, &PROFILE, enable_standard)?;
    }
    for id in registered.iter().filter_map(|guid| parse_guid(guid)) {
        if id != PROFILE {
            profiles.RemoveLanguageProfile(&SERVICE, 0x0404, &id)?;
        }
    }
    Ok(())
}

#[no_mangle]
pub unsafe extern "C" fn sj_register(module: isize, remove: bool) -> i32 {
    match register(HMODULE(module as _), remove) {
        Ok(()) => 0,
        Err(e) => e.code().0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_guid_round_trips_braced_registry_names() {
        assert_eq!(parse_guid(STANDARD), Some(PROFILE));
        assert_eq!(
            parse_guid("{338145B4-047A-4564-A0DE-223DC22C1AE1}"),
            Some(GUID::from_u128(0x338145b4047a4564a0de223dc22c1ae1))
        );
        assert_eq!(parse_guid("not-a-guid"), None);
    }
}
