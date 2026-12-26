//! Win32 window creation and message dispatch for the add-word popup.
use super::{
    paint::{Hit, Painter},
    Content, Control, Panel, Popup, WindowState, ACTION, CLOSE, KEY, LAYOUT, NEXT_ID, THEME,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::atomic::Ordering,
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};

pub(super) unsafe fn open_with(
    owner: HWND,
    source: Option<HWND>,
    anchor: RECT,
    content: Content,
    notify: HWND,
    headless: bool,
) -> Result<Box<Popup>> {
    let palette = crate::candidate::Palette::with(content.theme, content.appearance)?;
    let painter = Painter::new(palette)?;
    let control = Rc::new(Control {
        window: Cell::new(HWND::default()),
        closing: Cell::new(false),
        window_reference: Cell::new(true),
        id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
        notify,
        anchor: Cell::new(anchor),
        appearance: Cell::new(content.appearance),
    });
    let panel = Panel::new(
        control.clone(),
        source.unwrap_or(owner),
        source.is_some(),
        content,
        painter,
        headless,
    );
    let state = Rc::new(WindowState {
        panel: RefCell::new(panel),
        control: control.clone(),
        _count: crate::tsf::Count::new(),
    });
    let module = HINSTANCE(crate::tsf::module().0);
    let class = WNDCLASSW {
        lpfnWndProc: Some(procedure),
        hInstance: module,
        hCursor: LoadCursorW(None, IDC_ARROW)?,
        lpszClassName: w!("Shanjie.AddWord.Popup.v1"),
        ..Default::default()
    };
    RegisterClassW(&class);
    let raw = Rc::into_raw(state.clone());
    let mut ex = WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW;
    if source.is_some() {
        ex |= WS_EX_TOPMOST;
    }
    let created = CreateWindowExW(
        ex,
        class.lpszClassName,
        w!("輕羽注音：新增詞條"),
        WS_POPUP,
        if headless { -12000 } else { anchor.left },
        anchor.bottom,
        1,
        1,
        Some(owner),
        None,
        Some(module),
        Some(raw.cast()),
    );
    let hwnd = match created {
        Ok(w) => w,
        Err(e) => {
            if control.window_reference.replace(false) {
                drop(Rc::from_raw(raw));
            }
            return Err(e);
        }
    };
    let handle = Box::new(Popup { control });
    {
        let mut p = state.panel.borrow_mut();
        p.relayout()?;
        p.inspect(true);
    }
    if !handle.control.closing.get() {
        SetPropW(
            hwnd,
            w!("Shanjie.AddWord.Active.v1"),
            Some(HANDLE(1usize as _)),
        )?;
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        SetTimer(Some(hwnd), 1, 100, None);
    }
    Ok(handle)
}

unsafe fn handle_mouse(state: &WindowState, hwnd: HWND, message: u32, lp: LPARAM) {
    match message {
        WM_MOUSEMOVE => {
            if let Ok(mut panel) = state.panel.try_borrow_mut() {
                let hit = panel.hit_at(lp);
                if panel.hover != hit {
                    panel.hover = hit;
                    let _ = panel.redraw();
                }
            }
        }
        WM_LBUTTONDOWN => {
            if let Ok(mut panel) = state.panel.try_borrow_mut() {
                panel.pressed = panel.hit_at(lp);
                let _ = panel.redraw();
            }
        }
        WM_LBUTTONUP => {
            let action = state.panel.try_borrow_mut().ok().and_then(|mut panel| {
                let hit = panel.hit_at(lp);
                let pressed = panel.pressed.take();
                let _ = panel.redraw();
                pressed.filter(|&p| Some(p) == hit)
            });
            match action {
                Some(Hit::Cancel) => state.control.close(),
                Some(Hit::Add) => {
                    let _ = PostMessageW(Some(hwnd), ACTION, WPARAM(0), LPARAM(0));
                }
                None => {}
            }
        }
        _ => {}
    }
}

