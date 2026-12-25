//! The calling process's token: whose core this is, and whether this host may start it.
use super::*;

#[repr(C)]
pub(crate) struct Security {
    pub(super) length: u32,
    pub(super) descriptor: Raw,
    pub(super) inherit: i32,
}
pub(crate) fn user_sid() -> io::Result<String> {
    // SAFETY: each out pointer is a live local or a buffer of the passed length, and the token and SID text are released once.
    unsafe {
        let mut token = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), 8, &mut token) == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut needed = 0;
        GetTokenInformation(token, 1, std::ptr::null_mut(), 0, &mut needed);
        // usize alignment is required by TOKEN_USER's embedded SID pointer.
        let mut buf = vec![0usize; (needed as usize + 7) / std::mem::size_of::<usize>()];
        let ok = GetTokenInformation(
            token,
            1,
            buf.as_mut_ptr().cast(),
            (buf.len() * std::mem::size_of::<usize>()) as u32,
            &mut needed,
        );
        CloseHandle(token);
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        let sid = *(buf.as_ptr() as *const Raw);
        let mut text = std::ptr::null_mut();
        if ConvertSidToStringSidW(sid, &mut text) == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut n = 0;
        while *text.add(n) != 0 {
            n += 1;
        }
        let result = String::from_utf16_lossy(std::slice::from_raw_parts(text, n));
        LocalFree(text.cast());
        Ok(result)
    }
}
/// Sandboxed WinUI/Store hosts cannot spawn or inspect the medium-integrity core.
pub(crate) fn app_container() -> bool {
    // SAFETY: the out pointers are live locals of the size passed, and the token is closed once.
    unsafe {
        let mut token = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), 8, &mut token) == 0 {
            return false;
        }
        let mut value = 0u32;
        let mut needed = 0;
        // TokenIsAppContainer = 29.
        let ok = GetTokenInformation(token, 29, (&mut value as *mut u32).cast(), 4, &mut needed);
        CloseHandle(token);
        ok != 0 && value != 0
    }
}
/// An elevated host (installer dialog, admin console) must not start the core: the core
/// would inherit the admin token and every ordinary app would then talk to it.
pub(crate) fn elevated() -> bool {
    // SAFETY: the out pointers are live locals of the size passed, and the token is closed once.
    unsafe {
        let mut token = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), 8, &mut token) == 0 {
            return false;
        }
        let mut value = 0u32;
        let mut needed = 0;
        // TokenElevation = 20.
        let ok = GetTokenInformation(token, 20, (&mut value as *mut u32).cast(), 4, &mut needed);
        CloseHandle(token);
        ok != 0 && value != 0
    }
}
