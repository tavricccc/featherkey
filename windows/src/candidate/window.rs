use super::*;

impl Host {
    pub fn start(callback: HWND, owner: Option<HWND>) -> Result<Box<Self>> {
        // SAFETY: The boxed Host has a stable address until its HWND is destroyed in Drop.
        unsafe {
            let text_factory: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let text = Text::new(&text_factory)?;
            let mut host = Box::new(Self {
                window: HWND::default(),
                owner,
                callback,
                sequence: 0,
                pressed: None,
                wheel_delta: 0,
                state: Snapshot::default(),
                vertical: true,
                visible_rows: 0,
                theme: 0,
                appearance: crate::appearance::Appearance::default(),
                size: 16,
                scale: 1.0,
                row: 28.0,
                text_factory,
                text,
                palette: Palette::new(0)?,
                palette_for: (0, crate::appearance::Appearance::default()),
                formats: None,
                labels: HashMap::new(),
                words: HashMap::new(),
                generation: 0,
                items: Vec::new(),
                reading: None,
                reading_width: 0.0,
                reading_height: 0.0,
                reading_mark: None,
                reading_middle: 0.0,
                panel: (0.0, 0.0),
                above: false,
                opened: None,
                glide: None,
                origin: (0, 0),
                morph: None,
                start: 0,
                end: 0,
                work_width: 0.0,
                work_height: 0.0,
                anchor_right: true,
                english_hint: true,
                root_preview: None,
                root_selected: None,
                root_codes: None,
                root_hits: Vec::new(),
                buffer: Default::default(),
                backdrop: Default::default(),
                rest: Default::default(),
            });
            host.create_window(owner)?;
            Ok(host)
        }
    }

