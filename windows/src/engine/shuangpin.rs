use super::*;

pub(crate) const CUSTOM_FILE: &str = "shuangpin-custom.bin";
const MAX_BYTES: usize = 65536;

impl Engine {
    /// Applies the selected Double Pinyin scheme (`0` Microsoft, `1` GB/T 34947-2017, `2` custom file).
    /// An unreadable or invalid custom file leaves the built-in Microsoft Double Pinyin default intact.
    pub(super) fn apply_shuangpin(&mut self, scheme: u32) {
        match scheme {
            1 => {
                // SAFETY: `self.handle` is a live engine handle owned by `self`.
                let _ =
                    self.operation(|h, o| unsafe { shanjie_engine_set_shuangpin_scheme(h, 1, o) });
            }
            2 => {
                let path = crate::profile::folder().join(CUSTOM_FILE);
                let Ok(meta) = std::fs::metadata(&path) else {
                    return;
                };
                if meta.len() == 0 || meta.len() > MAX_BYTES as u64 {
                    return;
                }
                let Ok(bytes) = std::fs::read(&path) else {
                    return;
                };
                if bytes.is_empty() || bytes.len() > MAX_BYTES {
                    return;
                }
                // SAFETY: `self.handle` is a live engine handle and `bytes` is a valid contiguous buffer of `bytes.len()` bytes.
                let _ = self.operation(|h, o| unsafe {
                    shanjie_engine_set_shuangpin_custom(h, bytes.as_ptr(), bytes.len(), o)
                });
            }
            _ => {}
        }
    }

    pub(super) fn set_raw_preedit(&mut self, on: bool) -> Option<Snapshot> {
        // SAFETY: `self.handle` is a live engine handle owned by `self`.
        self.operation(|h, o| unsafe { shanjie_engine_set_english_raw_preedit(h, on as u32, o) })
            .map(|_| Snapshot::default())
    }

    pub(super) fn set_half_punct_mask(&mut self, mask: u32) -> Option<Snapshot> {
        // SAFETY: `self.handle` is a live engine handle owned by `self`.
        self.operation(|h, o| unsafe { shanjie_engine_set_half_punct(h, mask, o) })
            .map(|_| Snapshot::default())
    }

    pub(super) fn set_windows_full_punct_mask(&mut self, mask: u32) -> Option<Snapshot> {
        // SAFETY: `self.handle` is a live engine handle owned by `self`.
        windows_set_full_punct(unsafe { self.handle.as_mut() }?, mask);
        Some(Snapshot::default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shuangpin_validator_rejects_empty_and_invalid_payloads() {
        // SAFETY: Null pointer and empty/invalid buffers are handled by `shanjie_shuangpin_validate`.
        unsafe {
            assert_ne!(shanjie_shuangpin_validate(std::ptr::null(), 0), 0);
            assert_ne!(shanjie_shuangpin_validate(b"{}".as_ptr(), 2), 0);
        }
    }
}
