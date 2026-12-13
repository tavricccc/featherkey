use super::*;

impl Drop for Host {
    fn drop(&mut self) {
        // SAFETY: The Host owns this window and class and is being dropped on its UI thread.
        unsafe {
            let _ = DestroyWindow(self.window);
            let _ = UnregisterClassW(
                w!("ShanjieRustCandidates"),
                Some(HINSTANCE(crate::tsf::module().0)),
            );
        }
    }
}
pub(super) unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    wp: WPARAM,
    lp: LPARAM,
) -> LRESULT {
    let mut ptr = GetWindowLongPtrW(window, GWLP_USERDATA) as *mut Host;
    if message == WM_NCCREATE {
        ptr = (*(lp.0 as *const CREATESTRUCTW)).lpCreateParams.cast();
        SetWindowLongPtrW(window, GWLP_USERDATA, ptr as _);
    }
    if message == WM_MOUSEACTIVATE {
        return LRESULT(MA_NOACTIVATE as isize);
    }
    if message == WM_ERASEBKGND {
        return LRESULT(1);
    }
    if message == WM_PAINT {
        let mut ps = PAINTSTRUCT::default();
        BeginPaint(window, &mut ps);
        let _ = EndPaint(window, &ps);
        return LRESULT(0);
    }
    if !ptr.is_null() {
        if message == WM_PRINTCLIENT {
            print_client(&*ptr, window, wp);
            return LRESULT(0);
        }
        if message == WM_SETCURSOR && lp.0 as u16 == HTCLIENT as u16 {
            let host = &*ptr;
            let mut point = POINT::default();
            if !host.root_hits.is_empty()
                && GetCursorPos(&mut point).is_ok()
                && ScreenToClient(window, &mut point).as_bool()
                && host.root_at(point.x, point.y).is_some()
            {
                SetCursor(LoadCursorW(None, IDC_HAND).ok());
                return LRESULT(1);
            }
        }
        if matches!(message, WM_LBUTTONDOWN | WM_LBUTTONUP) {
            return mouse_button(&mut *ptr, window, message, lp);
        }
        if matches!(message, WM_MOUSELEAVE | WM_CANCELMODE | WM_CAPTURECHANGED) {
            let host = &mut *ptr;
            host.pressed = None;
            host.wheel_delta = 0;
        }
        if message == WM_MOUSEWHEEL {
            wheel(&mut *ptr, wp);
            return LRESULT(0);
        }
        if message == WM_TIMER && wp.0 == TIMER {
            let host = &mut *ptr;
            if !host.moving() {
                host.opened = None;
                host.glide = None;
                host.morph = None;
                let _ = KillTimer(Some(window), TIMER);
            }
            let _ = host.display();
            return LRESULT(0);
        }
        if [
            WM_SETTINGCHANGE,
            WM_SYSCOLORCHANGE,
            WM_THEMECHANGED,
            WM_DWMCOLORIZATIONCOLORCHANGED,
        ]
        .contains(&message)
        {
            refresh_theme(&mut *ptr, window);
            return LRESULT(0);
        }
    }
    DefWindowProcW(window, message, wp, lp)
}

unsafe fn print_client(host: &Host, window: HWND, wp: WPARAM) {
    let mut rect = RECT::default();
    let _ = GetClientRect(window, &mut rect);
    if let Ok(mut buffer) = Buffer::new(rect.right, rect.bottom) {
        if host
            .paint(&mut buffer, rect.right, rect.bottom, host.view().0)
            .is_ok()
        {
            let _ = BitBlt(
                HDC(wp.0 as _),
                0,
                0,
                rect.right,
                rect.bottom,
                Some(buffer.dc),
                0,
                0,
                SRCCOPY,
            );
        }
    }
}

unsafe fn mouse_button(host: &mut Host, window: HWND, message: u32, lp: LPARAM) -> LRESULT {
    if !host.shown() || host.state.reading_hint {
        host.pressed = None;
        return LRESULT(0);
    }
    let px = i32::from(lp.0 as u16 as i16);
    let py = i32::from((lp.0 >> 16) as u16 as i16);
    let hit = host.root_at(px, py).map(Pressed::Root).or_else(|| {
        if host.state.prediction_pending {
            return None;
        }
        let x = px as f32 / host.scale - SIDE;
        let y = py as f32 / host.scale - TOP;
        (host.start..host.end)
            .find(|&i| {
                if !host.visible_index(i) {
                    return false;
                }
                let (left, top, width) = host.slot(i);
                x >= left && x < left + width && y >= top && y < top + host.row
            })
            .map(Pressed::Candidate)
    });
    if message == WM_LBUTTONDOWN {
        host.pressed = hit;
        if hit.is_some() {
            let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: window,
                dwHoverTime: 0,
            });
        }
    } else if let Some(pressed) = host.pressed.take().filter(|&pressed| hit == Some(pressed)) {
        let (action, index) = match pressed {
            Pressed::Candidate(index) => (PICK_MESSAGE, index),
            Pressed::Root(index) => (PICK_ROOT_MESSAGE, index),
        };
        let _ = PostMessageW(
            Some(host.callback),
            action,
            WPARAM(index),
            LPARAM(host.sequence as isize),
        );
    }

    LRESULT(0)
}

unsafe fn wheel(host: &mut Host, wp: WPARAM) {
    if host.shown() && host.can_scroll() {
        // A wheel notch may arrive in small increments.
        host.wheel_delta += i32::from((wp.0 >> 16) as u16 as i16);
        if host.wheel_delta.unsigned_abs() >= WHEEL_DELTA {
            let forward = host.wheel_delta < 0;
            host.wheel_delta = 0;
            let _ = PostMessageW(
                Some(host.callback),
                SCROLL_MESSAGE,
                WPARAM(usize::from(forward)),
                LPARAM(host.sequence as isize),
            );
        }
    }
}

unsafe fn refresh_theme(host: &mut Host, window: HWND) {
    if !animated(host.appearance.animation) {
        host.opened = None;
        host.glide = None;
        host.morph = None;
        let _ = KillTimer(Some(window), TIMER);
    }
    if let Ok(p) = Palette::with(host.theme, host.appearance) {
        host.palette = p;
        host.palette_for = (host.theme, host.appearance);
    }
    host.rest.get_mut().current = false;
    if host.shown() {
        let _ = host.display();
    }
}
