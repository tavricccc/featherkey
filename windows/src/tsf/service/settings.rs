use super::*;

impl Data {
    pub fn refresh(self: &Rc<Self>) -> Result<()> {
        if self.profile_update.borrow().is_some() {
            self.recovery.borrow_mut().refresh = true;
            self.wake_profile_update();
            self.schedule_retry();
            return Ok(());
        }
        if !self.recovery.borrow().is_empty() {
            self.recovery.borrow_mut().refresh = true;
            return Ok(());
        }
        let current = profile::load(&profile::path()).map_err(|_| Error::from_hresult(E_FAIL))?;
        let (applied, live) = {
            let s = self.state.borrow();
            (s.prefs.clone(), s.engine.is_open())
        };
        let rebuild = profile::REBUILD
            .iter()
            .any(|(section, key)| current.get(section, key, "") != applied.get(section, key, ""));
        if rebuild && live {
            let mut live_profile = current.clone();
            for (section, key) in profile::REBUILD {
                if let Some(value) = applied.0.get(section).and_then(|values| values.get(key)) {
                    live_profile.set(section, key, value);
                } else {
                    live_profile.remove(section, key);
                }
            }
            self.rebuild.borrow_mut().request(Some(current));
            // Live options still apply to the old engine while its replacement waits.
            if live_profile.0 != applied.0 {
                self.apply_profile(live_profile, false, None)?;
            }
            return self.poll_rebuild();
        }
        self.rebuild.borrow_mut().request(None);
        self.apply_profile(current, rebuild, None)
    }
    pub(in crate::tsf) fn apply_profile(
        self: &Rc<Self>,
        current: Document,
        rebuild: bool,
        built: Option<(Engine, Pinyin)>,
    ) -> Result<()> {
        let old = self.state.borrow().prefs.clone();
        let mode_changed = current.get("input", "chinese", "") != old.get("input", "chinese", "");
        let width_changed =
            current.get("input", "full_width", "") != old.get("input", "full_width", "");
        // Before the initial profile arrives there is no composition to cancel.
        // Keep the first key and its context in the normal recovery queue.
        if !self.awaiting_profile.replace(false) && (rebuild || mode_changed) {
            self.cancel()?;
        }
        let prediction_changed =
            current.get("engine", "prediction", "") != old.get("engine", "prediction", "");
        let demote_changed = current.get("engine", "demote", "") != old.get("engine", "demote", "");
        let adopted = built.is_some();
        let mut retired = None;
        {
            let mut s = self.state.borrow_mut();
            s.prefs = current.clone();
            if let Some((engine, pinyin)) = built {
                retired = Some(std::mem::replace(&mut s.engine, engine));
                s.pinyin = pinyin;
                s.snapshot = Snapshot::default();
                s.raw_reading.clear();
                s.associated.clear();
                s.association_caret = None;
                if let Some(candidates) = &s.candidates {
                    candidates.data.close();
                }
            } else if rebuild {
                s.retire_core();
                s.pinyin = Pinyin::default();
            }
            if width_changed {
                s.full_width = current.flag("input", "full_width", false);
            }
            update_candidates(&mut s, &current);
        }
        self.preserve_symbol_key(current.flag("shortcuts", "symbol_keyboard", true));
        if let Some(engine) = retired {
            resident::retire(engine);
        }
        if adopted {
            configure_prediction_notification(&mut self.state.borrow_mut())?;
        }
        if let Some(popup) = self.word_popup.borrow().as_ref() {
            let _ = popup.set_appearance(
                current.number("appearance", "theme", 0),
                crate::appearance::Appearance::from_document(&current),
            );
        }
        self.prepare_engine()?;
        if self.state.borrow().engine.is_open() && !adopted {
            self.queue_profile_options(&current, demote_changed, prediction_changed);
        }
        if mode_changed || width_changed {
            self.set_mode(if mode_changed {
                self.state.borrow().prefs.flag("input", "chinese", true)
            } else {
                self.chinese()
            })?;
        }
        let context = self.state.borrow().context.clone();
        if let Some(context) = context.filter(|_| self.profile_update.borrow().is_none()) {
            self.layout(&context, TF_LC_CHANGE)?;
        }
        Ok(())
    }
    fn queue_profile_options(
        self: &Rc<Self>,
        current: &Document,
        demote_changed: bool,
        prediction_changed: bool,
    ) {
        let mut operations = std::collections::VecDeque::from(option_operations(current));
        if demote_changed {
            operations.push_back(crate::broker::Op::Demote(
                current.flag("engine", "demote", true),
            ));
        }
        if prediction_changed {
            operations.push_back(crate::broker::Op::Prediction(
                current.flag("engine", "prediction", false) || current.abbreviation(),
            ));
        }
        let context = self.state.borrow().context.clone();
        if prediction_changed || demote_changed {
            let mut s = self.state.borrow_mut();
            s.associated.clear();
            s.association_caret = None;
        }
        *self.profile_update.borrow_mut() = Some(crate::tsf::profile_refresh::Pending::new(
            context,
            self.generation.get(),
            operations,
        ));
        self.retry_profile_update();
    }
    pub fn restart(self: &Rc<Self>) -> Result<()> {
        self.rebuild.borrow_mut().request(None);
        self.cancel()?;
        {
            let mut s = self.state.borrow_mut();
            s.retire_core();
            s.pinyin = Pinyin::default();
        }
        resident::invalidate();
        self.refresh()
    }
    pub(in crate::tsf) fn menu_prefs(&self) -> Document {
        if let Ok(rebuild) = self.rebuild.try_borrow() {
            if let Some(desired) = rebuild.desired() {
                return desired.clone();
            }
        }
        self.state
            .try_borrow()
            .map(|s| s.prefs.clone())
            .unwrap_or_default()
    }
    pub(in crate::tsf) fn apply_menu_profile_cmd(
        self: &Rc<Self>,
        cmd: super::mode::MenuCmd,
        app_name: Option<&str>,
    ) -> Result<()> {
        let path = profile::path();
        match profile::update(&path, |doc| {
            super::mode::apply_profile_cmd(doc, cmd, app_name, crate::installation::available())
        }) {
            Ok(true) => self.refresh(),
            Ok(false) => Ok(()),
            Err(error) => {
                crate::runtime_log::io("mode.menu_save", &std::io::Error::other(error.to_string()));
                crate::bridge::failure("無法儲存輸入法設定。");
                Ok(())
            }
        }
    }
    pub(super) fn prepare_engine(&self) -> Result<()> {
        let mut s = self.state.borrow_mut();
        if !s.engine.is_open() && !s.data.as_os_str().is_empty() {
            let config = s.core_config();
            if !s.preload.as_ref().is_some_and(|p| p.matches(&config)) {
                let next = resident::prepare(config)?;
                if let Some(previous) = s.preload.replace(next) {
                    resident::retire(previous);
                }
            }
        }
        Ok(())
    }
    pub fn ensure_engine(self: &Rc<Self>) -> Result<()> {
        if self.awaiting_profile.get() {
            let prefs = profile::load(&profile::path()).map_err(|_| Error::from_hresult(E_FAIL))?;
            self.apply_profile(prefs, false, None)?;
        } else {
            self.prepare_engine()?;
        }
        let mut s = self.state.borrow_mut();
        if !s.engine.is_open() {
            // Activation already started the load. An unusually early key joins
            // that same job; it never starts another copy on the input thread.
            let (engine, pinyin) = s.preload.take().and_then(|p| p.take()).ok_or(E_FAIL)?;
            s.engine = engine;
            s.pinyin = pinyin;
            configure_options(&mut s)?;
            let demote = s.prefs.flag("engine", "demote", true);
            output(s.engine.perform(crate::broker::Op::Demote(demote)))?;
            configure_prediction_notification(&mut s)?;
        }
        Ok(())
    }
}
fn configure_prediction_notification(s: &mut State) -> Result<()> {
    if std::env::var("SHANJIE_TEST_PROFILE").as_deref() == Ok("1")
        && std::env::var("SHANJIE_TEST_PRED_ASYNC").as_deref() == Ok("1")
    {
        if let Some(target) = s
            .watcher
            .as_ref()
            .map(|w| w.word_target().0 as usize as u64)
        {
            let accepted = s
                .engine
                .perform(crate::broker::Op::PredictionNotify(target))
                .ok_or(E_FAIL)?
                .handled;
            s.watcher
                .as_ref()
                .unwrap()
                .prediction_notification(accepted);
        }
    }
    Ok(())
}
fn configure_options(s: &mut State) -> Result<()> {
    if !s.engine.is_open() {
        return Ok(());
    }
    for op in option_operations(&s.prefs) {
        output(s.engine.perform(op))?;
    }
    Ok(())
}
pub(in crate::tsf) fn option_operations(p: &Document) -> [crate::broker::Op; 8] {
    let zhuyin = p.number("input", "keyboard", 0) < 3;
    let upstream = p.upstream_english();
    // Keep upstream's key order and reversal guard; Windows defaults overwrite to off. The core applies these three
    // and the raw preedit to Standard Zhuyin only.
    let english = upstream as u32
        | (p.flag("input", "english_overwrite", false) as u32) << 1
        | (p.flag("input", "english_key_order", true) as u32) << 2
        | (p.flag("input", "english_reversal_guard", true) as u32) << 3;
    let windows = p.get("profile", "interaction", "windows") == "windows";
    let mixed = p.raw_key_mixing();
    [
        crate::broker::Op::Options(p.input_options() | 1 << 23 | (windows as u32) << 24),
        crate::broker::Op::HalfPunct(p.half_punct_mask()),
        crate::broker::Op::WindowsFullPunct(p.windows_full_punct_mask()),
        crate::broker::Op::English(english),
        crate::broker::Op::RawPreedit(upstream && zhuyin && p.flag("input", "raw_preedit", false)),
        crate::broker::Op::Mixed(mixed),
        crate::broker::Op::Tolerance(zhuyin && p.flag("input", "mixed_tolerance", false)),
        crate::broker::Op::MixedEnglishWriting(
            mixed && p.flag("input", "mixed_english_writing", true),
        ),
    ]
}

fn update_candidates(s: &mut State, current: &Document) {
    if !current.flag("input", "associations", false) && s.associated.active() {
        s.associated.clear();
        s.association_caret = None;
        s.snapshot.associated = false;
        s.snapshot.candidates.clear();
        s.snapshot.selected = None;
        if let Some(c) = &s.candidates {
            c.data.close();
        }
    }
    crate::font::choose(current.get("appearance", "font_family", ""));
    if let Some(c) = &s.candidates {
        c.data.theme.set(current.number("appearance", "theme", 0));
        c.data
            .appearance
            .set(crate::appearance::Appearance::from_document(current));
        c.data
            .size
            .set(current.number("appearance", "font_size", 18));
        c.data
            .anchor_right
            .set(current.get("profile", "interaction", "windows") == "windows");
        c.data.reading_panel.set(current.reading_panel());
        c.data
            .english_hint
            .set(current.flag("candidates", "english_hint", true));
        c.data.vertical.set(current.vertical_candidates());
    }
}
