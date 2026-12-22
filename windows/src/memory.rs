//! Working set of the resident core.
//!
//! Loading checks every page of the mapped model, lexicon and index files once (format checks and
//! SHA-256), so right after a load all of them sit in the core's working set although decoding reads
//! a small part. Dropping the mapped pages after a load leaves them in the system's standby cache;
//! the pages decoding needs come back on their next read (a soft fault while they are cached).
//! Private memory is never trimmed from the working set, so nothing is written to the page file; what can be
//! rebuilt is freed instead.
use std::ffi::c_void;
use windows::Win32::System::Memory::{VirtualQuery, VirtualUnlock, MEMORY_BASIC_INFORMATION, MEM_COMMIT, MEM_MAPPED};

/// Lexicon and model loads of this process so far.
pub(crate) fn resource_loads() -> u64 {
    shanjie_core::ffi::shanjie_windows_resource_loads(0) + shanjie_core::ffi::shanjie_windows_resource_loads(1)
}

/// Removes the pages of every committed mapped view from this process's working set. Returns the bytes covered.
pub(crate) fn trim_mapped_views() -> usize {
    let mut address = 0usize;
    let mut covered = 0usize;
    loop {
        let mut info = MEMORY_BASIC_INFORMATION::default();
        let size = std::mem::size_of::<MEMORY_BASIC_INFORMATION>();
        if unsafe { VirtualQuery(Some(address as *const c_void), &mut info, size) } != size {
            break;
        }
        if info.State == MEM_COMMIT && info.Type == MEM_MAPPED {
            // VirtualUnlock of a range that is not locked fails with ERROR_NOT_LOCKED and removes its pages from the working set.
            let _ = unsafe { VirtualUnlock(info.BaseAddress, info.RegionSize) };
            covered += info.RegionSize;
        }
        match (info.BaseAddress as usize).checked_add(info.RegionSize) {
            Some(next) if next > address => address = next,
            _ => break,
        }
    }
    covered
}

static STARTED: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
/// Seconds since `STARTED` of the last client request.
static LAST_REQUEST: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
const IDLE_TRIM: std::time::Duration = std::time::Duration::from_secs(10 * 60);

fn now() -> u64 {
    STARTED.get_or_init(std::time::Instant::now).elapsed().as_secs()
}

/// Time since the last client request.
pub(crate) fn idle() -> std::time::Duration {
    std::time::Duration::from_secs(now().saturating_sub(LAST_REQUEST.load(std::sync::atomic::Ordering::Relaxed)))
}

/// Records client activity for `start_idle_trim`.
pub(crate) fn touch() {
    LAST_REQUEST.store(now(), std::sync::atomic::Ordering::Relaxed);
}

/// Frees working memory and caches the next key rebuilds; composition, candidates and pending work stay.
pub(crate) fn release_caches(engine: &mut crate::engine::Engine) {
    // SAFETY: `handle` is null, which the call accepts, or the live handle of the engine borrowed here exclusively.
    unsafe { shanjie_core::ffi::shanjie_engine_trim_memory(engine.handle) };
}

/// Once after every ten idle minutes, gives back what typing read or built: `release_caches` frees the engines'
/// rebuildable caches, and the mapped views go back to the standby cache.
pub(crate) fn start_idle_trim(release_caches: impl Fn() + Send + 'static) {
    touch();
    let _ = std::thread::Builder::new().name("Featherkey idle trim".into()).spawn(move || {
        let mut trimmed_after = None;
        loop {
            let last = LAST_REQUEST.load(std::sync::atomic::Ordering::Relaxed);
            let left = IDLE_TRIM.saturating_sub(idle());
            if trimmed_after == Some(last) {
                // Nobody typed since: the next trim is at least ten minutes away.
                std::thread::sleep(IDLE_TRIM);
            } else if left.is_zero() {
                release_caches();
                trim_mapped_views();
                trimmed_after = Some(last);
            } else {
                std::thread::sleep(left);
            }
        }
    });
}

/// Runs `load` and trims the mapped views when it loaded a lexicon or model.
pub(crate) fn after_load<T>(load: impl FnOnce() -> T) -> T {
    let before = resource_loads();
    let value = load();
    if resource_loads() != before {
        trim_mapped_views();
    }
    value
}