    unsafe fn create_window(&mut self, owner: Option<HWND>) -> Result<()> {
        let module = crate::tsf::module();
        let wc = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: HINSTANCE(module.0),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: w!("ShanjieRustCandidates"),
            ..Default::default()
        };
        RegisterClassW(&wc);
        let awareness = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let created = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            wc.lpszClassName,
            w!("輕羽注音候選"),
            WS_POPUP,
            0,
            0,
            1,
            1,
            owner,
            None,
            Some(HINSTANCE(module.0)),
            Some((self as *mut Self).cast()),
        );
        SetThreadDpiAwarenessContext(awareness);
        self.window = created?;
        let disabled = 1i32;
        DwmSetWindowAttribute(
            self.window,
            DWMWA_TRANSITIONS_FORCEDISABLED,
            (&disabled as *const i32).cast(),
            4,
        )?;
        Ok(())
    }
    pub fn hide(&mut self) {
        self.sequence = self.sequence.wrapping_add(1);
        self.pressed = None;
        self.wheel_delta = 0;
        self.opened = None;
        self.glide = None;
        self.morph = None;
        if !self.shown() {
            return;
        }
        // SAFETY: Both operations target the timer and window owned by this Host.
        unsafe {
            let _ = KillTimer(Some(self.window), TIMER);
            let _ = ShowWindow(self.window, SW_HIDE);
        }
    }
    pub fn shown(&self) -> bool {
        // SAFETY: The Host retains its HWND until Drop.
        unsafe { IsWindowVisible(self.window).as_bool() }
    }
    /// Win32 resolves a child window passed as a popup's owner to its top-level root ancestor
    /// (in UWP hosts such as Notepads `CoreWindow` sits beneath `ApplicationFrameWindow`),
    /// so comparing `GetWindow(GW_OWNER)` directly against the child HWND would recreate the
    /// candidate window on every update and make it flicker.
    pub(crate) fn owner_matches(&self, requested: Option<HWND>) -> bool {
        let Some(requested) = requested else {
            return true;
        };
        // SAFETY: All queries are read-only HWND checks on this UI thread.
        unsafe {
            if self.owner == Some(requested) {
                return IsWindow(Some(requested)).as_bool();
            }
            let root = GetAncestor(requested, GA_ROOT);
            let root = if root.is_invalid() { requested } else { root };
            GetWindow(self.window, GW_OWNER).ok() == Some(root)
        }
    }
    pub(super) fn root_at(&self, x: i32, y: i32) -> Option<usize> {
        let ratio = self.size as f32 / 16.0;
        let x = x as f32 / self.scale - SIDE - READING_SIDE * ratio;
        let y = y as f32 / self.scale - TOP - READING_TOP * ratio;
        if !(0.0..self.reading_height).contains(&y) {
            return None;
        }
        self.root_hits
            .iter()
            .find_map(|&(index, left, right)| (left..right).contains(&x).then_some(index))
    }
    pub(crate) fn can_scroll(&self) -> bool {
        let minimum = if self.scroll_by_item() {
            1
        } else {
            crate::input::CANDIDATE_PAGE_SIZE
        };
        !self.state.reading_hint
            && !self.state.prediction_pending
            && !self.state.candidates.is_empty()
            && (self.state.prediction || self.state.total as usize > minimum)
    }
    pub(crate) fn scroll_by_item(&self) -> bool {
        self.state.prediction || self.vertical_order()
    }
    pub fn publish(
        &mut self,
        state: Snapshot,
        theme: u32,
        size: u32,
        vertical: bool,
        caret: RECT,
        visible: bool,
    ) -> Result<()> {
        // SAFETY: Window, drawing resources and the DPI context belong to this UI thread.
        unsafe {
            let state = crate::input::prediction_wait_view(state, &self.state);
            self.sequence = self.sequence.wrapping_add(1);
            self.pressed = None;
            if !visible
                || (state.candidates.is_empty()
                    && state.preedit.is_empty()
                    && state.english_run_utf16_len == 0
                    && self.root_codes.is_none())
            {
                self.hide();
                return Ok(());
            }
            let shown = self.shown();
            // A panel on screen glides from where it is drawn now, even halfway through an earlier glide.
            let (was, at) = self.view();
            // Moving the selection inside the same page glides the highlight from where it is drawn now.
            let same = shown
                && self.state.candidates == state.candidates
                && self.state.first == state.first
                && self.size == size;
            let from = if same && self.state.selected != state.selected {
                self.highlight()
            } else {
                None
            };
            let page = self.start;
            if self.state.candidates != state.candidates
                || self.state.first != state.first
                || self.state.columns != state.columns
                || self.vertical != vertical
            {
                self.start = 0;
                self.wheel_delta = 0;
            }
            self.state = state;
            self.rest.get_mut().current = false;
            self.vertical = vertical;
            self.theme = theme;
            self.size = size;
            // Settings and theme changes refresh the palette as they are broadcast.
            if self.palette_for != (theme, self.appearance) {
                self.palette = Palette::with(theme, self.appearance)?;
                self.palette_for = (theme, self.appearance);
            }
            let monitor = work_area(caret)?;
            let awareness =
                SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let result = (|| -> Result<()> {
                let scale = self.scale;
                self.place(caret, shown, &monitor)?;
                let motion = animated(self.appearance.animation);
                if !shown {
                    self.opened = motion.then(begin);
                    self.glide = None;
                    self.morph = None;
                } else {
                    self.glide = from
                        .filter(|_| motion && self.start == page)
                        .map(|f| (begin(), f));
                    let moved = was != self.panel || at != self.origin;
                    // A new monitor scale changes what the DIP sizes mean, so that jump is not animated.
                    self.morph =
                        (motion && moved && scale == self.scale).then(|| (begin(), was, at));
                }
                self.show_frame(shown)
            })();
            SetThreadDpiAwarenessContext(awareness);
            result
        }
    }

    unsafe fn place(&mut self, caret: RECT, shown: bool, monitor: &MONITORINFO) -> Result<()> {
        if shown {
            // Moving the visible window to the caret first would flash it there before the glide.
            let (mut dpi, mut unused) = (96u32, 96u32);
            let screen = MonitorFromRect(&caret, MONITOR_DEFAULTTONEAREST);
            if GetDpiForMonitor(screen, MDT_EFFECTIVE_DPI, &mut dpi, &mut unused).is_ok() {
                self.scale = dpi as f32 / 96.0;
            }
        } else {
            SetWindowPos(
                self.window,
                None,
                caret.left,
                caret.bottom,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOZORDER,
            )?;
            self.scale = GetDpiForWindow(self.window) as f32 / 96.0;
        }
        let spacing = (6.0 * self.scale).round() as i32;
        let room =
            (monitor.rcWork.bottom - caret.bottom).max(caret.top - monitor.rcWork.top) - spacing;
        self.work_height = room as f32 / self.scale;
        let measured =
            self.measure((monitor.rcWork.right - monitor.rcWork.left) as f32 / self.scale)?;
        self.panel = (measured, self.height());
        let width = (measured * self.scale).ceil() as i32;
        let height = (self.panel.1 * self.scale).ceil() as i32;
        let mut x = caret.left.clamp(
            monitor.rcWork.left,
            (monitor.rcWork.right - width).max(monitor.rcWork.left),
        );
        let gap = (6.0 * self.scale).round() as i32;
        let mut y = caret.bottom + gap;
        self.above = y + height > monitor.rcWork.bottom;
        if self.above {
            y = caret.top - height - gap;
        }
        y = y.max(monitor.rcWork.top);
        if std::env::var_os("SHANJIE_VERIFY_UI").is_some() {
            x = -12000;
            y = -12000;
        }
        self.origin = (x, y);
        Ok(())
    }

    unsafe fn show_frame(&self, shown: bool) -> Result<()> {
        // Update the layered bitmap, position and size before revealing a hidden window so DWM never flashes a stale frame.
        self.display()?;
        if !shown {
            SetWindowPos(
                self.window,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOMOVE | SWP_NOSIZE,
            )?;
        }
        self.animate();
        Ok(())
    }
}

