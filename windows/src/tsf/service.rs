mod lifecycle;
mod selection;
mod sessions;
mod settings;
mod sinks;
mod switching;

use lifecycle::changed;
pub(super) use selection::physical;
pub use selection::pick_associated;
pub(super) use settings::option_operations;

use super::{candidates::{self, CandidateAction}, mode, reload::IFeatherkeyReloadV1, resident, Count};
use crate::{
    engine::{Engine, Snapshot},
    input::{Associated, Special},
    native::{ControlChannel, Indicator},
    profile::{self, Document},
};
use shanjie_core::{engine::KeyKind, ffi::*};
use std::{
    cell::{Cell, RefCell},
    ffi::{c_void, CString},
    path::PathBuf,
    rc::Rc,
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        System::{Com::*, Variant::*},
        UI::{HiDpi::*, Shell::ShellExecuteW, TextServices::*, WindowsAndMessaging::*},
    },
};

pub fn output(s: Option<Snapshot>) -> Result<Snapshot> {
    s.ok_or(E_FAIL.into())
}
pub unsafe fn compartment(owner: &impl Interface, id: &GUID) -> bool {
    let get = || -> Result<bool> {
        let manager: ITfCompartmentMgr = owner.cast()?;
        let value = manager.GetCompartment(id)?.GetValue()?;
        Ok(i32::try_from(&value)? != 0)
    };
    get().unwrap_or(false)
}
pub unsafe fn selection(context: &ITfContext, cookie: u32) -> Result<TF_SELECTION> {
    let mut values = [TF_SELECTION::default()];
    let mut fetched = 0;
    context.GetSelection(cookie, TF_DEFAULT_SELECTION, &mut values, &mut fetched)?;
    if fetched == 0 {
        return Err(E_FAIL.into());
    }
    Ok(std::mem::take(&mut values[0]))
}
pub fn range(s: TF_SELECTION) -> ITfRange {
    std::mem::ManuallyDrop::into_inner(s.range).unwrap()
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ModeSwitch {
    Command,
    Shift,
}

pub struct State {
    pub thread: Option<ITfThreadMgr>,
    pub client: u32,
    pub context: Option<ITfContext>,
    pub composition: Option<ITfComposition>,
    thread_sink: u32,
    focus_sink: u32,
    layout_sink: u32,
    text_sink: u32,
    pub candidates: Option<candidates::Handle>,
    button: Option<ITfLangBarItemButton>,
    bar: Option<ITfLangBarItemMgr>,
    mode_sink: Option<(ITfSource, u32)>,
    pub(super) watcher: Option<Box<ControlChannel>>,
    pub engine: Engine,
    preload: Option<resident::Pending>,
    pub special: Special,
    pub associated: Associated,
    pub association_caret: Option<ITfRange>,
    pub snapshot: Snapshot,
    /// Shared, because every key reads it while the state is borrowed again.
    pub prefs: Rc<Document>,
    pub data: PathBuf,
    binary: PathBuf,
    pub full_width: bool,
    pub shift_tap: bool,
    pub shift_used: bool,
    pub shift_physical: u32,
    pub shift_epoch: u64,
    /// The current composition is still being edited after a Shift tap to English.
    pub(super) shift_ascii: bool,
    observer: Option<super::modifiers::Observer>,
    pub raw_reading: String,
    /// Last preedit, caret and active segment actually written to the TSF composition.
    pub(super) written_preedit: String,
    pub(super) written_cursor: Option<u32>,
    pub(super) written_segment: Option<[u32; 2]>,
    /// The character before the cursor for 中英文之間自動加空格 (upstream cjk-spacing section 1); `None` when unknown.
    pub spacing_prev: Option<char>,
}
impl Default for State {
    fn default() -> Self {
        Self {
            thread: None,
            client: 0,
            context: None,
            composition: None,
            thread_sink: TF_INVALID_COOKIE,
            focus_sink: TF_INVALID_COOKIE,
            layout_sink: TF_INVALID_COOKIE,
            text_sink: TF_INVALID_COOKIE,
            candidates: None,
            button: None,
            bar: None,
            mode_sink: None,
            watcher: None,
            engine: Engine::default(),
            preload: None,
            special: Special::default(),
            associated: Associated::default(),
            association_caret: None,
            snapshot: Snapshot::default(),
            prefs: Default::default(),
            data: PathBuf::new(),
            binary: PathBuf::new(),
            full_width: false,
            shift_tap: false,
            shift_used: false,
            shift_physical: 0,
            shift_epoch: 0,
            shift_ascii: false,
            observer: None,
            raw_reading: String::new(),
            written_preedit: String::new(),
            written_cursor: None,
            written_segment: None,
            spacing_prev: None,
        }
    }
}
impl State {
    pub(super) fn emitted(&self, original: &str) -> String {
        let text = if self.prefs.flag("input", "simplified_output", false) {
            std::borrow::Cow::Owned(crate::simplified::simplify(original))
        } else {
            std::borrow::Cow::Borrowed(original)
        };
        if self.full_width {
            crate::input::full_width(&text)
        } else {
            text.into_owned()
        }
    }
    fn phonetic_shift(&self) -> bool {
        !self.prefs.zhuyin_only()
            && self.special.mode == 0
            && self.engine.privacy_allowed()
    }
    pub(super) fn core_config(&self) -> resident::Config {
        resident::Config::new(&self.data, &self.prefs)
    }
    fn retire_core(&mut self) {
        resident::retire((std::mem::take(&mut self.engine), self.preload.take()));
    }
    pub(super) fn clear_written(&mut self) {
        self.written_preedit.clear();
        self.written_cursor = None;
        self.written_segment = None;
    }
    fn park_engine(&mut self) {
        if self.engine.is_open() {
            resident::park(self.core_config(), std::mem::take(&mut self.engine));
        } else if let Some(pending) = self.preload.take() {
            pending.park();
        }
    }
}
impl Drop for State {
    fn drop(&mut self) {
        self.park_engine();
    }
}
pub struct Data {
    pub state: RefCell<State>,
    pub(super) active_word_atom: Cell<Option<u32>>,
    pub(super) symbol_key_registered: Cell<bool>,
    pub ending: Cell<bool>,
    pub editing: Cell<bool>,
    pub(super) requesting: Cell<bool>,
    pending_edits: Cell<usize>,
    pub mode_revision: Cell<u64>,
    pub(super) email: super::email::Email,
    pub(super) email_host: bool,
    pub(super) ascii_spacing_host: bool,
    pub(super) ascii_spacing_continuation: Cell<bool>,
    pub(super) profile_update: RefCell<Option<super::profile_refresh::Pending>>,
    pub(super) awaiting_profile: Cell<bool>,
    pub(super) generation: Cell<u64>,
    pub(super) recovery: RefCell<super::recovery::Recovery>,
    pub(super) rebuild: RefCell<resident::Rebuild>,
    pub(super) application_written: Cell<bool>,
    /// Changes with every apply; a composition drawn later is skipped once another apply ran.
    pub(super) compose_ticket: Cell<u64>,
    /// The preedit left after a partial commit, drawn once the commit's lock is released, and
    /// whether its message was already posted again.
    pub(super) later: RefCell<Option<(ITfContext, Snapshot, bool, u64, bool)>>,
    pub(super) retiring: RefCell<Vec<Rc<super::retirement::Retirement>>>,
    pub indicator: RefCell<Box<Indicator>>,
    pub(super) word_popup_revision: Cell<u64>,
    pub(super) word_popup: RefCell<Option<Box<crate::word_popup::Popup>>>,
    pub(super) symbol_panel: RefCell<Option<Rc<crate::symbol_panel::SymbolPanel>>>,
    pub(super) emoji_pictures: crate::symbol_panel::Kept,
    pub(super) word_revision: Cell<u64>,
    pub(super) word_request: RefCell<Option<super::add_word::Request>>,
    pub(super) word_lookup: RefCell<Option<crate::selection_text::Lookup>>,
    pub(super) word_notice: RefCell<Option<crate::selection_notice::Notice>>,
    pub(super) word_selection: RefCell<Option<super::add_word::Selection>>,
    pub(super) focus_handoff: RefCell<Option<super::focus_handoff::Pending>>,
    pub(super) mode_cue: RefCell<super::mode_cue::Cue>,
    pub(super) ctrl_gesture: RefCell<super::add_word::Gesture>,
    pub(super) rerank_ticket: Cell<u64>,
    pub(super) rerank_wait: Cell<Option<(u64, std::time::Instant)>>,
    pub(super) prediction_ticket: Cell<u64>,
    pub(super) prediction_wait: Cell<Option<super::prediction::Waiting>>,
    watcher_context: RefCell<Option<Box<std::rc::Weak<Data>>>>,
    owner: Cell<*mut c_void>,
    _count: Count,
}
#[implement(
    ITfTextInputProcessorEx,
    ITfKeyEventSink,
    ITfCompositionSink,
    ITfThreadMgrEventSink,
    ITfTextLayoutSink,
    ITfTextEditSink,
    ITfThreadFocusSink,
    ITfDisplayAttributeProvider,
    IFeatherkeyReloadV1,
    Agile = false
)]
pub(super) struct Service {
    pub(super) data: Rc<Data>,
}
pub fn new() -> ITfTextInputProcessorEx {
    let data = Rc::new(Data {
        state: RefCell::new(State::default()),
        active_word_atom: Cell::new(None),
        symbol_key_registered: Cell::new(false),
        ending: Cell::new(false),
        editing: Cell::new(false),
        requesting: Cell::new(false),
        pending_edits: Cell::new(0),
        mode_revision: Cell::new(0),
        email: Default::default(),
        email_host: std::env::current_exe().ok().is_some_and(|app| {
            super::privacy::app_allows_learning(app.file_name().and_then(|name| name.to_str()))
        }),
        ascii_spacing_host: std::env::current_exe().ok().is_some_and(|app| {
            super::privacy::app_allows_ascii_spacing(app.file_name().and_then(|name| name.to_str()))
        }),
        ascii_spacing_continuation: Cell::new(false),
        profile_update: RefCell::new(None),
        awaiting_profile: Cell::new(false),
        generation: Cell::new(0),
        recovery: RefCell::new(Default::default()),
        rebuild: RefCell::new(Default::default()),
        application_written: Cell::new(false),
        compose_ticket: Cell::new(0),
        later: RefCell::new(None),
        retiring: RefCell::new(Vec::new()),
        indicator: RefCell::new(Box::new(Indicator::default())),
        word_popup_revision: Cell::new(0),
        word_popup: RefCell::new(None),
        symbol_panel: RefCell::new(None),
        emoji_pictures: Default::default(),
        word_revision: Cell::new(0),
        word_request: RefCell::new(None),
        word_lookup: RefCell::new(None),
        word_notice: RefCell::new(None),
        word_selection: RefCell::new(None),
        focus_handoff: RefCell::new(None),
        mode_cue: RefCell::new(Default::default()),
        ctrl_gesture: RefCell::new(Default::default()),
        rerank_ticket: Cell::new(0),
        rerank_wait: Cell::new(None),
        prediction_ticket: Cell::new(0),
        prediction_wait: Cell::new(None),
        watcher_context: RefCell::new(None),
        owner: Cell::new(std::ptr::null_mut()),
        _count: Count::new(),
    });
    let service: ITfTextInputProcessorEx = Service { data: data.clone() }.into();
    data.owner.set(service.as_raw());
    service
}

