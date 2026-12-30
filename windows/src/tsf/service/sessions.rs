use super::*;

type EditOperation = Box<dyn FnOnce(u32) -> Result<()>>;
#[implement(ITfEditSession)]
struct Edit {
    _owner: IUnknown,
    data: Rc<Data>,
    operation: RefCell<Option<EditOperation>>,
}
impl Drop for Edit {
    fn drop(&mut self) {
        if self.operation.get_mut().is_some() {
            self.data
                .pending_edits
                .set(self.data.pending_edits.get() - 1);
        }
    }
}
impl ITfEditSession_Impl for Edit_Impl {
    fn DoEditSession(&self, cookie: u32) -> Result<()> {
        let already_editing = self.data.editing.replace(true);
        self.data
            .pending_edits
            .set(self.data.pending_edits.get() - 1);
        let result = self.operation.borrow_mut().take().unwrap()(cookie);
        self.data.editing.set(already_editing);
        if let Err(e) = &result {
            crate::tsf::trace(format_args!("edit session: {e}"));
        }
        result
    }
}
impl Data {
    pub fn owner(&self) -> IUnknown {
        // SAFETY: The owning COM service holds Data throughout this call. Clone the borrowed interface before returning.
        unsafe {
            IUnknown::from_raw_borrowed(&self.owner.get())
                .unwrap()
                .clone()
        }
    }
    pub fn request(
        self: &Rc<Self>,
        context: &ITfContext,
        flags: TF_CONTEXT_EDIT_CONTEXT_FLAGS,
        operation: impl FnOnce(u32) -> Result<()> + 'static,
    ) -> Result<()> {
        self.request_status(context, flags, operation)?.ok()
    }
    pub(in crate::tsf) fn request_status(
        self: &Rc<Self>,
        context: &ITfContext,
        flags: TF_CONTEXT_EDIT_CONTEXT_FLAGS,
        operation: impl FnOnce(u32) -> Result<()> + 'static,
    ) -> Result<HRESULT> {
        let client = self.state.borrow().client;
        self.pending_edits.set(self.pending_edits.get() + 1);
        let edit: ITfEditSession = Edit {
            _owner: self.owner(),
            data: self.clone(),
            operation: RefCell::new(Some(Box::new(operation))),
        }
        .into();
        let was_requesting = self.requesting.replace(true);
        // SAFETY: TSF retains the edit interface as needed. The session owns its callback and service.
        let result = unsafe { context.RequestEditSession(client, &edit, flags) };
        self.requesting.set(was_requesting);
        result
    }
    pub(in crate::tsf) fn reload_mode(&self) -> Option<u32> {
        let state = self.state.try_borrow().ok()?;
        let recovery = self.recovery.try_borrow().ok()?;
        if state.thread.is_none()
            || state.composition.is_some()
            || !state.snapshot.preedit.is_empty()
            || !state.snapshot.candidates.is_empty()
            || self.editing.get()
            || self.ending.get()
            || self.pending_edits.get() != 0
            || !recovery.is_empty()
            || recovery.refresh
            || state.engine.recovery_pending()
            || self.later.borrow().is_some()
            || !self.retiring.borrow().is_empty()
            || self.profile_update.borrow().is_some()
            || self.focus_handoff.borrow().is_some()
            || self.rerank_wait.get().is_some()
            || self.prediction_wait.get().is_some()
            || self
                .word_popup
                .borrow()
                .as_ref()
                .is_some_and(|popup| popup.active())
            || self.word_request.borrow().is_some()
            || self.word_lookup.borrow().is_some()
        {
            return None;
        }
        let width = state.full_width;
        drop(state);
        Some(u32::from(self.chinese()) | (u32::from(width) << 1))
    }

    pub fn chinese(&self) -> bool {
        self.state
            .borrow()
            .thread
            .as_ref()
            // SAFETY: The thread manager is borrowed on the service thread for this query.
            .is_some_and(|t| unsafe { compartment(t, &GUID_COMPARTMENT_KEYBOARD_OPENCLOSE) })
    }
    // Delayed work may use the current engine only while both identities match.
    // Finishing a captured old composition deliberately uses request instead.
    pub fn request_current(
        self: &Rc<Self>,
        context: &ITfContext,
        flags: TF_CONTEXT_EDIT_CONTEXT_FLAGS,
        operation: impl FnOnce(u32) -> Result<()> + 'static,
    ) -> Result<()> {
        let generation = self.generation.get();
        let current = context.clone();
        let data = self.clone();
        self.request(context, flags, move |cookie| {
            if data.generation.get() != generation
                || data.state.borrow().context.as_ref() != Some(&current)
            {
                return Ok(());
            }
            operation(cookie)
        })
    }
}
