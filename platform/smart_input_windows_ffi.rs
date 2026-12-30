/// Preserve the Windows display character independently of the phonetic key.
#[no_mangle]
pub unsafe extern "C" fn shanjie_windows_set_mixed_tolerance(engine: *mut ShanjieEngine, enabled: u32) -> i32 {
    if engine.is_null() || enabled > 1 { return SHANJIE_ERR_INVALID; }
    unsafe { (*engine).0.set_mixed_tolerance(enabled != 0); }
    SHANJIE_OK
}

#[no_mangle]
pub unsafe extern "C" fn shanjie_windows_set_mixed_english_writing(engine: *mut ShanjieEngine, enabled: u32) -> i32 {
    if engine.is_null() || enabled > 1 { return SHANJIE_ERR_INVALID; }
    unsafe { (*engine).0.set_mixed_english_writing(enabled != 0); }
    SHANJIE_OK
}

/// The user's own English writings, keyed by their letters in lower case without spaces.
pub fn windows_set_custom_writings(engine: &mut ShanjieEngine, writings: std::collections::HashMap<String, String>) {
    engine.0.set_custom_writings(writings);
}

pub fn windows_shift_mode(engine: &mut ShanjieEngine, to_english: bool, out: &mut *mut ShanjieOutput) -> i32 {
    guard(|| match engine.0.windows_shift_mode(to_english) {
        Ok(value) => unsafe { emit(&mut engine.0, value, out) },
        Err(_) => SHANJIE_ERR_INTERNAL,
    })
}

#[no_mangle]
pub unsafe extern "C" fn shanjie_windows_key_with_latin(engine: *mut ShanjieEngine, key: ShanjieKey, display: u32, out: *mut *mut ShanjieOutput) -> i32 {
    guard(|| {
        if !unsafe { clear_out(out) } || engine.is_null() { return SHANJIE_ERR_NULL; }
        let Some(key) = to_key(key) else { return SHANJIE_ERR_INVALID; };
        let engine = unsafe { &mut (*engine).0 };
        match engine.key_with_latin(key, char::from_u32(display).filter(|ch| ch.is_ascii_alphabetic())) {
            Ok(value) => unsafe { emit(engine, value, out) },
            Err(_) => SHANJIE_ERR_INTERNAL,
        }
    })
}

#[no_mangle]
pub unsafe extern "C" fn shanjie_windows_insert_space(engine: *mut ShanjieEngine, out: *mut *mut ShanjieOutput) -> i32 {
    guard(|| {
        if !unsafe { clear_out(out) } || engine.is_null() { return SHANJIE_ERR_NULL; }
        let engine = unsafe { &mut (*engine).0 };
        match engine.insert_literal_space() {
            Ok(value) => unsafe { emit(engine, value, out) },
            Err(_) => SHANJIE_ERR_INTERNAL,
        }
    })
}

#[no_mangle]
pub unsafe extern "C" fn shanjie_windows_set_mixed_input(
    engine: *mut ShanjieEngine,
    flags: u32,
) -> i32 {
    if engine.is_null() {
        return 1;
    }
    if flags > 1 {
        return 2;
    }
    unsafe { &mut (*engine).0 }.set_mixed_input(flags != 0);
    0
}

/// bit 0 = upstream English on, bit 1 = overwrite reverts, bit 2 = key order reverts, bit 3 = reversal guard.
#[no_mangle]
pub unsafe extern "C" fn shanjie_windows_set_upstream_english(engine: *mut ShanjieEngine, flags: u32) -> i32 {
    if engine.is_null() { return 1; }
    if flags > 15 { return 2; }
    match unsafe { &mut (*engine).0 }.set_upstream_english(flags & 1 != 0, flags & 2 != 0, flags & 4 != 0, flags & 8 != 0) {
        Ok(()) => 0,
        Err(_) => SHANJIE_ERR_INTERNAL,
    }
}

#[no_mangle]
pub unsafe extern "C" fn shanjie_windows_is_mixed_hint(engine: *const ShanjieEngine) -> u32 {
    if engine.is_null() { return 0; }
    unsafe { &(*engine).0 }.is_mixed_hint() as u32
}

#[no_mangle]
pub unsafe extern "C" fn shanjie_windows_is_mixed_pending(engine: *const ShanjieEngine) -> u32 {
    if engine.is_null() { return 0; }
    unsafe { &(*engine).0 }.is_mixed_pending() as u32
}

#[no_mangle]
pub unsafe extern "C" fn shanjie_windows_phonetic_pending(engine: *const ShanjieEngine) -> u32 {
    if engine.is_null() { return 0; }
    unsafe { (*engine).0.windows_phonetic_pending() as u32 }
}
