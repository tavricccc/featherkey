use super::*;
use windows::Win32::Foundation::LPARAM;
impl Data {
    // Only arm one expected edit. A paste, caret move or unrelated host edit breaks the run.
    pub(in crate::tsf) fn observe_english(
        self: &Rc<Self>,
        context: &ITfContext,
        key: WPARAM,
        flags: LPARAM,
    ) {
        if !self.email_enabled(false)
            || self.chinese()
            || super::super::keys::shift(key)
            || self.email_key(context, key)
        {
            return;
        }
        if super::super::keys::held(VK_CONTROL) || super::super::keys::held(VK_MENU) {
            self.close_email();
            return;
        }
        if matches!(key.0, 9 | 13 | 32) {
            let prefix = self.email.prefix.take();
            self.close_email();
            if !prefix.contains('@') {
                return;
            }
            let data = self.clone();
            let target = context.clone();
            let _ = self.request(context, TF_ES_SYNC | TF_ES_READ, move |cookie| {
                if data.english_matches(&target, cookie, &prefix)? {
                    data.email.learn(&prefix)
                }
                Ok(())
            });
            return;
        }
        let ch = super::super::keys::ascii_key(key, flags)
            .ok()
            .flatten()
            .filter(|c| store::part(*c));
        if ch.is_none() || self.watch(context).is_err() {
            self.close_email();
            return;
        }
        self.email.expected.set(ch);
    }

    pub(super) fn english_matches(
        &self,
        context: &ITfContext,
        cookie: u32,
        prefix: &str,
    ) -> Result<bool> {
        if self.state.borrow().context.as_ref() != Some(context) || prefix.len() >= 64 {
            return Ok(false);
        }
        // SAFETY: both callers have a TSF read cookie for the active document.
        unsafe {
            if !super::super::privacy::field_allows_learning(context, cookie)
                || !range(selection(context, cookie)?)
                    .IsEmpty(cookie)?
                    .as_bool()
            {
                return Ok(false);
            }
        }
        let left = super::super::spacing::left_context(context, cookie)?;
        Ok(left
            .strip_suffix(prefix)
            .is_some_and(|before| !before.ends_with(store::part)))
    }

    pub(in crate::tsf) fn english_edit(
        &self,
        context: &ITfContext,
        cookie: u32,
        changed: bool,
    ) -> Result<()> {
        // Some hosts report one insertion as separate text and selection notifications.
        if !changed && !self.chinese() && self.email_enabled(false) {
            let prefix = self.email.prefix.borrow().clone();
            if !prefix.is_empty()
                && self
                    .english_matches(context, cookie, &prefix)
                    .unwrap_or(false)
            {
                return Ok(());
            }
        }
        let ch = self.email.expected.take();
        let mut text = self.email.prefix.take();
        self.close_email();
        let Some(ch) = ch.filter(|_| changed && !self.chinese() && self.email_enabled(false))
        else {
            return Ok(());
        };
        text.push(ch);
        if !self.english_matches(context, cookie, &text)? {
            return Ok(());
        }
        if text.len() == 1 {
            self.email.refresh()
        }
        self.email.suggest(&text, false);
        self.email.prefix.replace(text);
        self.show_email(context, cookie)
    }
}
