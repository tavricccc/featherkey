//! The settings file: where it is, reading, writing and putting back a copy, and the presets shared as files.
use super::{failure, text};
use crate::profile::{self, Document};
use std::{
    ffi::{c_char, CString},
    path::Path,
    ptr,
};

#[no_mangle]
pub extern "C" fn sj_profile_path() -> *mut c_char {
    CString::new(profile::path().to_string_lossy().as_bytes())
        .unwrap()
        .into_raw()
}

#[no_mangle]
pub unsafe extern "C" fn sj_profile_load_text() -> *mut c_char {
    match profile::load(&profile::path()) {
        Ok(d) => CString::new(d.content()).unwrap().into_raw(),
        Err(e) => {
            failure(e);
            ptr::null_mut()
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn sj_profile_save(content: *const c_char) -> bool {
    let result = (|| -> profile::Result<()> {
        let document = Document::parse(text(content))?;
        let keyboard = document.number("input", "keyboard", 0);
        if crate::installation::keyboard(keyboard, crate::installation::available()) != keyboard {
            return Err("此鍵盤配置尚未安裝，請選擇可用配置。".into());
        }
        profile::save(&profile::path(), text(content))
    })();
    match result {
        Ok(()) => true,
        Err(e) => {
            failure(e);
            false
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn sj_profile_restore(snapshot: *const c_char) -> bool {
    match profile::restore(&profile::path(), Path::new(text(snapshot))) {
        Ok(()) => true,
        Err(e) => {
            failure(e);
            false
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn sj_profile_preset(content: *const c_char, windows: bool) -> *mut c_char {
    match profile::preset(text(content), windows) {
        Ok(s) => CString::new(s).unwrap().into_raw(),
        Err(e) => {
            failure(e);
            ptr::null_mut()
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn sj_profile_import(
    content: *const c_char,
    preset: *const c_char,
) -> *mut c_char {
    match profile::import_preset(text(content), text(preset)) {
        Ok(s) => CString::new(s).unwrap().into_raw(),
        Err(e) => {
            failure(e);
            ptr::null_mut()
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn sj_profile_export(
    content: *const c_char,
    name: *const c_char,
) -> *mut c_char {
    match profile::export_preset(text(content), text(name), env!("CARGO_PKG_VERSION")) {
        Ok(s) => CString::new(s).unwrap().into_raw(),
        Err(e) => {
            failure(e);
            ptr::null_mut()
        }
    }
}