impl Data {
    pub fn apply(
        self: &Rc<Self>,
        context: &ITfContext,
        cookie: u32,
        out: Snapshot,
        selected: bool,
    ) -> Result<()> {
        self.diagnostic("apply.enter",Some(context),None,None);
        self.compose_ticket.set(self.compose_ticket.get().wrapping_add(1));
        let learning_changed = self.state.borrow().snapshot.learning_unavailable != out.learning_unavailable;
        self.watch_rerank(out.rerank && !out.preedit.is_empty());
        self.watch_prediction(out.prediction_pending && !out.preedit.is_empty(), selected);
        #[cfg(feature = "rerank-timing")]
        if out.rerank && !out.preedit.is_empty() {
            let job_id = self.state.try_borrow().ok().and_then(|s| s.engine.current_rerank_job_id()).unwrap_or(0);
            crate::rerank_timing::record(
                crate::rerank_timing::ROLE_TIP,
                crate::rerank_timing::EV_KEY_PENDING,
                0,
                job_id,
                1,
                1,
                0,
                0,
            );
        }
        #[cfg(feature="input-diagnostics")]
        if crate::input_diagnostics::enabled() {
            crate::input_diagnostics::emit("apply.output",serde_json::json!({
                "handled":out.handled,"commit_utf16":out.commit.encode_utf16().count(),
                "preedit_utf16":out.preedit.encode_utf16().count(),"cursor":out.cursor}));
        }
        unsafe {
            if !out.handled && out.commit.is_empty() && out.preedit.is_empty() {
                // The application handles the key itself, so what is before the cursor is no longer known.
                self.state.borrow_mut().spacing_prev = None;
                return Ok(());
            }
            self.ascii_spacing_continuation.set(false);
            let (mut composition, width, prev) = {
                let s = self.state.borrow();
                (s.composition.clone(), s.full_width, (s.written_preedit.clone(), s.written_cursor, s.written_segment))
            };
            let range = if let Some(c) = &composition {
                c.GetRange()?
            } else {
                context
                    .cast::<ITfInsertAtSelection>()?
                    .InsertTextAtSelection(cookie, TF_IAS_QUERYONLY, &[])?
            };
            let preedit = if width { crate::input::full_width(&out.preedit) } else { out.preedit.clone() };
            let plan = selection::CompositionPlan::compute(
                composition.is_some(),
                !out.commit.is_empty(),
                (&prev.0, prev.1, prev.2),
                (&preedit, out.cursor, out.active_segment),
            );
            if composition.is_some() && prev.2.is_some() && (out.preedit.is_empty() || !out.commit.is_empty() || plan.set_attrs) {
                let _ = context.GetProperty(&GUID_PROP_ATTRIBUTE).and_then(|p| p.Clear(cookie, &range));
            }
            self.diagnostic_range("apply.initial_range",&range,cookie,0);
            let committed = self.state.borrow().emitted(&out.commit);
            // Only the text sent to the application gains the spaces; the core's commit and learning stay as they are.
            let committed = {
                let mut s = self.state.borrow_mut();
                let committed = if s.prefs.flag("input", "cjk_spacing", false) {
                    shanjie_shell::spacing::apply(s.spacing_prev, &committed)
                } else {
                    committed
                };
                if !committed.is_empty() { s.spacing_prev = shanjie_shell::spacing::last(&committed); }
                // A key the application handles itself may move the cursor or type text.
                if !out.handled { s.spacing_prev = None; }
                committed
            };
            // Windows turns each lock into one IMM32 message for hosts without TSF. Some read only the
            // composition string when that message also carries the result (Premiere's type tool,
            // #208), so a prefix committed while a preedit remains ends this composition here and
            // the next one starts after the host has read the commit.
            let later = !out.commit.is_empty() && !out.preedit.is_empty() && composition.is_some();
            if !out.commit.is_empty() {
                // Commit only the final prefix. A remaining preedit gets its
                // own composition and must not be sent as committed text.
                self.diagnostic_range("write.commit.begin",&range,cookie,committed.encode_utf16().count());
                let result=range.SetText(cookie, 0, &committed.encode_utf16().collect::<Vec<_>>());
                self.diagnostic("write.commit.end",Some(context),None,Some(result.as_ref().err().map_or(0,|e|e.code().0)));
                result?;
                if let Some(c) = composition.take() {
                    self.ending.set(true);
                    let result = c.EndComposition(cookie);
                    self.ending.set(false);
                    let mut s = self.state.borrow_mut();
                    s.composition = None;
                    s.clear_written();
                    drop(s);
                    result?;
                }
                range.Collapse(cookie, TF_ANCHOR_END)?;
            }
            if later {
                return self.compose_later(context, cookie, &range, out, selected);
            }
            if !out.preedit.is_empty() {
                if composition.is_none() {
                    let sink: ITfCompositionSink = self.owner().cast()?;
                    self.diagnostic("composition.start.begin",Some(context),None,None);
                    let created = context
                        .cast::<ITfContextComposition>()?
                        .StartComposition(cookie, &range, &sink);
                    self.diagnostic("composition.start.end",Some(context),None,Some(created.as_ref().err().map_or(0,|e|e.code().0)));
                    self.state.borrow_mut().composition = Some(created?);
                }
                // Start before the first write, avoiding TSF's temporary composition that otherwise commits
                // the first character. Skip rewriting unchanged text so hosts keep caret and layout intact.
                if plan.set_text {
                    self.diagnostic_range("write.preedit.begin",&range,cookie,preedit.encode_utf16().count());
                    let result=range.SetText(cookie, 0, &preedit.encode_utf16().collect::<Vec<_>>());
                    self.diagnostic("write.preedit.end",Some(context),None,Some(result.as_ref().err().map_or(0,|e|e.code().0)));
                    result?;
                }
            } else if let Some(c) = composition {
                self.diagnostic_range("write.clear.begin",&range,cookie,0);
                range.SetText(cookie, 0, &[])?;
                self.state.borrow_mut().composition = None;
                self.ending.set(true);
                let result = c.EndComposition(cookie);
                self.ending.set(false);
                result?;
            }
            if out.preedit.is_empty() && !self.state.borrow().snapshot.preedit.is_empty() {
                self.generation.set(self.generation.get().wrapping_add(1));
            }
            // If a later caret update fails, do not repeat text already sent.
            self.application_written.set(true);
            {
                let mut s = self.state.borrow_mut();
                if out.preedit.is_empty() {
                    s.shift_ascii = false;
                    s.clear_written();
                } else {
                    s.written_preedit = preedit;
                    s.written_cursor = Some(out.cursor);
                    s.written_segment = out.active_segment;
                }
                s.snapshot = out.clone();
            }
            // The engine snapshot supplies the active composition span in UTF-16 units.
            if !out.preedit.is_empty() && plan.set_attrs {
                if let (Some(atom), Some(segment)) = (self.active_word_atom.get(), out.active_segment) {
                    let _ = super::composition_style::mark(context, cookie, &range, atom, segment);
                }
                if plan.attrs_only() {
                    selection::announce_attributes(self.state.borrow().composition.as_ref(), cookie, &range);
                }
            }
            let caret = selection::caret_at(&range, cookie, out.cursor)?;
            if plan.set_caret || out.preedit.is_empty() || !out.commit.is_empty() {
                let result = selection::set_caret(context, cookie, &caret);
                self.diagnostic_range("selection.request",&caret,cookie,0);
                self.diagnostic("selection.result",Some(context),None,Some(result.as_ref().err().map_or(0,|e|e.code().0)));
                result?;
            }
            self.mixed_email(&out);
            self.present_candidates(context, cookie, &caret, out, selected, learning_changed)?;
            self.show_email(context, cookie)?;
            Ok(())
        }
    }
}
impl ITfTextInputProcessor_Impl for Service_Impl {
    fn Activate(&self, thread: Ref<ITfThreadMgr>, client: u32) -> Result<()> {
        ITfTextInputProcessorEx_Impl::ActivateEx(self, thread, client, 0)
    }
    fn Deactivate(&self) -> Result<()> {
        self.data.deactivate()
    }
}
impl ITfTextInputProcessorEx_Impl for Service_Impl {
    fn ActivateEx(&self, thread: Ref<ITfThreadMgr>, client: u32, _: u32) -> Result<()> {
        self.data.diagnostic("activate.enter",None,None,None);
        let result = (|| unsafe {
            let thread = thread.ok()?.clone();
            if let Ok(categories) = CoCreateInstance::<_, ITfCategoryMgr>(&CLSID_TF_CategoryMgr, None, CLSCTX_INPROC_SERVER) {
                self.data.active_word_atom.set(categories.RegisterGUID(&super::composition_style::ACTIVE_WORD).ok());
            }
            let preferences = match profile::load(&profile::path()) {
                Ok(prefs) => {
                    self.data.awaiting_profile.set(false);
                    prefs
                }
                Err(_) if profile::uses_remote_profile() => {
                    self.data.awaiting_profile.set(true);
                    Document::parse(include_str!("../../../profiles/windows.ini"))
                        .map_err(|_| Error::from_hresult(E_FAIL))?
                }
                Err(_) => return Err(E_FAIL.into()),
            };
            let mut path = [0u16; 32768];
            let length = windows::Win32::System::LibraryLoader::GetModuleFileNameW(
                Some(super::module()),
                &mut path,
            );
            if length == 0 {
                return Err(E_FAIL.into());
            }
            let binary = PathBuf::from(String::from_utf16(&path[..length as usize]).unwrap())
                .parent()
                .unwrap()
                .parent()
                .unwrap()
                .to_owned();
            {
                let mut s = self.data.state.borrow_mut();
                s.thread = Some(thread.clone());
                s.client = client;
                s.prefs = preferences.clone().into();
                s.binary = binary.clone();
                s.data = binary.join("data");
                s.full_width = preferences.flag("input", "full_width", false);
                s.observer = super::modifiers::Observer::new().ok();
            }
            if self.data.email_enabled(true) || self.data.email_enabled(false) { self.data.email.refresh(); }
            self.data
                .set_mode(preferences.flag("input", "chinese", true))
                .map_err(|e| {
                    crate::bridge::failure(format!("initial input compartment: {e}"));
                    e
                })?;
            crate::font::choose(preferences.get("appearance", "font_family", ""));
            let candidates = candidates::new(
                &thread,
                Rc::downgrade(&self.data),
                preferences.number("appearance", "theme", 0),
                preferences.number("appearance", "font_size", 18),
            )?;
            candidates
                .data
                .anchor_right
                .set(preferences.get("profile", "interaction", "windows") == "windows");
            candidates.data.reading_panel.set(preferences.reading_panel());
            candidates.data.english_hint.set(preferences.flag("candidates", "english_hint", true));
            candidates.data.vertical.set(preferences.vertical_candidates());
            candidates.data.appearance.set(crate::appearance::Appearance::from_document(&preferences));
            self.data.state.borrow_mut().candidates = Some(candidates);
            let keys: ITfKeystrokeMgr = thread.cast()?;
            keys.AdviseKeyEventSink(client, &self.to_interface::<ITfKeyEventSink>(), true)?;
            self.data
                .preserve_symbol_key(preferences.flag("shortcuts", "symbol_keyboard", true));
            let source: ITfSource = thread.cast()?;
            let thread_sink = source.AdviseSink(
                &ITfThreadMgrEventSink::IID,
                &self.to_interface::<ITfThreadMgrEventSink>(),
            )?;
            self.data.state.borrow_mut().thread_sink = thread_sink;
            let focus_sink = source.AdviseSink(
                &ITfThreadFocusSink::IID,
                &self.to_interface::<ITfThreadFocusSink>(),
            )?;
            {
                let mut s = self.data.state.borrow_mut();
                s.thread_sink = thread_sink;
                s.focus_sink = focus_sink;
            }
            let weak = Box::new(Rc::downgrade(&self.data));
            let watcher = ControlChannel::new(
                changed,
                (&*weak as *const std::rc::Weak<Data>).cast_mut().cast(),
            )?; // ControlChannel context is retained alongside its native window.
            watcher.offer_emoji(preferences.flag("shortcuts", "emoji_panel", true));
            self.data.state.borrow_mut().watcher = Some(watcher);
            self.data.watcher_context.replace(Some(weak));
            if let Ok(bar) = thread.cast::<ITfLangBarItemMgr>() {
                let button = mode::new(Rc::downgrade(&self.data));
                // TSF may host text input without exposing a language bar (including the unregistered harness).
                if bar.AddItem(&button).is_ok() {
                    let mode_sink = mode::observe_keyboard_mode(&thread, &button).ok();
                    let mut s = self.data.state.borrow_mut();
                    s.bar = Some(bar);
                    s.button = Some(button);
                    s.mode_sink = mode_sink;
                }
            }
            if !self.data.awaiting_profile.get() {
                self.data.prepare_engine()?;
            }
            Ok(())
        })();
        if let Err(e) = &result {
            super::trace(format_args!("ActivateEx: {e}"));
            let _ = self.data.deactivate();
        }
        result
    }
}
