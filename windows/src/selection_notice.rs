//! Brief owned, nonactivating feedback rendered with the candidate window's rounded chrome.
use crate::candidate::{
    buffer::Buffer,
    raster::{Backdrop, Canvas, Chrome, Pen, Rect, Shape, Text},
    Palette,
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::{DirectWrite::*, Gdi::*},
        UI::{HiDpi::GetDpiForWindow, WindowsAndMessaging::*},
    },
};

const MESSAGE: &str = "此欄位無法取得反白內容，請重新反白後再試。";
const PAD_X: f32 = 16.0;
const PAD_Y: f32 = 11.0;
const RADIUS: f32 = 12.0;
const SIDE_ROOM: f32 = 14.0;
const TOP_ROOM: f32 = 10.0;
const BOTTOM_ROOM: f32 = 18.0;
const MAX_TEXT_W: f32 = 360.0;

pub(crate) struct Notice(HWND);

impl Drop for Notice {
    fn drop(&mut self) {
        // SAFETY: The notice window belongs to this thread.
        unsafe {
            let _ = DestroyWindow(self.0);
        }
    }
}

impl Notice {
    /// Opens a brief notice anchored to `owner`.
    ///
    /// # Safety
    /// Call on a thread with a message loop; `owner` must be a valid window handle.
    pub(crate) unsafe fn open(owner: HWND, theme: u32) -> Result<Self> {
        Self::open_at(owner, owner, theme)
    }

    /// Opens a brief notice owned by `owner` and positioned near `source`.
    ///
    /// # Safety
    /// Call on a thread with a message loop; `owner` and `source` must be valid window handles.
    pub(crate) unsafe fn open_at(owner: HWND, source: HWND, theme: u32) -> Result<Self> {
        let class = w!("Shanjie.Selection.Notice.v1");
        let module = HINSTANCE(crate::tsf::module().0);
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: module,
            lpszClassName: class,
            ..Default::default()
        });
        let mut rect = RECT::default();
        GetWindowRect(source, &mut rect)?;
        let headless = std::env::var_os("SHANJIE_HEADLESS").is_some();
        let ex = WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST;
        let window = CreateWindowExW(
            ex,
            class,
            w!("輕羽注音提示"),
            WS_POPUP,
            if headless { -12000 } else { rect.left },
            rect.top + 40,
            1,
            1,
            Some(owner),
            None,
            Some(module),
            None,
        )?;
        SetPropW(window, w!("Shanjie.Notice.Source"), Some(HANDLE(source.0)))?;
        let scale = GetDpiForWindow(window).max(96) as f32 / 96.0;
        let (w, h) = render(window, theme, scale)?;
        let mut monitor = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        GetMonitorInfoW(
            MonitorFromWindow(source, MONITOR_DEFAULTTONEAREST),
            &mut monitor,
        )
        .ok()?;
        let side = (SIDE_ROOM * scale).round() as i32;
        let top = (TOP_ROOM * scale).round() as i32;
        let work = monitor.rcWork;
        let x = if headless {
            -12000
        } else {
            (rect.left - side).clamp(work.left - side, (work.right - w + side).max(work.left))
        };
        let y = (rect.top + 40 - top).clamp(work.top - top, (work.bottom - h + top).max(work.top));
        SetWindowPos(
            window,
            Some(HWND_TOPMOST),
            x,
            y,
            w,
            h,
            SWP_NOACTIVATE | SWP_NOSIZE,
        )?;
        SetTimer(Some(window), 1, 4000, None);
        SetTimer(Some(window), 2, 100, None);
        let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
        Ok(Self(window))
    }
}

unsafe fn render(window: HWND, theme: u32, scale: f32) -> Result<(i32, i32)> {
    let palette = Palette::new(theme)?;
    let factory: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
    let family = HSTRING::from_wide(&crate::font::family()[..crate::font::family().len() - 1]);
    let format = factory.CreateTextFormat(
        &family,
        None,
        DWRITE_FONT_WEIGHT_NORMAL,
        DWRITE_FONT_STYLE_NORMAL,
        DWRITE_FONT_STRETCH_NORMAL,
        13.5,
        w!("zh-TW"),
    )?;
    format.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP)?;
    let wide = HSTRING::from(MESSAGE);
    let layout = factory.CreateTextLayout(&wide, &format, MAX_TEXT_W, 200.0)?;
    let mut metrics = DWRITE_TEXT_METRICS::default();
    layout.GetMetrics(&mut metrics)?;

    let panel_w = metrics.widthIncludingTrailingWhitespace.ceil() + PAD_X * 2.0;
    let panel_h = metrics.height.ceil() + PAD_Y * 2.0;
    let side = (SIDE_ROOM * scale).round();
    let top = (TOP_ROOM * scale).round();
    let w = (panel_w * scale).ceil() as i32 + 2 * side as i32;
    let h = ((panel_h + TOP_ROOM + BOTTOM_ROOM) * scale).ceil() as i32;

    let mut buffer = Buffer::new(w, h)?;
    buffer.pixels_mut().fill(0);
    let mut canvas = Canvas::new(buffer.pixels_mut(), w as usize, w, h);
    let panel = Shape {
        left: side,
        top,
        right: side + (panel_w * scale).ceil(),
        bottom: top + (panel_h * scale).round(),
        radius: RADIUS * scale,
    };
    let mut backdrop = Backdrop::default();
    Chrome {
        panel,
        scale,
        shadow: palette.shadow,
        background: palette.background,
        border: palette.border,
        edge: palette.edge,
    }
    .draw(&mut canvas, &mut backdrop);

    let renderer = Text::new(&factory)?;
    let mut pen = Pen {
        clip: Rect::covering(panel.left, panel.top, panel.right, panel.bottom),
        color: palette.text,
        effect: palette.text,
        scale,
        origin: (side, top),
        canvas: &mut canvas,
    };
    Text::draw(&renderer, &layout, &mut pen, PAD_X, PAD_Y)?;

    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: 255,
        AlphaFormat: AC_SRC_ALPHA as u8,
    };
    UpdateLayeredWindow(
        window,
        None,
        None,
        Some(&SIZE { cx: w, cy: h }),
        Some(buffer.dc),
        Some(&POINT::default()),
        COLORREF(0),
        Some(&blend),
        ULW_ALPHA,
    )?;
    Ok((w, h))
}

unsafe extern "system" fn procedure(window: HWND, message: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if message == WM_TIMER {
        let source = HWND(GetPropW(window, w!("Shanjie.Notice.Source")).0);
        if wp.0 == 1
            || !IsWindow(Some(source)).as_bool()
            || GetAncestor(GetForegroundWindow(), GA_ROOT) != GetAncestor(source, GA_ROOT)
        {
            let _ = ShowWindow(window, SW_HIDE);
            let _ = KillTimer(Some(window), 1);
            let _ = KillTimer(Some(window), 2);
        }
        return LRESULT(0);
    }
    if message == WM_DPICHANGED {
        let _ = ShowWindow(window, SW_HIDE);
        return LRESULT(0);
    }
    if message == WM_NCDESTROY {
        let _ = RemovePropW(window, w!("Shanjie.Notice.Source"));
    }
    if message == WM_MOUSEACTIVATE {
        return LRESULT(MA_NOACTIVATE as isize);
    }
    DefWindowProcW(window, message, wp, lp)
}
