//! The panel's window: placement and mouse input.
use super::{
    frame::{animate, display, redraw, size, tick, TIMER},
    layout,
    model::Outcome,
    paint,
    pictures::READY,
    watch::{unwatch, watch, CLOSE},
    State,
};
use std::{rc::Rc, time::Instant};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        UI::{
            Controls::WM_MOUSELEAVE,
            HiDpi::*,
            Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT},
            WindowsAndMessaging::*,
        },
    },
};

const CLASS: PCWSTR = w!("Featherkey.SymbolPanel.v2");
/// Between the caret and the panel, in DIPs.
const CARET_GAP: f32 = 6.0;

/// Creates the window near `near` and shows it. The window keeps one reference to `state` until it is gone.
pub(super) unsafe fn create(state: Rc<State>, owner: Option<HWND>, near: RECT) -> Result<HWND> {
    let module = HINSTANCE(crate::tsf::module().0);
    let class = WNDCLASSW {
        lpfnWndProc: Some(procedure),
        hInstance: module,
        hCursor: LoadCursorW(None, IDC_ARROW)?,
        lpszClassName: CLASS,
        ..Default::default()
    };
    RegisterClassW(&class);
    let references = Rc::strong_count(&state);
    let raw = Rc::into_raw(state.clone());
    let awareness = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    let created = CreateWindowExW(
        WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
        CLASS,
        w!("輕羽注音符號與表情"),
        WS_POPUP,
        near.left,
        near.bottom,
        1,
        1,
        owner,
        None,
        Some(module),
        Some(raw.cast()),
    );
    let shown = created.and_then(|window| {
        let placed = place(&state, window, near).and_then(|()| display(&state, window));
        if let Err(error) = placed {
            let _ = DestroyWindow(window);
            return Err(error);
        }
        Ok(window)
    });
    SetThreadDpiAwarenessContext(awareness);
    if shown.is_err() && Rc::strong_count(&state) > references {
        // SAFETY: Creation failed before WM_NCCREATE, so WM_NCDESTROY did not release the window's reference.
        drop(Rc::from_raw(raw));
    }
    let window = shown?;
    watch(window);
    let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
    // The first frame takes the longest; the animation starts once it is on screen.
    if state.opened.get().is_some() {
        state.opened.set(Some(Instant::now()));
    }
    animate(&state, window);
    Ok(window)
}

/// Puts the panel below `near`, or above it when there is no room, inside the monitor's work area.
unsafe fn place(state: &State, window: HWND, near: RECT) -> Result<()> {
    let scale = GetDpiForWindow(window).max(96) as f32 / 96.0;
    state.scale.set(scale);
    let mut monitor = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    GetMonitorInfoW(
        MonitorFromRect(&near, MONITOR_DEFAULTTONEAREST),
        &mut monitor,
    )
    .ok()?;
    let work = monitor.rcWork;
    let pixels = |dips: f32| (dips * scale).round() as i32;
    let (width, height, gap) = (
        pixels(layout::WIDTH),
        pixels(layout::HEIGHT),
        pixels(CARET_GAP),
    );
    let mut left = near
        .left
        .clamp(work.left, (work.right - width).max(work.left));
    let below = near.bottom + gap;
    let mut top = if below + height <= work.bottom {
        below
    } else {
        (near.top - gap - height)
            .min(work.bottom - height)
            .max(work.top)
    };
    if std::env::var_os("SHANJIE_VERIFY_UI").is_some() {
        (left, top) = (-12000, -12000);
    }
    let (w, h) = size(scale);
    SetWindowPos(
        window,
        Some(HWND_TOPMOST),
        left - pixels(paint::SIDE_ROOM),
        top - pixels(paint::TOP_ROOM),
        w,
        h,
        SWP_NOACTIVATE,
    )
}

fn point(lp: LPARAM) -> (i32, i32) {
    (
        i32::from(lp.0 as u16 as i16),
        i32::from((lp.0 >> 16) as u16 as i16),
    )
}

/// A client pixel in the panel's DIPs.
fn dips(state: &State, (x, y): (i32, i32)) -> (f32, f32) {
    let scale = state.scale.get();
    (
        x as f32 / scale - paint::SIDE_ROOM,
        y as f32 / scale - paint::TOP_ROOM,
    )
}

fn hit(state: &State, at: (i32, i32)) -> Option<super::Hit> {
    let model = state.model.borrow();
    layout::hit(
        dips(state, at),
        model.page_count(),
        model.top,
        model.shown.len(),
    )
}