unsafe fn handle_standalone_key(state: &WindowState, hwnd: HWND, wp: WPARAM, lp: LPARAM) -> bool {
    let held = |vk: VIRTUAL_KEY| GetKeyState(vk.0 as i32) as u16 & 0x8000 != 0;
    if !Panel::accepts(
        wp.0,
        held(VK_CONTROL),
        held(VK_MENU),
        held(VK_LWIN) || held(VK_RWIN),
    ) {
        return false;
    }
    if wp.0 == 27 {
        state.control.close();
    } else {
        let mut key = shanjie_core::ffi::ShanjieKey {
            kind: 0,
            ch: 0,
            modifiers: 0,
        };
        let ch = if crate::bridge::sj_translate(wp.0, lp.0, &mut key) {
            char::from_u32(key.ch)
        } else {
            None
        };
        let _ = PostMessageW(
            Some(hwnd),
            KEY,
            WPARAM(wp.0 | ((held(VK_CONTROL) as usize) << 16)),
            LPARAM(ch.map_or(0, |c| c as isize + 1)),
        );
    }
    true
}

unsafe fn close_window(state: &WindowState, hwnd: HWND) {
    let restore = {
        let panel = state.panel.borrow();
        (panel.standalone && GetForegroundWindow() == hwnd).then_some(panel.owner)
    };
    let _ = KillTimer(Some(hwnd), 1);
    let _ = ShowWindow(hwnd, SW_HIDE);
    if IsWindow(Some(hwnd)).as_bool() {
        let _ = DestroyWindow(hwnd);
    }
    if let Some(owner) = restore.filter(|&o| IsWindow(Some(o)).as_bool()) {
        let _ = SetForegroundWindow(owner);
    }
}

unsafe fn dispatch_panel(state: &WindowState, hwnd: HWND, message: u32, wp: WPARAM, lp: LPARAM) {
    if state.control.closing.get() {
        return;
    }
    if let Ok(mut panel) = state.panel.try_borrow_mut() {
        match message {
            KEY => panel.key(
                wp.0 & 0xffff,
                if lp.0 == 0 {
                    None
                } else {
                    char::from_u32((lp.0 - 1) as u32)
                },
                wp.0 & (1 << 16) != 0,
            ),
            ACTION => panel.save(),
            THEME => {
                let _ = panel.set_theme(wp.0 as u32);
            }
            LAYOUT => {
                let _ = panel.relayout();
            }
            WM_TIMER => panel.poll(),
            _ => {
                let _ = panel.refresh_colors();
            }
        }
    } else if message != WM_TIMER {
        let _ = PostMessageW(Some(hwnd), message, wp, lp);
    }
}

unsafe extern "system" fn procedure(hwnd: HWND, message: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if message == WM_NCCREATE {
        let raw = (*(lp.0 as *const CREATESTRUCTW)).lpCreateParams as *const WindowState;
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, raw as _);
        let state = &*raw;
        state.control.window.set(hwnd);
        state.panel.borrow_mut().window = hwnd;
    }
    let raw = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const WindowState;
    if raw.is_null() {
        return DefWindowProcW(hwnd, message, wp, lp);
    }
    Rc::increment_strong_count(raw);
    let state = Rc::from_raw(raw);
    const FIXTURE_QUERY: u32 = WM_APP + 206;
    match message {
        FIXTURE_QUERY => {
            return LRESULT(
                state
                    .panel
                    .try_borrow()
                    .map_or(0, |panel| panel.fixture_value(wp.0, lp.0 as usize)),
            );
        }
        WM_NCDESTROY => {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            state.control.window.set(HWND::default());
            state.control.closing.set(true);
            if state.control.window_reference.replace(false) {
                drop(Rc::from_raw(raw));
            }
        }
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_CHAR if state.panel.borrow().standalone => return LRESULT(0),
        WM_KEYDOWN
            if state.panel.borrow().standalone && handle_standalone_key(&state, hwnd, wp, lp) =>
        {
            return LRESULT(0);
        }
        WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP => {
            handle_mouse(&state, hwnd, message, lp);
            return LRESULT(0);
        }
        CLOSE => {
            close_window(&state, hwnd);
            return LRESULT(0);
        }
        WM_DPICHANGED => {
            let _ = PostMessageW(Some(hwnd), LAYOUT, WPARAM(0), LPARAM(0));
            return LRESULT(0);
        }
        WM_CLOSE => {
            state.control.close();
            return LRESULT(0);
        }
        KEY | ACTION | THEME | LAYOUT | WM_TIMER | WM_SETTINGCHANGE | WM_THEMECHANGED
        | WM_SYSCOLORCHANGE => {
            dispatch_panel(&state, hwnd, message, wp, lp);
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, message, wp, lp)
}
