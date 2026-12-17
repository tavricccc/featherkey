mod menu;
mod popup;

pub(super) use menu::{apply_profile_cmd, MenuCmd};

use super::{
    service::{Data, ModeSwitch},
    Count,
};
use std::{
    cell::{Cell, RefCell},
    rc::Weak,
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        UI::{TextServices::*, WindowsAndMessaging::*},
    },
};

fn current_app_name() -> Option<String> {
    let path = std::env::current_exe().ok()?;
    let name = path.file_name()?.to_str()?;
    (!name.is_empty()).then(|| name.to_owned())
}
pub(crate) unsafe fn icon(chinese: bool) -> Result<HICON> {
    let id = if chinese { 101 } else { 102 };
    let handle = LoadImageW(
        Some(HINSTANCE(super::module().0)),
        PCWSTR(id as *const u16),
        IMAGE_ICON,
        GetSystemMetrics(SM_CXSMICON),
        GetSystemMetrics(SM_CYSMICON),
        IMAGE_FLAGS(0),
    )?;
    Ok(HICON(handle.0))
}
#[no_mangle]
pub unsafe extern "C" fn sj_mode_icon(chinese: bool) -> isize {
    icon(chinese).map_or(0, |icon| icon.0 as isize)
}
// This object holds apartment-owned Rc/RefCell state; COM must dispatch to its STA.
#[implement(ITfLangBarItemButton, ITfSource, Agile = false)]
pub struct Button {
    owner: Weak<Data>,
    shown: Cell<bool>,
    menu_open: Cell<bool>,
    #[cfg(test)]
    test_elevation: Cell<Option<bool>>,
    sink: RefCell<Option<ITfLangBarItemSink>>,
    _count: Count,
}
pub fn new(owner: Weak<Data>) -> ITfLangBarItemButton {
    Button {
        owner,
        shown: Cell::new(true),
        menu_open: Cell::new(false),
        #[cfg(test)]
        test_elevation: Cell::new(None),
        sink: RefCell::new(None),
        _count: Count::new(),
    }
    .into()
}
pub fn refresh(button: &ITfLangBarItemButton) {
    unsafe {
        let object: &Button = button.as_impl();
        if let Some(sink) = object.sink.borrow().as_ref() {
            let _ = sink.OnUpdate(TF_LBI_ICON | TF_LBI_TEXT | TF_LBI_TOOLTIP | TF_LBI_STATUS);
        }
    }
}
// Windows can change keyboard open/close independently of the TIP's own shortcuts.
#[implement(ITfCompartmentEventSink, Agile = false)]
struct KeyboardModeObserver(ITfLangBarItemButton);

impl ITfCompartmentEventSink_Impl for KeyboardModeObserver_Impl {
    fn OnChange(&self, id: *const GUID) -> Result<()> {
        if unsafe { id.as_ref() } == Some(&GUID_COMPARTMENT_KEYBOARD_OPENCLOSE) {
            refresh(&self.0);
        }
        Ok(())
    }
}

pub(super) fn observe_keyboard_mode(
    thread: &ITfThreadMgr,
    button: &ITfLangBarItemButton,
) -> Result<(ITfSource, u32)> {
    let manager: ITfCompartmentMgr = thread.cast()?;
    let compartment = unsafe { manager.GetCompartment(&GUID_COMPARTMENT_KEYBOARD_OPENCLOSE)? };
    let source: ITfSource = compartment.cast()?;
    let observer: ITfCompartmentEventSink = KeyboardModeObserver(button.clone()).into();
    let cookie = unsafe { source.AdviseSink(&ITfCompartmentEventSink::IID, &observer)? };
    Ok((source, cookie))
}

