use shanjie_core::ffi::shanjie_shuangpin_validate;

/// Validates a custom Double Pinyin scheme buffer (1..=65536 bytes).
/// Returns 0 when valid; non-zero otherwise.
///
/// # Safety
/// If `data` is non-null, it must point to at least `len` readable bytes for the duration of the call.
#[no_mangle]
pub unsafe extern "C" fn sj_validate_shuangpin(data: *const u8, len: usize) -> i32 {
    // SAFETY: Caller guarantees `data` is null or valid for `len` bytes.
    unsafe { shanjie_shuangpin_validate(data, len) }
}
