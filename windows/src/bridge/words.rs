//! The personal dictionary page: dictionary rows and English writings.
use super::{failure, text};
use crate::{profile, word_store};
use std::{
    ffi::{c_char, CString},
    path::Path,
    ptr,
};

fn reply(result: profile::Result<String>) -> *mut c_char {
    match result.and_then(|s| Ok(CString::new(s)?)) {
        Ok(s) => s.into_raw(),
        Err(e) => {
            failure(e);
            ptr::null_mut()
        }
    }
}

/// # Safety
/// `content` and `folder` must be valid NUL-terminated UTF-8 strings.
#[no_mangle]
pub unsafe extern "C" fn sj_dictionary_save(
    content: *const c_char,
    folder: *const c_char,
) -> *mut c_char {
    // SAFETY: the caller passes valid strings that outlive this call.
    let (content, folder) = unsafe { (text(content), text(folder)) };
    reply(profile::save_dictionary(content, Path::new(folder)))
}

/// The text of the page for a profile's content.
///
/// # Safety
/// `content` must be a valid NUL-terminated UTF-8 string.
#[no_mangle]
pub unsafe extern "C" fn sj_profile_words(content: *const c_char) -> *mut c_char {
    // SAFETY: the caller passes a valid string that outlives this call.
    reply(word_store::page_text(unsafe { text(content) }))
}

/// Saves a profile with the page's draft; returns the saved profile's content.
///
/// # Safety
/// All three must be valid NUL-terminated UTF-8 strings.
#[no_mangle]
pub unsafe extern "C" fn sj_profile_save_dictionary(
    content: *const c_char,
    draft: *const c_char,
    base: *const c_char,
) -> *mut c_char {
    // SAFETY: the caller passes valid strings that outlive this call.
    let (content, draft, base) = unsafe { (text(content), text(draft), text(base)) };
    reply(word_store::save_settings(content, draft, base))
}
