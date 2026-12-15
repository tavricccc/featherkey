use super::Engine;
use std::path::Path;

impl Engine {
    /// Hands the core the user's own English writings. They are read here, when the engine opens, so typing never
    /// touches the disk. An unreadable file leaves the built-in writings and is logged by stage name only.
    pub(super) fn apply_english_writings(&mut self, folder: &Path, name: &str) {
        if name.is_empty() {
            return;
        }
        let writings = std::fs::read_to_string(folder.join(name))
            .map_err(crate::runtime_log::at("english-writings-read"))
            .ok()
            .and_then(|text| shanjie_shell::writings::parse(&text).ok());
        let Some(writings) = writings else {
            crate::runtime_log::event("english-writings-unavailable");
            return;
        };
        // SAFETY: the handle was just created by `open_local_reusing` and is owned by `self`.
        let core = unsafe { &mut *self.handle };
        shanjie_core::ffi::windows_set_custom_writings(core, writings.into_iter().collect());
    }
}
