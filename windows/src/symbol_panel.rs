//! Nonactivating symbol panel: pick a page on the left and click symbols to type them into the focused app.
//! The app keeps focus, so the panel never takes keys; it closes when another process comes to the foreground.
mod layout;
mod paint;
#[cfg(test)]
mod tests;

use layout::Hit;
use shanjie_shell::symbols::{self, CATEGORIES};
use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::Rc,
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::Threading::GetCurrentProcessId,
        UI::{
            Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK},
            Controls::WM_MOUSELEAVE,
            HiDpi::*,
            Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT},
            WindowsAndMessaging::*,
        },
    },
};

const CLOSE: u32 = WM_APP + 1;

thread_local! {
    /// The panel open on this thread, for the foreground hook, which carries no context.
    static OPEN: Cell<HWND> = const { Cell::new(HWND(std::ptr::null_mut())) };
}

struct State {
    page: Cell<usize>,
    hover: Cell<Option<Hit>>,
    pressed: Cell<Option<Hit>>,
    recent: RefCell<Vec<char>>,
    /// The recent page as it was when shown, so it does not reorder under continuous clicks.
    shown_recent: RefCell<Vec<char>>,
    changed: Cell<bool>,
    recent_file: Option<PathBuf>,
    colors: paint::Colors,
    fonts: RefCell<Option<paint::Fonts>>,
    hook: Cell<HWINEVENTHOOK>,
    pick: Box<dyn Fn(char)>,
    _count: crate::tsf::Count,
}

impl State {
    fn symbols(&self) -> Vec<char> {
        match self.page.get() {
            0 => self.shown_recent.borrow().clone(),
            page => CATEGORIES[page - 1].symbols.chars().collect(),
        }
    }

    fn show_page(&self, page: usize) {
        if page == 0 {
            *self.shown_recent.borrow_mut() = self.recent.borrow().clone();
        }
        self.page.set(page);
    }

    fn act(&self, window: HWND, hit: Hit) {
        match hit {
            // SAFETY: Posting to this thread's own panel window.
            Hit::Close => unsafe {
                let _ = PostMessageW(Some(window), CLOSE, WPARAM(0), LPARAM(0));
            },
            Hit::Page(page) => self.show_page(page),
            Hit::Symbol(index) => {
                let Some(&symbol) = self.symbols().get(index) else {
                    return;
                };
                symbols::remember(&mut self.recent.borrow_mut(), symbol);
                self.changed.set(true);
                (self.pick)(symbol);
            }
        }
    }

    fn save(&self) {
        let Some(file) = self.recent_file.as_ref().filter(|_| self.changed.get()) else {
            return;
        };
        if let Err(error) = std::fs::write(file, symbols::format_recent(&self.recent.borrow())) {
            crate::runtime_log::io("symbols.save", &error);
        }
    }
}

fn load_recent(file: Option<&PathBuf>) -> Vec<char> {
    match file.map(std::fs::read_to_string) {
        Some(Ok(text)) => symbols::parse_recent(&text),
        Some(Err(error)) if error.kind() != std::io::ErrorKind::NotFound => {
            crate::runtime_log::io("symbols.load", &error);
            Vec::new()
        }
        _ => Vec::new(),
    }
}

pub(crate) struct SymbolPanel {
    window: HWND,
}

