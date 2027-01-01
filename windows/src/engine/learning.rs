//! The learning store is shared between processes: one mutex, and a reload when a peer changed it.
use super::*;
use std::time::Duration;
use windows::Win32::{
    Foundation::WAIT_TIMEOUT,
    Storage::FileSystem::{
        FindCloseChangeNotification, FindFirstChangeNotificationW, FindNextChangeNotification,
        GetFileAttributesExW, GetFileExInfoStandard, FILE_NOTIFY_CHANGE_FILE_NAME,
        FILE_NOTIFY_CHANGE_LAST_WRITE, FILE_NOTIFY_CHANGE_SIZE, WIN32_FILE_ATTRIBUTE_DATA,
    },
    System::Threading::GetCurrentThreadId,
};

/// Write time and size of a file, or `None` while there is none.
type FileState = Option<(u64, u64)>;
#[derive(Clone, Copy, Default, PartialEq)]
pub(super) struct StoreStamp {
    /// Rewritten when the user clears what was learned.
    epoch: FileState,
    /// The learning file and the confirmed-word file: a peer's write to either reopens the store.
    records: [FileState; 2],
}
/// Watches the profile folder, so most keys need not ask for the files: with a few file system filters installed that
/// took a third of a key. Changes are reported before their writer releases the learning mutex.
pub(super) struct Watch {
    changes: HANDLE,
    /// The system drops the watch together with the thread that set it.
    thread: u32,
    checked: Instant,
}
impl Watch {
    /// For folders on a file system that does not report changes.
    const MAX_AGE: Duration = Duration::from_secs(1);
    fn new(folder: &Path) -> Option<Self> {
        let path: Vec<u16> = folder.as_os_str().encode_wide().chain([0]).collect();
        let changes =
            FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_SIZE | FILE_NOTIFY_CHANGE_LAST_WRITE;
        // SAFETY: the path is null-terminated; the returned handle is owned by this watch.
        let changes =
            unsafe { FindFirstChangeNotificationW(PCWSTR(path.as_ptr()), true, changes) }.ok()?;
        Some(Self {
            changes,
            // SAFETY: has no preconditions.
            thread: unsafe { GetCurrentThreadId() },
            checked: Instant::now(),
        })
    }
    /// Whether nothing was written since the last call. Otherwise it watches again first, so a write during the
    /// caller's check is reported next time.
    fn quiet(watch: &mut Option<Self>, folder: &Path) -> bool {
        // SAFETY: has no preconditions.
        let usable = |w: &&mut Self| w.thread == unsafe { GetCurrentThreadId() };
        if let Some(w) = watch.as_mut().filter(usable) {
            // SAFETY: the handle is open, and waiting for no time does not block.
            let unchanged = unsafe { WaitForSingleObject(w.changes, 0) } == WAIT_TIMEOUT;
            if unchanged && w.checked.elapsed() < Self::MAX_AGE {
                return true;
            }
            // SAFETY: as above.
            if unchanged || unsafe { FindNextChangeNotification(w.changes) }.is_ok() {
                w.checked = Instant::now();
                return false;
            }
        }
        *watch = Self::new(folder);
        false
    }
}
impl Drop for Watch {
    fn drop(&mut self) {
        // SAFETY: this owns the handle.
        let _ = unsafe { FindCloseChangeNotification(self.changes) };
    }
}
fn file_state(path: &Path) -> FileState {
    let path: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut data = WIN32_FILE_ATTRIBUTE_DATA::default();
    // SAFETY: the path is null-terminated and `data` is the structure this information level fills.
    unsafe {
        GetFileAttributesExW(
            PCWSTR(path.as_ptr()),
            GetFileExInfoStandard,
            (&raw mut data).cast(),
        )
    }
    .ok()?;
    let wide = |high: u32, low: u32| u64::from(high) << 32 | u64::from(low);
    let time = data.ftLastWriteTime;
    Some((
        wide(time.dwHighDateTime, time.dwLowDateTime),
        wide(data.nFileSizeHigh, data.nFileSizeLow),
    ))
}
impl Engine {
    pub(super) fn begin(&mut self, timeout: u32) -> bool {
        if !self.privacy_allowed || self.replaying {
            return true;
        }
        // SAFETY: `self.handle` is a live engine owned exclusively by `self`, and the mutex stays open until it drops.
        unsafe {
            let Some(m) = self.mutex else {
                return true;
            };
            let result = WaitForSingleObject(m, timeout);
            if result != WAIT_OBJECT_0 && result != WAIT_ABANDONED {
                self.failure = Some(if result == windows::Win32::Foundation::WAIT_TIMEOUT {
                    Failure::Busy
                } else {
                    Failure::Failed
                });
                return false;
            }
            if Watch::quiet(&mut self.learning_watch, &self.folder) && self.learning_loaded {
                return true;
            }
            let stamp = self.store_stamp();
            if self.learning_loaded && stamp == self.learning_stamp {
                return true;
            }
            let epoch = std::fs::read_to_string(self.folder.join("learning.epoch"))
                .unwrap_or_default()
                .trim()
                .to_owned();
            if epoch != self.epoch {
                shanjie_engine_set_learning(self.handle, 0);
                shanjie_engine_set_learning(self.handle, 1);
                self.epoch = epoch;
                self.learning_loaded = false;
            }
            if self.learning_loaded && stamp.records == self.learning_stamp.records {
                self.learning_stamp = stamp;
                return true;
            }
            if shanjie_engine_learning_open(
                self.handle,
                CString::new(self.folder.to_str().unwrap())
                    .unwrap()
                    .as_ptr(),
            ) == 0
            {
                self.learning_loaded = true;
                // The epoch just read is the one this state belongs to.
                self.learning_stamp = StoreStamp {
                    epoch: stamp.epoch,
                    records: self.record_states(),
                };
                true
            } else {
                // Look at the files again next time: the change was already reported.
                self.learning_watch = None;
                let _ = ReleaseMutex(m);
                false
            }
        }
    }
    fn store_stamp(&self) -> StoreStamp {
        StoreStamp {
            epoch: file_state(&self.folder.join("learning.epoch")),
            records: self.record_states(),
        }
    }
    fn record_states(&self) -> [FileState; 2] {
        [
            self.folder.join("learning.tsv"),
            self.folder
                .join(crate::profile::CONFIRMED_WORDS)
                .join("learning.tsv"),
        ]
        .map(|path| file_state(&path))
    }
    pub(super) fn end(&mut self) {
        if !self.privacy_allowed || self.replaying {
            return;
        }
        if let Some(h) = self.mutex {
            // Capture our own writes while holding the same cross-process lock.
            // A peer write or clear is detected before the next operation.
            if !Watch::quiet(&mut self.learning_watch, &self.folder) {
                self.learning_stamp.records = self.record_states();
            }
            // SAFETY: `begin` acquired this open mutex on the calling thread.
            unsafe {
                let _ = ReleaseMutex(h);
            }
        }
    }
}
