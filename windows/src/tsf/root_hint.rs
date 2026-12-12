use super::service::{output, Data};
use crate::{broker::Op, character_roots::RootMatches};
use windows::{core::Result, Win32::UI::TextServices::ITfContext};

impl Data {
    pub(super) fn root_preview(&self, preedit: &str) -> Option<RootMatches> {
        let state = self.state.borrow();
        if !state.engine.privacy_allowed()
            || !state.prefs.flag("input", "root_lookup_forward", false)
        {
            return None;
        }
        crate::character_roots::lookup(
            preedit,
            state.prefs.flag("input", "root_lookup_quick", false),
        )
    }

    pub(super) fn pick_root_at(
        self: &std::rc::Rc<Self>,
        context: &ITfContext,
        cookie: u32,
        character: char,
    ) -> Result<()> {
        let out = {
            let mut state = self.state.borrow_mut();
            if !state.engine.privacy_allowed() || state.composition.is_none() {
                return Ok(());
            }
            // The lookup covers the entire preedit. Discard its readings, then insert the chosen
            // character as a literal token so it can be edited or submitted as part of a sentence.
            output(state.engine.reset(true))?;
            let out = output(state.engine.perform(Op::Punctuation(character.to_string())))?;
            state.associated.clear();
            state.association_caret = None;
            state.raw_reading.clear();
            out
        };
        self.apply(context, cookie, out, false)
    }

    pub(super) fn root_codes(&self, committed: &str) -> Option<String> {
        let state = self.state.borrow();
        if !state.engine.privacy_allowed()
            || !state.prefs.flag("input", "root_lookup_reverse", false)
        {
            return None;
        }
        crate::character_roots::describe(
            committed,
            state.prefs.flag("input", "root_lookup_quick", false),
        )
    }
}
