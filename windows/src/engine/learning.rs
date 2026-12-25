//! The learning store is shared between processes: one mutex, and a reload when a peer changed it.
use super::*;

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
            let stamp = self.store_stamp();
            if self.learning_loaded && stamp == self.learning_stamp {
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
                self.learning_stamp = self.store_stamp();
                true
            } else {
                let _ = ReleaseMutex(m);
                false
            }
        }
    }
    /// The learning file and the confirmed-word file: a peer's write to either reopens the store.
    fn store_stamp(&self) -> [Option<(u64, u64)>; 2] {
        [
            self.folder.join("learning.tsv"),
            self.folder
                .join(crate::profile::CONFIRMED_WORDS)
                .join("learning.tsv"),
        ]
        .map(|path| {
            std::fs::metadata(path)
                .ok()
                .map(|m| (m.last_write_time(), m.file_size()))
        })
    }
    pub(super) fn end(&mut self) {
        if !self.privacy_allowed || self.replaying {
            return;
        }
        if let Some(h) = self.mutex {
            // Capture our own writes while holding the same cross-process lock.
            // A peer write or clear is detected before the next operation.
            self.learning_stamp = self.store_stamp();
            // SAFETY: `begin` acquired this open mutex on the calling thread.
            unsafe {
                let _ = ReleaseMutex(h);
            }
        }
    }
}