impl SymbolPanel {
    /// Opens the panel near `near` (screen pixels). `pick` runs on this thread for each clicked symbol.
    ///
    /// # Safety
    /// Call on a thread with a message loop; the panel lives on that thread.
    pub(crate) unsafe fn open(
        owner: Option<HWND>,
        near: POINT,
        palette: &crate::candidate::Palette,
        recent_file: Option<PathBuf>,
        pick: Box<dyn Fn(char)>,
    ) -> Result<Self> {
        let recent = load_recent(recent_file.as_ref());
        let state = Rc::new(State {
            page: Cell::new(if recent.is_empty() { 1 } else { 0 }),
            hover: Cell::new(None),
            pressed: Cell::new(None),
            shown_recent: RefCell::new(recent.clone()),
            recent: RefCell::new(recent),
            changed: Cell::new(false),
            recent_file,
            colors: paint::Colors::from(palette),
            fonts: RefCell::new(None),
            hook: Cell::new(HWINEVENTHOOK::default()),
            pick,
            _count: crate::tsf::Count::new(),
        });
        let module = HINSTANCE(crate::tsf::module().0);
        let class = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: module,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: w!("Featherkey.SymbolPanel.v1"),
            ..Default::default()
        };
        RegisterClassW(&class);
        let raw = Rc::into_raw(state);
        let awareness = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let created = CreateWindowExW(
            WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            class.lpszClassName,
            w!("輕羽注音符號"),
            WS_POPUP,
            near.x,
            near.y,
            1,
            1,
            owner,
            None,
            Some(module),
            Some(raw.cast()),
        );
        SetThreadDpiAwarenessContext(awareness);
        let window = match created {
            Ok(window) => window,
            Err(error) => {
                // SAFETY: Creation failed before WM_NCCREATE took the reference.
                drop(Rc::from_raw(raw));
                return Err(error);
            }
        };
        let panel = Self { window };
        let round = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            window,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&round as *const DWM_WINDOW_CORNER_PREFERENCE).cast(),
            4,
        );
        let border = (*raw).colors.border;
        let _ = DwmSetWindowAttribute(
            window,
            DWMWA_BORDER_COLOR,
            (&border as *const COLORREF).cast(),
            4,
        );
        place(window, near)?;
        (*raw).hook.set(SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            None,
            Some(foreground),
            0,
            0,
            WINEVENT_OUTOFCONTEXT,
        ));
        OPEN.with(|open| open.set(window));
        let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
        Ok(panel)
    }

    pub(crate) fn alive(&self) -> bool {
        // SAFETY: Read-only window validity query.
        unsafe { IsWindow(Some(self.window)).as_bool() }
    }

    pub(crate) fn raise(&self) {
        // SAFETY: Reorders this thread's own panel without activating it.
        unsafe {
            let _ = SetWindowPos(
                self.window,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
    }
}

impl Drop for SymbolPanel {
    fn drop(&mut self) {
        if self.alive() {
            // SAFETY: The panel window belongs to this thread.
            unsafe {
                let _ = DestroyWindow(self.window);
            }
        }
    }
}

/// Sizes the panel for its monitor's DPI and keeps it above `near` inside the work area.
unsafe fn place(window: HWND, near: POINT) -> Result<()> {
    let scale = GetDpiForWindow(window).max(96) as f32 / 96.0;
    let (width, height) = (
        paint::px(layout::WIDTH, scale),
        paint::px(layout::HEIGHT, scale),
    );
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    GetMonitorInfoW(MonitorFromPoint(near, MONITOR_DEFAULTTONEAREST), &mut info).ok()?;
    let work = info.rcWork;
    let x = (near.x - width / 2).clamp(work.left, (work.right - width).max(work.left));
    let above = near.y - height - paint::px(8, scale);
    let y = if above >= work.top {
        above
    } else {
        (near.y + paint::px(8, scale))
            .min(work.bottom - height)
            .max(work.top)
    };
    SetWindowPos(
        window,
        Some(HWND_TOPMOST),
        x,
        y,
        width,
        height,
        SWP_NOACTIVATE,
    )
}

unsafe extern "system" fn foreground(
    _: HWINEVENTHOOK,
    _: u32,
    window: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    let panel = OPEN.with(Cell::get);
    if panel.is_invalid() || window.is_invalid() {
        return;
    }
    let mut process = 0;
    GetWindowThreadProcessId(window, Some(&mut process));
    if process != GetCurrentProcessId() {
        let _ = PostMessageW(Some(panel), CLOSE, WPARAM(0), LPARAM(0));
    }
}

fn point(lp: LPARAM) -> (i32, i32) {
    (
        i32::from(lp.0 as u16 as i16),
        i32::from((lp.0 >> 16) as u16 as i16),
    )
}

unsafe fn logical_hit(state: &State, window: HWND, x: i32, y: i32) -> Option<Hit> {
    let scale = GetDpiForWindow(window).max(96) as f32 / 96.0;
    layout::hit(
        (x as f32 / scale) as i32,
        (y as f32 / scale) as i32,
        state.symbols().len(),
    )
}

unsafe fn hover(state: &State, window: HWND, hit: Option<Hit>) {
    if state.hover.replace(hit) != hit {
        let _ = InvalidateRect(Some(window), None, false);
    }
}

unsafe fn mouse(state: &State, window: HWND, message: u32, lp: LPARAM) {
    let (x, y) = point(lp);
    match message {
        WM_MOUSEMOVE => {
            hover(state, window, logical_hit(state, window, x, y));
            let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: window,
                dwHoverTime: 0,
            });
        }
        WM_MOUSELEAVE => hover(state, window, None),
        WM_LBUTTONDOWN => state.pressed.set(logical_hit(state, window, x, y)),
        _ => {
            let hit = logical_hit(state, window, x, y);
            if let Some(hit) = state.pressed.take().filter(|&pressed| hit == Some(pressed)) {
                state.act(window, hit);
                let _ = InvalidateRect(Some(window), None, false);
            }
        }
    }
}