impl ITfLangBarItem_Impl for Button_Impl {
    fn GetInfo(&self, out: *mut TF_LANGBARITEMINFO) -> Result<()> {
        unsafe {
            *out = TF_LANGBARITEMINFO {
                clsidService: crate::registration::SERVICE,
                guidItem: GUID_LBI_INPUTMODE,
                dwStyle: TF_LBI_STYLE_BTN_BUTTON | TF_LBI_STYLE_SHOWNINTRAY,
                ..Default::default()
            };
            let text: Vec<_> = "輕羽輸入法中英切換".encode_utf16().collect();
            (&mut (*out).szDescription)[..text.len()].copy_from_slice(&text);
        }
        Ok(())
    }
    fn GetStatus(&self) -> Result<u32> {
        Ok(if self.shown.get() {
            0
        } else {
            TF_LBI_STATUS_HIDDEN
        })
    }
    fn Show(&self, value: BOOL) -> Result<()> {
        self.shown.set(value.as_bool());
        if let Some(sink) = self.sink.borrow().as_ref() {
            unsafe {
                sink.OnUpdate(TF_LBI_ICON | TF_LBI_TEXT | TF_LBI_STATUS)?;
            }
        }
        Ok(())
    }
    fn GetTooltipString(&self) -> Result<BSTR> {
        if self.owner.upgrade().is_some_and(|o| {
            o.state
                .try_borrow()
                .is_ok_and(|s| s.snapshot.learning_unavailable)
        }) {
            return Ok("輕羽輸入法：選字學習暫時無法儲存；輸入仍可使用".into());
        }
        Ok("輕羽輸入法：點一下切換中英；右鍵開啟快捷選單".into())
    }
}
impl Button_Impl {
    fn elevated(&self) -> bool {
        #[cfg(test)]
        if let Some(elevated) = self.test_elevation.get() {
            return elevated;
        }
        crate::broker::elevated()
    }

    fn collect_menu_entries(&self) -> Vec<menu::MenuEntry> {
        let Some(owner) = self.owner.upgrade() else {
            return Vec::new();
        };
        let prefs = owner.menu_prefs();
        let chinese = owner.chinese();
        let (full_width, learning_unavailable, engine_open, privacy_allowed) = owner
            .state
            .try_borrow()
            .map(|s| {
                (
                    s.full_width,
                    s.snapshot.learning_unavailable,
                    s.engine.is_open(),
                    s.engine.privacy_allowed(),
                )
            })
            .unwrap_or((false, false, false, true));
        let app_name = current_app_name();
        let learning_pause = if !prefs.flag("input", "learning", true) {
            menu::LearningPause::None
        } else if !super::privacy::app_allows_learning(app_name.as_deref()) {
            menu::LearningPause::ThisApp
        } else if engine_open && !privacy_allowed {
            menu::LearningPause::SecureInput
        } else {
            menu::LearningPause::None
        };
        let can_open_settings = !crate::profile::uses_remote_profile();
        let can_edit_profile = can_open_settings && !self.elevated();
        let inputs = menu::MenuInputs {
            chinese,
            full_width,
            app_name,
            learning_pause,
            learning_unavailable,
            can_edit_profile,
            can_open_settings,
            installed_keyboards: crate::installation::available(),
        };
        menu::build_menu_spec(&prefs, &inputs)
    }

