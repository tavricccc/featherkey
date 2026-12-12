//! Per-apartment TSF activation handoff. The COM object's identity stays in its original DLL.
use super::{
    resident,
    service::{self, Service_Impl},
    Count,
};
use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
    os::windows::ffi::OsStrExt,
    path::PathBuf,
    rc::{Rc, Weak},
    time::{Duration, Instant},
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        System::LibraryLoader::*,
        UI::{Input::KeyboardAndMouse::GetAsyncKeyState, TextServices::*, WindowsAndMessaging::*},
    },
};

#[interface("836befb5-eff3-4f10-87d3-faf2cb554c69")]
pub(super) unsafe trait IFeatherkeyReloadV1: IUnknown {
    fn capture_mode(&self, mode: *mut u32) -> HRESULT;
    fn restore_mode(&self, mode: u32) -> HRESULT;
    fn release_spare(&self) -> HRESULT;
}

impl IFeatherkeyReloadV1_Impl for Service_Impl {
    unsafe fn capture_mode(&self, mode: *mut u32) -> HRESULT {
        match self.data.reload_mode() {
            Some(current) => {
                *mode = current;
                S_OK
            }
            None => S_FALSE,
        }
    }

    unsafe fn restore_mode(&self, mode: u32) -> HRESULT {
        let restore = || -> Result<()> {
            self.data.ensure_engine()?;
            self.data.state.borrow_mut().full_width = mode & 2 != 0;
            self.data.set_mode(mode & 1 != 0)
        };
        restore().into()
    }

    unsafe fn release_spare(&self) -> HRESULT {
        resident::invalidate();
        S_OK
    }
}

#[no_mangle]
pub unsafe extern "system" fn FeatherkeyCreateTipV1(out: *mut *mut c_void) -> HRESULT {
    if out.is_null() {
        return E_POINTER;
    }
    *out = service::new().into_raw();
    S_OK
}

#[derive(Clone)]
struct Backend {
    version: PathBuf,
    tip: ITfTextInputProcessorEx,
    control: IFeatherkeyReloadV1,
}

impl Backend {
    fn new(version: PathBuf, tip: ITfTextInputProcessorEx) -> Result<Self> {
        let control = tip.cast()?;
        Ok(Self {
            version,
            tip,
            control,
        })
    }

    unsafe fn load(version: PathBuf) -> Result<Self> {
        let arch = if cfg!(target_pointer_width = "64") {
            "x64"
        } else {
            "x86"
        };
        let dll = version.join(arch).join(crate::brand::DLL);
        let wide: Vec<u16> = dll.as_os_str().encode_wide().chain(Some(0)).collect();
        let module = LoadLibraryExW(
            PCWSTR(wide.as_ptr()),
            None,
            LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32,
        )?;
        let result = (|| {
            let create =
                GetProcAddress(module, s!("FeatherkeyCreateTipV1")).ok_or(E_NOINTERFACE)?;
            let create: unsafe extern "system" fn(*mut *mut c_void) -> HRESULT =
                std::mem::transmute(create);
            let mut tip = std::ptr::null_mut();
            create(&mut tip).ok()?;
            let backend = Self::new(version, ITfTextInputProcessorEx::from_raw(tip))?;

            // An old TSF object or window procedure can outlive deactivation. Its code stays mapped.
            let mut pinned = HMODULE::default();
            GetModuleHandleExW(
                GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_PIN,
                PCWSTR(module.0.cast()),
                &mut pinned,
            )?;
            Ok(backend)
        })();
        let _ = FreeLibrary(module);
        result
    }
}

struct Monitor {
    hwnd: HWND,
    _callback: Box<Weak<Runtime>>,
}

impl Monitor {
    fn new(runtime: &Rc<Runtime>) -> Result<Self> {
        unsafe {
            let class = w!("Featherkey.TipReload.V1");
            let module = HINSTANCE(super::module().0);
            RegisterClassW(&WNDCLASSW {
                hInstance: module,
                lpszClassName: class,
                lpfnWndProc: Some(monitor_proc),
                ..Default::default()
            });
            let callback = Box::new(Rc::downgrade(runtime));
            let hwnd = CreateWindowExW(
                Default::default(),
                class,
                w!(""),
                Default::default(),
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                Some(module),
                Some(std::ptr::from_ref(&*callback).cast()),
            )?;
            let monitor = Self {
                hwnd,
                _callback: callback,
            };
            if SetTimer(Some(hwnd), 1, 1000, None) == 0 {
                return Err(Error::from_thread());
            }
            Ok(monitor)
        }
    }
}