unsafe fn work_area(caret: RECT) -> Result<MONITORINFO> {
    let mut monitor = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    GetMonitorInfoW(
        MonitorFromRect(&caret, MONITOR_DEFAULTTONEAREST),
        &mut monitor,
    )
    .ok()?;
    if let Ok(width) = std::env::var("SHANJIE_VERIFY_WORK_WIDTH") {
        monitor.rcWork.right = monitor.rcWork.left + width.parse::<i32>().unwrap();
    }
    Ok(monitor)
}

#[cfg(test)]
mod owner_tests {
    use super::*;
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};

    #[test]
    fn child_owner_window_does_not_recreate_candidate_host() {
        // SAFETY: All HWNDs are created on this test thread and destroyed before returning.
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
            let make = |style, parent, x| {
                CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    w!("STATIC"),
                    w!(""),
                    style,
                    x,
                    0,
                    50,
                    50,
                    parent,
                    None,
                    None,
                    None,
                )
                .unwrap()
            };
            let top = make(WS_POPUP, None, 0);
            let child = make(WS_CHILD, Some(top), 0);
            let sibling = make(WS_CHILD, Some(top), 50);
            let other = make(WS_POPUP, None, 0);

            let host = Host::start(HWND::default(), Some(child)).unwrap();
            // Confirm Win32 promotes a child owner to its top-level ancestor.
            assert_eq!(GetWindow(host.window, GW_OWNER).unwrap(), top);
            assert_ne!(GetWindow(host.window, GW_OWNER).unwrap(), child);
            assert!(host.owner_matches(Some(child)));
            assert!(host.owner_matches(Some(sibling)));
            assert!(!host.owner_matches(Some(other)));
            drop(host);

            for w in [other, sibling, child, top] {
                let _ = DestroyWindow(w);
            }
            CoUninitialize();
        }
    }
}