    fn dispatch_menu_cmd(&self, id: u32) -> Result<()> {
        let Some(cmd) = MenuCmd::from_id(id) else {
            return Ok(());
        };
        let Some(owner) = self.owner.upgrade() else {
            return Ok(());
        };
        match cmd {
            MenuCmd::ModeChinese => owner.set_chinese_mode(true),
            MenuCmd::ModeEnglish => owner.set_chinese_mode(false),
            MenuCmd::WidthHalf => owner.set_full_width_mode(false),
            MenuCmd::WidthFull => owner.set_full_width_mode(true),
            _ if cmd.edits_profile() => {
                if crate::profile::uses_remote_profile() || self.elevated() {
                    return Ok(());
                }
                let app_name = current_app_name();
                owner.apply_menu_profile_cmd(cmd, app_name.as_deref())
            }
            MenuCmd::AddWord => {
                // The menu took focus from no context of ours; use the focused document's top context.
                let thread = owner.state.try_borrow().ok().and_then(|s| s.thread.clone());
                // SAFETY: Querying focus/top context on the owning TSF STA thread with no RefCell borrow held.
                let context = thread.and_then(|t| unsafe { t.GetFocus().ok()?.GetTop().ok() });
                match context {
                    Some(context) => owner.show_word(&context),
                    None => Ok(()),
                }
            }
            MenuCmd::Symbols => {
                owner.open_symbols();
                Ok(())
            }
            MenuCmd::OpenSettings | MenuCmd::CheckUpdate => {
                if !crate::profile::uses_remote_profile() {
                    if cmd == MenuCmd::CheckUpdate {
                        owner.check_update();
                    } else {
                        owner.settings();
                    }
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }

    fn show_popup_menu(&self, pt: POINT) -> Result<()> {
        if self.menu_open.replace(true) {
            return Ok(());
        }
        let _guard = popup::MenuOpenGuard(&self.menu_open);
        let entries = self.collect_menu_entries();
        if entries.is_empty() {
            return Ok(());
        }
        let preferred_owner = self.owner.upgrade().and_then(|o| o.popup_owner_hwnd());
        if let Some(cmd_id) = popup::track_popup_menu(&entries, pt, preferred_owner) {
            self.dispatch_menu_cmd(cmd_id)?;
        }
        Ok(())
    }
}
impl ITfLangBarItemButton_Impl for Button_Impl {
    fn OnClick(&self, click: TfLBIClick, pt: &POINT, _: *const RECT) -> Result<()> {
        if click == TF_LBI_CLK_RIGHT {
            return self.show_popup_menu(*pt);
        }
        if click == TF_LBI_CLK_LEFT {
            if let Some(owner) = self.owner.upgrade() {
                owner.toggle(None, ModeSwitch::Command)?;
            }
        }
        Ok(())
    }
    fn InitMenu(&self, menu: Ref<ITfMenu>) -> Result<()> {
        let menu = menu.ok()?;
        let entries = self.collect_menu_entries();
        popup::populate_tsf_menu(menu, &entries)
    }
    fn OnMenuSelect(&self, id: u32) -> Result<()> {
        self.dispatch_menu_cmd(id)
    }
    fn GetText(&self) -> Result<BSTR> {
        Ok(if self.owner.upgrade().is_some_and(|o| o.chinese()) {
            "中"
        } else {
            "英"
        }
        .into())
    }
    fn GetIcon(&self) -> Result<HICON> {
        unsafe { icon(self.owner.upgrade().is_some_and(|o| o.chinese())) }
    }
}
impl ITfSource_Impl for Button_Impl {
    fn AdviseSink(&self, id: *const GUID, sink: Ref<IUnknown>) -> Result<u32> {
        unsafe {
            if *id != ITfLangBarItemSink::IID {
                return Err(E_NOINTERFACE.into());
            }
            *self.sink.borrow_mut() = Some(sink.ok()?.cast()?);
        }
        Ok(1)
    }
    fn UnadviseSink(&self, cookie: u32) -> Result<()> {
        if cookie != 1 {
            return Err(E_INVALIDARG.into());
        }
        self.sink.borrow_mut().take();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{atomic::{AtomicU32, Ordering}, Arc};
    use windows::Win32::System::{Com::*, Threading::GetCurrentThreadId, Variant::VARIANT};

    #[link(name = "ole32")]
    unsafe extern "system" {
        fn CoMarshalInterThreadInterfaceInStream(iid: *const GUID, object: *mut std::ffi::c_void, stream: *mut *mut std::ffi::c_void) -> HRESULT;
        fn CoGetInterfaceAndReleaseStream(stream: *mut std::ffi::c_void, iid: *const GUID, object: *mut *mut std::ffi::c_void) -> HRESULT;
    }

    // These recorders are deliberately agile and contain only thread-safe state.
    // A call into one records the thread on which the production object ran.
    #[implement(ITfLangBarItemSink)]
    struct ButtonObserver(Arc<AtomicU32>, Arc<AtomicU32>);
    impl ITfLangBarItemSink_Impl for ButtonObserver_Impl {
        fn OnUpdate(&self, flags: u32) -> Result<()> {
            self.0.store(unsafe { GetCurrentThreadId() }, Ordering::SeqCst);
            self.1.store(flags, Ordering::SeqCst);
            Ok(())
        }
    }

    #[implement(ITfEditRecord)]
    struct EditRecord(Arc<AtomicU32>);
    impl ITfEditRecord_Impl for EditRecord_Impl {
        fn GetSelectionStatus(&self) -> Result<BOOL> {
            self.0.store(unsafe { GetCurrentThreadId() }, Ordering::SeqCst);
            Ok(BOOL(0))
        }
        fn GetTextAndPropertyUpdates(&self, _: GET_TEXT_AND_PROPERTY_UPDATES_FLAGS, _: *const *const GUID, _: u32) -> Result<IEnumTfRanges> {
            Err(E_NOTIMPL.into())
        }
    }

    #[test]
    fn external_keyboard_mode_changes_refresh_the_language_bar_until_detached() {
        std::thread::spawn(|| unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
            {
                let thread: ITfThreadMgrEx = CoCreateInstance(&CLSID_TF_ThreadMgr, None, CLSCTX_INPROC_SERVER).unwrap();
                let mut client = 0;
                thread.ActivateEx(&mut client, TF_TMAE_NOACTIVATETIP | TF_TMAE_NOACTIVATEKEYBOARDLAYOUT).unwrap();
                let thread_manager: ITfThreadMgr = thread.cast().unwrap();
                let manager: ITfCompartmentMgr = thread.cast().unwrap();
                let compartment = manager.GetCompartment(&GUID_COMPARTMENT_KEYBOARD_OPENCLOSE).unwrap();
                let service = super::super::service::new();
                let owner: &super::super::service::Service = service.as_impl();
                owner.data.state.borrow_mut().thread = Some(thread_manager.clone());
                let button = new(std::rc::Rc::downgrade(&owner.data));
                let button_source: ITfSource = button.cast().unwrap();
                let flags = Arc::new(AtomicU32::new(0));
                let observer: ITfLangBarItemSink =
                    ButtonObserver(Arc::new(AtomicU32::new(0)), flags.clone()).into();
                let button_cookie = button_source.AdviseSink(&ITfLangBarItemSink::IID, &observer).unwrap();

                compartment.SetValue(client, &VARIANT::from(1i32)).unwrap();
                assert_eq!(button.GetText().unwrap().to_string(), "中");
                assert_eq!(flags.load(Ordering::SeqCst), 0, "a compartment write alone does not invalidate the button");

                let (mode_source, cookie) = observe_keyboard_mode(&thread_manager, &button).unwrap();
                for (value, expected) in [(0i32, "英"), (1, "中")] {
                    flags.store(0, Ordering::SeqCst);
                    compartment.SetValue(client, &VARIANT::from(value)).unwrap();
                    assert_eq!(button.GetText().unwrap().to_string(), expected);
                    assert_eq!(flags.load(Ordering::SeqCst) & (TF_LBI_ICON | TF_LBI_TEXT), TF_LBI_ICON | TF_LBI_TEXT);
                }

                mode_source.UnadviseSink(cookie).unwrap();
                flags.store(0, Ordering::SeqCst);
                compartment.SetValue(client, &VARIANT::from(0i32)).unwrap();
                assert_eq!(flags.load(Ordering::SeqCst), 0, "deactivation detaches the notification");
                button_source.UnadviseSink(button_cookie).unwrap();
                owner.data.state.borrow_mut().thread.take();
                thread.Deactivate().unwrap();
            }
            CoUninitialize();
        }).join().unwrap();
    }

    #[test]
    fn marshaled_button_and_service_callbacks_stay_on_owner_thread() {
        std::thread::spawn(|| unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
            let owner_thread = GetCurrentThreadId();
            let button_thread = Arc::new(AtomicU32::new(0));
            let button_flags = Arc::new(AtomicU32::new(0));
            let edit_thread = Arc::new(AtomicU32::new(0));
            let button = new(Weak::new());
            let source: ITfSource = button.cast().unwrap();
            let observer: ITfLangBarItemSink = ButtonObserver(button_thread.clone(), button_flags.clone()).into();
            let cookie = source.AdviseSink(&ITfLangBarItemSink::IID, &observer).unwrap();
            let service = super::super::service::new();
            let edits: ITfTextEditSink = service.cast().unwrap();
            let mut button_stream = std::ptr::null_mut();
            CoMarshalInterThreadInterfaceInStream(&ITfLangBarItemButton::IID, button.as_raw(), &mut button_stream).ok().unwrap();
            let mut edit_stream = std::ptr::null_mut();
            CoMarshalInterThreadInterfaceInStream(&ITfTextEditSink::IID, edits.as_raw(), &mut edit_stream).ok().unwrap();
            let streams = (button_stream as usize, edit_stream as usize);
            let edit_observation = edit_thread.clone();
            let (send, receive) = std::sync::mpsc::channel();
            let worker = std::thread::spawn(move || {
                CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
                let result = (|| -> Result<()> {
                    let mut raw = std::ptr::null_mut();
                    CoGetInterfaceAndReleaseStream(streams.0 as _, &ITfLangBarItemButton::IID, &mut raw).ok()?;
                    let proxy = ITfLangBarItemButton::from_raw(raw);
                    proxy.Show(true)?;
                    let mut raw = std::ptr::null_mut();
                    CoGetInterfaceAndReleaseStream(streams.1 as _, &ITfTextEditSink::IID, &mut raw).ok()?;
                    let proxy = ITfTextEditSink::from_raw(raw);
                    let record: ITfEditRecord = EditRecord(edit_observation).into();
                    proxy.OnEndEdit(None, 0, &record)?;
                    Ok(())
                })();
                CoUninitialize();
                send.send(result.map_err(|error| error.code().0)).unwrap();
            });
            let started = std::time::Instant::now();
            let result = loop {
                let mut message = MSG::default();
                while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                    let _ = TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
                if let Ok(result) = receive.try_recv() { break result; }
                assert!(started.elapsed() < std::time::Duration::from_secs(5), "cross-apartment callbacks timed out");
                std::thread::sleep(std::time::Duration::from_millis(1));
            };
            worker.join().unwrap();
            result.unwrap();
            let observed = (button_thread.load(Ordering::SeqCst), edit_thread.load(Ordering::SeqCst));
            eprintln!("COM callback threads: owner={owner_thread}, button={}, service={}", observed.0, observed.1);
            refresh(&button);
            assert_ne!(button_flags.load(Ordering::SeqCst) & TF_LBI_TOOLTIP, 0, "learning health changes must invalidate the language-bar tooltip");
            source.UnadviseSink(cookie).unwrap();
            drop(observer);
            drop(source);
            drop(button);
            drop(edits);
            drop(service);
            CoUninitialize();
            assert_eq!(observed, (owner_thread, owner_thread), "COM dispatched apartment-owned state onto another thread");
        }).join().unwrap();
    }

    use super::popup::tests::{Recorded, RecordedMenu};

    fn init_menu(button: &ITfLangBarItemButton) -> Vec<(u32, u32, String)> {
        let recorded: Recorded = Default::default();
        let menu: ITfMenu = RecordedMenu(recorded.clone()).into();
        // SAFETY: Called on the STA thread that owns `button`.
        unsafe { button.InitMenu(&menu).unwrap() };
        let items = recorded.borrow().clone();
        items
    }

    fn in_menu_fixture() -> bool {
        const ISOLATED_ENV: &str = "FEATHERKEY_MODE_MENU_FIXTURE";
        if std::env::var_os(ISOLATED_ENV).is_none() {
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let local = std::env::temp_dir().join(format!(
                "shanjie-mode-menu-{}-{stamp}",
                std::process::id()
            ));
            std::fs::create_dir_all(&local).unwrap();
            let out = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "tsf::mode::tests::left_click_and_shortcut_menu_update_modes_and_isolated_profile"])
                .arg("--nocapture")
                .env(ISOLATED_ENV, "1")
                .env("SHANJIE_TEST_PROFILE", "1")
                .env("LOCALAPPDATA", &local)
                .output()
                .unwrap();
            std::fs::remove_dir_all(&local).unwrap();
            assert!(out.status.success(), "{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
            return false;
        }
        assert_eq!(std::env::var("SHANJIE_TEST_PROFILE").as_deref(), Ok("1"));
        true
    }

    #[test]
    fn left_click_and_shortcut_menu_update_modes_and_isolated_profile() {
        if !in_menu_fixture() {
            return;
        }
        // SAFETY: Isolated STA thread initializes COM, exercises local TSF COM objects, and uninitializes COM.
        std::thread::spawn(|| unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
            {
                let thread: ITfThreadMgrEx = CoCreateInstance(&CLSID_TF_ThreadMgr, None, CLSCTX_INPROC_SERVER).unwrap();
                let mut client = 0;
                thread.ActivateEx(&mut client, TF_TMAE_NOACTIVATETIP | TF_TMAE_NOACTIVATEKEYBOARDLAYOUT).unwrap();
                let thread_manager: ITfThreadMgr = thread.cast().unwrap();
                let manager: ITfCompartmentMgr = thread.cast().unwrap();
                let conv = manager.GetCompartment(&GUID_COMPARTMENT_KEYBOARD_INPUTMODE_CONVERSION).unwrap();
                let service = super::super::service::new();
                let owner: &super::super::service::Service = service.as_impl();
                {
                    let mut s = owner.data.state.borrow_mut();
                    s.thread = Some(thread_manager.clone());
                    s.client = client;
                    s.prefs = crate::profile::load(&crate::profile::path()).unwrap();
                }
                owner.data.set_mode(true).unwrap();
                let button = new(std::rc::Rc::downgrade(&owner.data));

                // Left click still toggles Chinese <-> English.
                button.OnClick(TF_LBI_CLK_LEFT, POINT::default(), std::ptr::null()).unwrap();
                assert_eq!(button.GetText().unwrap().to_string(), "英");
                button.OnClick(TF_LBI_CLK_LEFT, POINT::default(), std::ptr::null()).unwrap();
                assert_eq!(button.GetText().unwrap().to_string(), "中");

                // Exercise both host permissions even on an elevated CI runner.
                let object: &Button = button.as_impl();
                object.test_elevation.set(Some(true));
                let restricted = init_menu(&button);
                assert!(restricted.iter().any(|(_, flags, t)|
                    t == "輸出模式" && flags & TF_LBMENUF_SUBMENU != 0 && flags & TF_LBMENUF_GRAYED != 0));
                let simplified = MenuCmd::Output(crate::profile::TextOutput::Simplified).id();
                let path = crate::profile::path();
                let before = crate::profile::load(&path).unwrap().content();
                button.OnMenuSelect(simplified).unwrap();
                assert_eq!(crate::profile::load(&path).unwrap().content(), before);
                assert!(!owner.data.menu_prefs().flag("input", "simplified_output", false));

                object.test_elevation.set(Some(false));
                let recorded = init_menu(&button);
                assert!(recorded.iter().any(|(id, _, t)| *id == MenuCmd::WidthFull.id() && t == "全形"));
                assert!(recorded.iter().any(|(id, flags, t)| *id == simplified
                    && flags & TF_LBMENUF_GRAYED == 0 && t == "簡體中文輸出"));
                assert!(recorded.iter().any(|(id, _, t)| *id == MenuCmd::OpenSettings.id() && t == "輕羽輸入法設定…"));
                assert!(recorded.iter().all(|(_, _, t)| t != "語意校正" && t != "已開啟的詞包"));

                // Session toggles via OnMenuSelect.
                button.OnMenuSelect(MenuCmd::ModeEnglish.id()).unwrap();
                assert!(!owner.data.chinese());
                button.OnMenuSelect(MenuCmd::ModeChinese.id()).unwrap();
                assert!(owner.data.chinese());
                button.OnMenuSelect(MenuCmd::WidthFull.id()).unwrap();
                assert!(owner.data.state.borrow().full_width);
                assert_ne!(i32::try_from(&conv.GetValue().unwrap()).unwrap() as u32 & TF_CONVERSIONMODE_FULLSHAPE, 0);
                button.OnMenuSelect(MenuCmd::WidthHalf.id()).unwrap();
                assert!(!owner.data.state.borrow().full_width);

                // Persistent profile toggles via OnMenuSelect save to isolated profile and refresh prefs.
                button.OnMenuSelect(simplified).unwrap();
                assert!(owner.data.menu_prefs().flag("input", "simplified_output", false));
                assert!(crate::profile::load(&crate::profile::path()).unwrap().flag("input", "simplified_output", false));
                button.OnMenuSelect(MenuCmd::ToggleRootReverse.id()).unwrap();
                assert!(crate::profile::load(&crate::profile::path()).unwrap().flag("input", "root_lookup_reverse", false));
                button.OnMenuSelect(MenuCmd::ToggleThisAppChat.id()).unwrap();
                let app = current_app_name().unwrap();
                assert_eq!(owner.data.menu_prefs().ranking(Some(&app)), 0);

                // Unknown and header/status IDs are safely ignored.
                button.OnMenuSelect(0).unwrap();
                button.OnMenuSelect(202).unwrap();
                assert!(owner.data.chinese());

                owner.data.state.borrow_mut().thread.take();
                thread.Deactivate().unwrap();
            }
            CoUninitialize();
        }).join().unwrap();
    }
}
