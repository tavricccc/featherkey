use super::*;
use paint::{PANEL_WIDTH, SIDE_ROOM, TOP_ROOM};
use std::time::{Duration, Instant};
use windows::Win32::UI::HiDpi::*;

unsafe fn dummy_window(title: PCWSTR, style: WINDOW_STYLE, w: i32, h: i32) -> HWND {
    let module = HINSTANCE(crate::tsf::module().0);
    CreateWindowExW(
        WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
        w!("STATIC"),
        title,
        style,
        -12000,
        -12000,
        w,
        h,
        None,
        None,
        Some(module),
        None,
    )
    .unwrap()
}

unsafe fn drain_until_gone(hwnd: HWND) {
    let until = Instant::now() + Duration::from_secs(1);
    while IsWindow(Some(hwnd)).as_bool() && Instant::now() < until {
        let mut m = MSG::default();
        while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn helper_uses_own_dpi_above_sources_with_different_awareness() {
    // SAFETY: Isolated headless Win32 windows on this test thread; restored before exit.
    unsafe {
        let original = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        struct Restore(DPI_AWARENESS_CONTEXT);
        impl Drop for Restore {
            fn drop(&mut self) {
                // SAFETY: Restores the thread's original DPI awareness context.
                unsafe {
                    SetThreadDpiAwarenessContext(self.0);
                }
            }
        }
        let _restore = Restore(original);
        let helper = dummy_window(w!(""), WS_POPUP, 1, 1);
        for context in [
            DPI_AWARENESS_CONTEXT_UNAWARE,
            DPI_AWARENESS_CONTEXT_SYSTEM_AWARE,
            DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        ] {
            assert_helper_dpi_case(helper, context);
        }
        let _ = DestroyWindow(helper);
    }
}

unsafe fn assert_helper_dpi_case(helper: HWND, context: DPI_AWARENESS_CONTEXT) {
    SetThreadDpiAwarenessContext(context);
    let source = dummy_window(w!(""), WS_POPUP | WS_VISIBLE, 100, 100);
    SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    let foreground = GetForegroundWindow();
    let p = window::open_with(
        helper,
        Some(source),
        RECT {
            left: 0,
            top: 0,
            right: 100,
            bottom: 30,
        },
        Content {
            word: "你好".into(),
            data: PathBuf::from("missing-fixture"),
            theme: 0,
            appearance: Default::default(),
        },
        HWND::default(),
        true,
    )
    .unwrap();
    let hwnd = p.window();
    let scale = GetDpiForWindow(hwnd).max(96) as f32 / 96.0;
    let expected_w = (PANEL_WIDTH * scale).ceil() as i32 + 2 * (SIDE_ROOM * scale).round() as i32;
    let mut rect = RECT::default();
    GetWindowRect(hwnd, &mut rect).unwrap();
    assert_eq!(rect.right - rect.left, expected_w);
    assert!(rect.bottom - rect.top > 0);
    let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
    assert!(ex & WS_EX_TOPMOST.0 != 0 && ex & WS_EX_LAYERED.0 != 0);
    assert_eq!(GetWindow(hwnd, GW_OWNER).unwrap(), helper);
    assert_eq!(GetForegroundWindow(), foreground);
    SetWindowPos(
        source,
        Some(HWND_TOPMOST),
        0,
        0,
        0,
        0,
        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
    )
    .unwrap();
    SendMessageW(hwnd, WM_TIMER, Some(WPARAM(1)), Some(LPARAM(0)));
    let mut cursor = GetTopWindow(None).unwrap();
    for _ in 0..512 {
        assert_ne!(
            cursor, source,
            "source raising itself must not cover the panel"
        );
        if cursor == hwnd {
            break;
        }
        cursor = GetWindow(cursor, GW_HWNDNEXT).unwrap();
    }
    p.key(27, None, false);
    drain_until_gone(hwnd);
    assert!(!IsWindow(Some(hwnd)).as_bool() && IsWindow(Some(source)).as_bool());
    let _ = DestroyWindow(source);
}

#[test]
fn standalone_cancel_escape_and_reopen_keep_source_alive() {
    // SAFETY: Isolated headless Win32 windows on this test thread; destroyed before exit.
    unsafe {
        let helper = dummy_window(w!("owned helper"), WS_POPUP, 300, 100);
        let source = dummy_window(w!("回家"), WS_POPUP, 300, 100);
        for (i, theme) in [1, 2, 0, 1, 2, 0].into_iter().enumerate() {
            let p = window::open_with(
                helper,
                Some(source),
                RECT {
                    left: 0,
                    top: 0,
                    right: 100,
                    bottom: 30,
                },
                Content {
                    word: "回家".into(),
                    data: PathBuf::from("owned-missing-test-data"),
                    theme,
                    appearance: Default::default(),
                },
                HWND::default(),
                true,
            )
            .unwrap();
            let hwnd = p.control.window.get();
            assert!(p.active());
            if i % 2 == 0 {
                let raw = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const WindowState;
                let (cx, cy) = {
                    let panel = (*raw).panel.borrow();
                    let c = panel.painter.layout.cancel;
                    let (ox, oy) = (
                        (SIDE_ROOM * panel.scale).round(),
                        (TOP_ROOM * panel.scale).round(),
                    );
                    (
                        (ox + (c.0 + c.2) * 0.5 * panel.scale) as i16,
                        (oy + (c.1 + c.3) * 0.5 * panel.scale) as i16,
                    )
                };
                let lp = LPARAM(((cy as u16 as isize) << 16) | (cx as u16 as isize));
                SendMessageW(hwnd, WM_LBUTTONDOWN, Some(WPARAM(0)), Some(lp));
                SendMessageW(hwnd, WM_LBUTTONUP, Some(WPARAM(0)), Some(lp));
            } else {
                p.key(27, None, false);
            }
            drain_until_gone(hwnd);
            assert!(!IsWindow(Some(hwnd)).as_bool() && IsWindow(Some(source)).as_bool());
            let mut text = [0u16; 8];
            let n = GetWindowTextW(source, &mut text);
            assert_eq!(String::from_utf16_lossy(&text[..n as usize]), "回家");
        }
        let _ = DestroyWindow(source);
        let _ = DestroyWindow(helper);
    }
}