impl Drop for Monitor {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

unsafe extern "system" fn monitor_proc(
    hwnd: HWND,
    message: u32,
    wp: WPARAM,
    lp: LPARAM,
) -> LRESULT {
    if message == WM_NCCREATE {
        SetWindowLongPtrW(
            hwnd,
            GWLP_USERDATA,
            (*(lp.0 as *const CREATESTRUCTW)).lpCreateParams as _,
        );
    }
    if message == WM_TIMER && wp.0 == 1 {
        let weak = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Weak<Runtime>;
        if let Some(runtime) = weak.as_ref().and_then(Weak::upgrade) {
            runtime.tick();
        }
        return LRESULT(0);
    }
    DefWindowProcW(hwnd, message, wp, lp)
}

#[derive(Clone)]
struct Activation {
    thread: ITfThreadMgr,
    client: u32,
    flags: u32,
}

impl Activation {
    unsafe fn start(&self, backend: &Backend, mode: u32) -> Result<()> {
        backend
            .tip
            .ActivateEx(&self.thread, self.client, self.flags)?;
        backend.control.restore_mode(mode).ok()
    }
}

#[derive(Default)]
struct Retry {
    target: PathBuf,
    delay: Duration,
    // None means this DLL lacks the required handoff interface.
    next: Option<Instant>,
}

impl Retry {
    fn allowed(&self, version: &std::path::Path, now: Instant) -> bool {
        self.target != version || self.next.is_some_and(|at| now >= at)
    }

    fn failed(&mut self, target: PathBuf, now: Instant, incompatible: bool) {
        self.delay = if self.target == target {
            (self.delay * 2).min(Duration::from_secs(120))
        } else {
            Duration::from_secs(2)
        };
        self.target = target;
        self.next = (!incompatible).then(|| now + self.delay);
    }
}

#[test]
fn transient_handoff_failure_allows_the_same_update_after_recovery() {
    let mut retry = Retry::default();
    let version = PathBuf::from("versions/new");
    let now = Instant::now();
    assert!(retry.allowed(&version, now));
    retry.failed(version.clone(), now, false);
    assert!(!retry.allowed(&version, now));
    let second = now + Duration::from_secs(2);
    assert!(retry.allowed(&version, second));
    retry.failed(version.clone(), second, false);
    assert!(!retry.allowed(&version, second + Duration::from_secs(2)));
    assert!(retry.allowed(&version, second + Duration::from_secs(4)));
    retry.failed(version.clone(), second, true);
    assert!(!retry.allowed(&version, second + Duration::from_secs(300)));
    assert!(retry.allowed(std::path::Path::new("versions/newer"), second));
}

struct Runtime {
    versions: PathBuf,
    backend: RefCell<Backend>,
    active: RefCell<Option<Activation>>,
    monitor: RefCell<Option<Monitor>>,
    recovering: Cell<Option<u32>>,
    switching: Cell<bool>,
    retry: RefCell<Retry>,
}

impl Runtime {
    fn tick(&self) {
        let Some(activation) = self.active.borrow().clone() else {
            return;
        };
        if self.switching.replace(true) {
            return;
        }
        unsafe { self.handoff(&activation) };
        self.switching.set(false);
    }