unsafe fn hover(state: &State, window: HWND, hit: Option<super::Hit>) {
    if state.hover.replace(hit) == hit {
        return;
    }
    // The mouse and the arrow keys move the same highlight.
    state.act(window, |model| {
        if let Some(super::Hit::Entry(index)) = hit {
            model.selected = index;
        }
        Outcome::Redraw
    });
}

unsafe fn mouse(state: &State, window: HWND, message: u32, lp: LPARAM) {
    match message {
        WM_MOUSEMOVE => {
            hover(state, window, hit(state, point(lp)));
            let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: window,
                dwHoverTime: 0,
            });
        }
        WM_MOUSELEAVE => {
            state.pressed.set(None);
            hover(state, window, None);
        }
        WM_LBUTTONDOWN => state.pressed.set(hit(state, point(lp))),
        _ => {
            let hit = hit(state, point(lp));
            if let Some(hit) = state.pressed.take().filter(|&pressed| hit == Some(pressed)) {
                state.act(window, |model| model.click(hit));
            }
        }
    }
}

unsafe fn wheel(state: &State, window: HWND, wp: WPARAM) {
    let delta = state.wheel.get() + i32::from((wp.0 >> 16) as u16 as i16);
    let notches = delta / WHEEL_DELTA as i32;
    state.wheel.set(delta % WHEEL_DELTA as i32);
    if notches != 0 && state.model.borrow_mut().scroll(-notches) {
        state.glide.set(None);
        redraw(state, window);
    }
}

unsafe extern "system" fn procedure(window: HWND, message: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if message == WM_NCCREATE {
        let raw = (*(lp.0 as *const CREATESTRUCTW)).lpCreateParams;
        SetWindowLongPtrW(window, GWLP_USERDATA, raw as _);
    }
    let raw = GetWindowLongPtrW(window, GWLP_USERDATA) as *const State;
    if raw.is_null() {
        return DefWindowProcW(window, message, wp, lp);
    }
    // SAFETY: GWLP_USERDATA holds one Rc reference from `create` until WM_NCDESTROY; keep it alive while this
    // message runs even if a callback destroys the window.
    Rc::increment_strong_count(raw);
    let state = Rc::from_raw(raw);
    match message {
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_NCHITTEST => {
            let (x, y) = point(lp);
            let mut client = POINT { x, y };
            let _ = ScreenToClient(window, &mut client);
            let (left, top) = dips(&state, (client.x, client.y));
            let grid = left >= 0.0 && (layout::GRID.1..layout::GRID.3).contains(&top);
            // The panel can be dragged by any empty part of it but the grid.
            let empty = !grid && hit(&state, (client.x, client.y)).is_none();
            return LRESULT(if empty { HTCAPTION } else { HTCLIENT } as isize);
        }
        WM_MOUSEMOVE | WM_MOUSELEAVE | WM_LBUTTONDOWN | WM_LBUTTONUP => {
            mouse(&state, window, message, lp);
            return LRESULT(0);
        }
        WM_MOUSEWHEEL => {
            wheel(&state, window, wp);
            return LRESULT(0);
        }
        WM_TIMER if wp.0 == TIMER => {
            tick(&state, window);
            return LRESULT(0);
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_DPICHANGED => {
            // SAFETY: Windows passes the suggested window rectangle, valid through this message.
            let suggested = *(lp.0 as *const RECT);
            state.scale.set((wp.0 as u16).max(96) as f32 / 96.0);
            let (w, h) = size(state.scale.get());
            let (x, y) = (suggested.left, suggested.top);
            let _ = SetWindowPos(window, None, x, y, w, h, SWP_NOACTIVATE | SWP_NOZORDER);
            redraw(&state, window);
            return LRESULT(0);
        }
        READY => {
            state.painter.pictures.collect();
            redraw(&state, window);
            return LRESULT(0);
        }
        CLOSE => {
            let _ = DestroyWindow(window);
            return LRESULT(0);
        }
        WM_DESTROY => {
            unwatch(window);
            state.painter.pictures.stop();
            state.save();
        }
        WM_NCDESTROY => {
            SetWindowLongPtrW(window, GWLP_USERDATA, 0);
            // SAFETY: Releases the reference `create` handed to the window.
            drop(Rc::from_raw(raw));
        }
        _ => {}
    }
    DefWindowProcW(window, message, wp, lp)
}