unsafe extern "system" fn procedure(window: HWND, message: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if message == WM_NCCREATE {
        let raw = (*(lp.0 as *const CREATESTRUCTW)).lpCreateParams;
        SetWindowLongPtrW(window, GWLP_USERDATA, raw as isize);
    }
    let raw = GetWindowLongPtrW(window, GWLP_USERDATA) as *const State;
    if raw.is_null() {
        return DefWindowProcW(window, message, wp, lp);
    }
    // SAFETY: GWLP_USERDATA holds one Rc reference from `open` until WM_NCDESTROY; keep it alive
    // while this message runs even if a callback destroys the window.
    Rc::increment_strong_count(raw);
    let state = Rc::from_raw(raw);
    match message {
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_NCHITTEST => {
            let (x, y) = point(lp);
            let mut client = POINT { x, y };
            let _ = ScreenToClient(window, &mut client);
            let scale = GetDpiForWindow(window).max(96) as f32 / 96.0;
            let drags = layout::drags(
                (client.x as f32 / scale) as i32,
                (client.y as f32 / scale) as i32,
            );
            return LRESULT(if drags { HTCAPTION } else { HTCLIENT } as isize);
        }
        WM_MOUSEMOVE | WM_MOUSELEAVE | WM_LBUTTONDOWN | WM_LBUTTONUP => {
            mouse(&state, window, message, lp);
            return LRESULT(0);
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_PAINT => {
            paint::paint(&state, window);
            return LRESULT(0);
        }
        WM_DPICHANGED => {
            let suggested = &*(lp.0 as *const RECT);
            let center = POINT {
                x: (suggested.left + suggested.right) / 2,
                y: suggested.bottom,
            };
            let _ = place(window, center);
            return LRESULT(0);
        }
        CLOSE => {
            let _ = DestroyWindow(window);
            return LRESULT(0);
        }
        WM_DESTROY => {
            let hook = state.hook.replace(HWINEVENTHOOK::default());
            if !hook.is_invalid() {
                let _ = UnhookWinEvent(hook);
            }
            OPEN.with(|open| {
                if open.get() == window {
                    open.set(HWND::default());
                }
            });
            state.save();
        }
        WM_NCDESTROY => {
            SetWindowLongPtrW(window, GWLP_USERDATA, 0);
            // SAFETY: Releases the reference `open` handed to the window.
            drop(Rc::from_raw(raw));
        }
        _ => {}
    }
    DefWindowProcW(window, message, wp, lp)
}