    unsafe fn handoff(&self, activation: &Activation) {
        let current = self.backend.borrow().clone();
        if let Some(mode) = self.recovering.get() {
            let restored = activation.start(&current, mode);
            if restored.is_ok() && self.active.borrow().is_some() {
                self.recovering.set(None);
            } else {
                let _ = current.tip.Deactivate();
            }
            return;
        }
        let Some(version) = crate::installation::published_version(&self.versions) else {
            return;
        };
        if version == current.version || !self.retry.borrow().allowed(&version, Instant::now()) {
            return;
        }
        let mut mode = 0;
        if current.control.capture_mode(&mut mode) != S_OK
            || (1..=255).any(|key| GetAsyncKeyState(key) < 0)
        {
            return;
        }
        if !crate::broker::ready_for_handoff(&version.join("data")) {
            self.retry.borrow_mut().failed(version, Instant::now(), false);
            return;
        }
        let next = match Backend::load(version.clone()) {
            Ok(next) => next,
            Err(error) => {
                self.retry.borrow_mut().failed(version, Instant::now(), error.code() == E_NOINTERFACE);
                super::trace(format_args!("TIP update load failed: {error}"));
                return;
            }
        };
        if self.active.borrow().is_none() || current.control.capture_mode(&mut mode) != S_OK {
            return;
        }
        let stopped = current.tip.Deactivate();
        if self.active.borrow().is_none() {
            return;
        }
        let result = stopped.and_then(|_| activation.start(&next, mode));
        if result.is_ok() && self.active.borrow().is_some() {
            self.backend.replace(next);
            let _ = current.control.release_spare();
            self.retry.replace(Retry::default());
            return;
        }
        let _ = next.tip.Deactivate();
        if self.active.borrow().is_some() {
            self.retry.borrow_mut().failed(version, Instant::now(), false);
            let restored = activation.start(&current, mode);
            if restored.is_err() || self.active.borrow().is_none() {
                let _ = current.tip.Deactivate();
                self.recovering.set(Some(mode));
            }
        }
    }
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
    Agile = false
)]
struct Reloadable {
    runtime: Rc<Runtime>,
    _count: Count,
}

pub(super) fn new() -> Option<ITfTextInputProcessorEx> {
    let version = super::binary()?;
    let versions = version.parent()?.to_owned();
    if versions.file_name()? != "versions" {
        return None;
    }
    let backend = Backend::new(version, service::new()).ok()?;
    Some(
        Reloadable {
            runtime: Rc::new(Runtime {
                versions,
                backend: RefCell::new(backend),
                active: RefCell::new(None),
                monitor: RefCell::new(None),
                recovering: Cell::new(None),
                switching: Cell::new(false),
                retry: RefCell::default(),
            }),
            _count: Count::new(),
        }
        .into(),
    )
}

impl Reloadable_Impl {
    fn backend<T: Interface>(&self) -> Result<T> {
        self.runtime.backend.borrow().tip.cast()
    }
}

impl ITfTextInputProcessor_Impl for Reloadable_Impl {
    fn Activate(&self, thread: Ref<ITfThreadMgr>, client: u32) -> Result<()> {
        ITfTextInputProcessorEx_Impl::ActivateEx(self, thread, client, 0)
    }

    fn Deactivate(&self) -> Result<()> {
        self.runtime.monitor.borrow_mut().take();
        self.runtime.active.borrow_mut().take();
        self.runtime.recovering.set(None);
        if self.runtime.switching.get() {
            return Ok(());
        }
        unsafe { self.backend::<ITfTextInputProcessorEx>()?.Deactivate() }
    }
}

impl ITfTextInputProcessorEx_Impl for Reloadable_Impl {
    fn ActivateEx(&self, thread: Ref<ITfThreadMgr>, client: u32, flags: u32) -> Result<()> {
        let thread = thread.ok()?;
        unsafe {
            self.backend::<ITfTextInputProcessorEx>()?
                .ActivateEx(thread, client, flags)?
        };
        self.runtime.active.replace(Some(Activation {
            thread: thread.clone(),
            client,
            flags,
        }));
        self.runtime
            .monitor
            .replace(Monitor::new(&self.runtime).ok());
        Ok(())
    }
}

impl ITfKeyEventSink_Impl for Reloadable_Impl {
    fn OnSetFocus(&self, foreground: BOOL) -> Result<()> {
        unsafe {
            self.backend::<ITfKeyEventSink>()?
                .OnSetFocus(foreground.as_bool())
        }
    }
    fn OnTestKeyDown(&self, context: Ref<ITfContext>, key: WPARAM, flags: LPARAM) -> Result<BOOL> {
        unsafe {
            self.backend::<ITfKeyEventSink>()?
                .OnTestKeyDown(context.as_ref(), key, flags)
        }
    }
    fn OnTestKeyUp(&self, context: Ref<ITfContext>, key: WPARAM, flags: LPARAM) -> Result<BOOL> {
        unsafe {
            self.backend::<ITfKeyEventSink>()?
                .OnTestKeyUp(context.as_ref(), key, flags)
        }
    }
    fn OnKeyDown(&self, context: Ref<ITfContext>, key: WPARAM, flags: LPARAM) -> Result<BOOL> {
        unsafe {
            self.backend::<ITfKeyEventSink>()?
                .OnKeyDown(context.as_ref(), key, flags)
        }
    }
    fn OnKeyUp(&self, context: Ref<ITfContext>, key: WPARAM, flags: LPARAM) -> Result<BOOL> {
        unsafe {
            self.backend::<ITfKeyEventSink>()?
                .OnKeyUp(context.as_ref(), key, flags)
        }
    }
    fn OnPreservedKey(&self, context: Ref<ITfContext>, key: *const GUID) -> Result<BOOL> {
        unsafe {
            self.backend::<ITfKeyEventSink>()?
                .OnPreservedKey(context.as_ref(), key)
        }
    }
}

