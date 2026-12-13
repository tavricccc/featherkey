//! C ABI for the WinUI glass backdrop. Handles belong to the creating UI thread.
use super::{saved_tint, solid, Glass, HWND};

#[no_mangle]
pub extern "C" fn sj_glass_create(owner: isize) -> *mut Glass {
    // Verification only: exercise the solid fallback of systems without the glass APIs.
    if std::env::var_os("SHANJIE_TEST_PROFILE").is_some()
        && std::env::var("SHANJIE_TEST_GLASS_FAIL").as_deref() == Ok("1")
    {
        crate::bridge::failure("glass unavailable (test)");
        return std::ptr::null_mut();
    }
    let owner = (owner != 0).then_some(HWND(owner as _));
    match Glass::new(owner) {
        Ok(glass) => Box::into_raw(Box::new(glass)),
        Err(error) => {
            crate::bridge::failure(error.message());
            std::ptr::null_mut()
        }
    }
}

/// # Safety
/// Give this call read access to a live handle from `sj_glass_create` on its UI thread, or pass null.
#[no_mangle]
pub unsafe extern "C" fn sj_glass_window(glass: *mut Glass) -> isize {
    // SAFETY: The caller guarantees a readable handle or null for this call.
    unsafe { glass.as_ref() }.map_or(0, |g| g.window.0 as isize)
}

/// # Safety
/// Give this call exclusive access to a live handle from `sj_glass_create` on its UI thread, or pass null.
#[no_mangle]
pub unsafe extern "C" fn sj_glass_theme(
    glass: *mut Glass,
    dark: bool,
    solid: bool,
    tint: f32,
) -> bool {
    // SAFETY: The caller guarantees a live, exclusively borrowed handle or null.
    unsafe { glass.as_mut() }.is_some_and(|g| g.set_theme(dark, solid, tint).is_ok())
}
/// # Safety
/// Give this call exclusive access to a live handle from `sj_glass_create` on its UI thread, or pass null.
#[no_mangle]
pub unsafe extern "C" fn sj_glass_appearance(
    glass: *mut Glass,
    dark: bool,
    solid: bool,
    tint: f32,
    pure_black: bool,
) -> bool {
    // SAFETY: The caller guarantees a live, exclusively borrowed handle or null.
    unsafe { glass.as_mut() }
        .is_some_and(|g| g.set_appearance(dark, solid, tint, pure_black).is_ok())
}

#[no_mangle]
pub extern "C" fn sj_glass_saved_tint() -> f32 {
    saved_tint()
}

/// # Safety
/// Give this call exclusive access to a live handle from `sj_glass_create` on its UI thread, or pass null.
#[no_mangle]
pub unsafe extern "C" fn sj_glass_place(
    glass: *mut Glass,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    dpi: f32,
    above: isize,
) -> bool {
    // SAFETY: The caller guarantees a live, exclusively borrowed handle or null.
    unsafe { glass.as_mut() }
        .is_some_and(|g| g.place(x, y, width, height, dpi, HWND(above as _)).is_ok())
}

/// `state`: 0 hide now, 1 animate open, 2 animate close, 3 show now. Returns the animation length in ms.
/// # Safety
/// Give this call exclusive access to a live handle from `sj_glass_create` on its UI thread, or pass null.
#[no_mangle]
pub unsafe extern "C" fn sj_glass_state(glass: *mut Glass, state: u32, speed: f32) -> u32 {
    // SAFETY: The caller guarantees a live, exclusively borrowed handle or null.
    let Some(g) = (unsafe { glass.as_mut() }) else {
        return 0;
    };
    match state {
        0 => g.reset_hidden().map(|_| 0),
        1 => g.animate(true, speed),
        2 => g.animate(false, speed),
        _ => g.show_now().map(|_| 0),
    }
    .unwrap_or(0)
}

/// # Safety
/// Give this call read access to a live handle from `sj_glass_create` on its UI thread, or pass null.
#[no_mangle]
pub unsafe extern "C" fn sj_glass_cloak(glass: *mut Glass, on: bool) {
    // SAFETY: The caller guarantees a readable handle or null for this call.
    if let Some(g) = unsafe { glass.as_ref() } {
        g.cloak(on);
    }
}

#[no_mangle]
pub extern "C" fn sj_glass_solid() -> bool {
    solid()
}

/// # Safety
/// Pass null or transfer sole ownership of a live `sj_glass_create` handle on its UI thread. Never reuse it.
#[no_mangle]
pub unsafe extern "C" fn sj_glass_free(glass: *mut Glass) {
    if !glass.is_null() {
        // SAFETY: The caller transfers the original non-null Box allocation exactly once.
        drop(unsafe { Box::from_raw(glass) });
    }
}
