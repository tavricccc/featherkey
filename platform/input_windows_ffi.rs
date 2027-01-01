pub fn windows_set_full_punct(engine: &mut ShanjieEngine, mask: u32) {
    engine.0.set_windows_full_punct(mask);
}

#[no_mangle]
pub unsafe extern "C" fn shanjie_windows_reading(engine: *mut ShanjieEngine, commit: u32, out: *mut *mut ShanjieOutput) -> i32 {
    guard(|| {
        if !unsafe { clear_out(out) } || engine.is_null() || commit > 1 { return SHANJIE_ERR_NULL; }
        let engine = unsafe { &mut (*engine).0 };
        let output = if commit == 1 { engine.commit_candidate_reading() } else {
            let reading = engine.candidate_reading();
            Output { handled: true, commit: String::new(), cursor_utf16: reading.encode_utf16().count() as u32, preedit: reading,
                candidates: Vec::new(), selected: None, columns: 0, first: 0, total: 0, vertical: 0, english_run_utf16_start: 0, english_run_utf16_len: 0, active_span_utf16_start: 0, active_span_utf16_len: 0,
                candidate_keys: 0, user_word_marking: false, user_word_result: None }
        };
        unsafe { emit(engine, output, out) }
    })
}
#[no_mangle]
pub unsafe extern "C" fn shanjie_windows_is_prediction_row(engine: *mut ShanjieEngine) -> u32 {
    if engine.is_null() { return 0; }
    unsafe { (*engine).0.is_prediction_row() as u32 }
}
// Internal Rust query on the thread that owns the composition.
pub fn windows_pause_learning(engine: &mut ShanjieEngine) {
    engine.0.windows_pause_learning();
}
pub fn windows_benchmark_settings(engine: &ShanjieEngine) -> Option<crate::engine::WindowsBenchmarkSettings> {
    engine.0.windows_benchmark_settings()
}
pub fn windows_benchmark_idle(engine: &ShanjieEngine) -> bool { engine.0.windows_benchmark_idle() }
#[no_mangle]
pub unsafe extern "C" fn shanjie_windows_associate(engine: *mut ShanjieEngine, prefix: *const c_char, out: *mut *mut ShanjieOutput) -> i32 {
    guard(|| {
        if !unsafe { clear_out(out) } || engine.is_null() || prefix.is_null() { return SHANJIE_ERR_NULL; }
        let Ok(prefix) = unsafe { CStr::from_ptr(prefix) }.to_str() else { return SHANJIE_ERR_NULL; };
        let engine = unsafe { &mut (*engine).0 };
        let output = engine.associated_words(prefix);
        unsafe { emit(engine, output, out) }
    })
}
#[no_mangle]
pub unsafe extern "C" fn shanjie_windows_engine_new(data: *const c_char, personal: *const c_char, packs: u32, out: *mut *mut ShanjieEngine) -> i32 {
    guard(|| {
        if !unsafe { clear_out(out) } || data.is_null() { return SHANJIE_ERR_NULL; }
        let Ok(data) = unsafe { CStr::from_ptr(data) }.to_str() else { return SHANJIE_ERR_NULL; };
        let personal = if personal.is_null() { None } else {
            let Ok(text) = unsafe { CStr::from_ptr(personal) }.to_str() else { return SHANJIE_ERR_NULL; };
            Some(Path::new(text))
        };
        match Engine::new_with_personal(Path::new(data),Layout::Standard,personal,packs) {
            Ok(engine) => { unsafe { *out = Box::into_raw(Box::new(ShanjieEngine(engine))); } SHANJIE_OK },
            Err(_) => SHANJIE_ERR_LOAD,
        }
    })
}

// Internal Rust bridge. The upstream C constructor has no Windows personal dictionary argument.
pub fn windows_engine_new_shared(
    shared: &ShanjieShared, model: &Path, personal: Option<&Path>, packs: u32,
) -> Option<*mut ShanjieEngine> {
    Engine::new_with_personal_shared(&shared.0, model, Layout::Standard, personal, packs)
        .ok().map(|engine| Box::into_raw(Box::new(ShanjieEngine(engine))))
}
/// Loads the main model ahead of `windows_engine_load_lm`, which then uses it if the result is still held.
pub fn windows_preload_model(model: &Path, profile: u32) -> Option<impl Send + use<>> {
    crate::engine::windows_preload_lm(model, Profile::from_code(profile)?)
}
// Internal Rust bridge. The upstream C entry has no writing style, and loading before choosing one
// maps the wrong trigram table first.
pub fn windows_engine_load_lm(engine: &mut ShanjieEngine, model: &Path, profile: u32) -> bool {
    let Some(profile) = Profile::from_code(profile) else { return false };
    guard(|| match engine.0.windows_load_lm(model, profile) {
        Ok(()) => SHANJIE_OK,
        Err(_) => SHANJIE_ERR_LOAD,
    }) == SHANJIE_OK
}