impl ITfCompositionSink_Impl for Reloadable_Impl {
    fn OnCompositionTerminated(&self, cookie: u32, composition: Ref<ITfComposition>) -> Result<()> {
        unsafe {
            self.backend::<ITfCompositionSink>()?
                .OnCompositionTerminated(cookie, composition.as_ref())
        }
    }
}

impl ITfThreadMgrEventSink_Impl for Reloadable_Impl {
    fn OnInitDocumentMgr(&self, doc: Ref<ITfDocumentMgr>) -> Result<()> {
        unsafe {
            self.backend::<ITfThreadMgrEventSink>()?
                .OnInitDocumentMgr(doc.as_ref())
        }
    }
    fn OnUninitDocumentMgr(&self, doc: Ref<ITfDocumentMgr>) -> Result<()> {
        unsafe {
            self.backend::<ITfThreadMgrEventSink>()?
                .OnUninitDocumentMgr(doc.as_ref())
        }
    }
    fn OnSetFocus(&self, doc: Ref<ITfDocumentMgr>, previous: Ref<ITfDocumentMgr>) -> Result<()> {
        unsafe {
            self.backend::<ITfThreadMgrEventSink>()?
                .OnSetFocus(doc.as_ref(), previous.as_ref())
        }
    }
    fn OnPushContext(&self, context: Ref<ITfContext>) -> Result<()> {
        unsafe {
            self.backend::<ITfThreadMgrEventSink>()?
                .OnPushContext(context.as_ref())
        }
    }
    fn OnPopContext(&self, context: Ref<ITfContext>) -> Result<()> {
        unsafe {
            self.backend::<ITfThreadMgrEventSink>()?
                .OnPopContext(context.as_ref())
        }
    }
}

impl ITfTextLayoutSink_Impl for Reloadable_Impl {
    fn OnLayoutChange(
        &self,
        context: Ref<ITfContext>,
        code: TfLayoutCode,
        view: Ref<ITfContextView>,
    ) -> Result<()> {
        unsafe {
            self.backend::<ITfTextLayoutSink>()?.OnLayoutChange(
                context.as_ref(),
                code,
                view.as_ref(),
            )
        }
    }
}

impl ITfTextEditSink_Impl for Reloadable_Impl {
    fn OnEndEdit(
        &self,
        context: Ref<ITfContext>,
        cookie: u32,
        record: Ref<ITfEditRecord>,
    ) -> Result<()> {
        unsafe {
            self.backend::<ITfTextEditSink>()?
                .OnEndEdit(context.as_ref(), cookie, record.as_ref())
        }
    }
}

impl ITfThreadFocusSink_Impl for Reloadable_Impl {
    fn OnSetThreadFocus(&self) -> Result<()> {
        unsafe { self.backend::<ITfThreadFocusSink>()?.OnSetThreadFocus() }
    }
    fn OnKillThreadFocus(&self) -> Result<()> {
        unsafe { self.backend::<ITfThreadFocusSink>()?.OnKillThreadFocus() }
    }
}

impl ITfDisplayAttributeProvider_Impl for Reloadable_Impl {
    fn EnumDisplayAttributeInfo(&self) -> Result<IEnumTfDisplayAttributeInfo> {
        unsafe {
            self.backend::<ITfDisplayAttributeProvider>()?
                .EnumDisplayAttributeInfo()
        }
    }
    fn GetDisplayAttributeInfo(&self, guid: *const GUID) -> Result<ITfDisplayAttributeInfo> {
        unsafe {
            self.backend::<ITfDisplayAttributeProvider>()?
                .GetDisplayAttributeInfo(guid)
        }
    }
}
