use super::*;

const SYMBOL_KEY: GUID = GUID::from_u128(0xa5c56efc132746ff967ce0cb7a5f3cbf);
const SYMBOL_CHORD: TF_PRESERVEDKEY = TF_PRESERVEDKEY {
    uVKey: VK_OEM_COMMA.0 as u32,
    uModifiers: TF_MOD_CONTROL | TF_MOD_ALT,
};

impl Data {
    // Alt chords may reach TSF only as preserved keys. Keep ordinary key handling
    // available when another service already owns this shortcut.
    pub(in crate::tsf) fn preserve_symbol_key(&self, enabled: bool) {
        if self.symbol_key_registered.get() == enabled {
            return;
        }
        let (thread, client) = {
            let s = self.state.borrow();
            (s.thread.clone(), s.client)
        };
        let Some(keys) = thread.and_then(|t| t.cast::<ITfKeystrokeMgr>().ok()) else {
            return;
        };
        // SAFETY: `keys` is owned by the current TSF thread and `client` is this service's active ID.
        unsafe {
            if enabled {
                self.symbol_key_registered.set(
                    keys.PreserveKey(client, &SYMBOL_KEY, &SYMBOL_CHORD, &[])
                        .is_ok(),
                );
            } else {
                let _ = keys.UnpreserveKey(&SYMBOL_KEY, &SYMBOL_CHORD);
                self.symbol_key_registered.set(false);
            }
        }
    }
}

impl Service_Impl {
    pub(super) fn handle_preserved_key(
        &self,
        context: Ref<ITfContext>,
        id: *const GUID,
    ) -> Result<BOOL> {
        // SAFETY: TSF passes either null or a valid pointer to the preserved key GUID for this callback.
        if unsafe { id.as_ref() } != Some(&SYMBOL_KEY)
            || !self.data.symbol_key_registered.get()
            || !held(VK_CONTROL)
            || !held(VK_MENU)
        {
            return Ok(false.into());
        }
        self.OnKeyDown(context, WPARAM(VK_OEM_COMMA.0 as usize), LPARAM(0))
    }
}
