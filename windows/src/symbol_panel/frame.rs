//! The panel's frames and the timer that moves them.
use super::{layout, paint, State};
use crate::{
    candidate::{animation::progress, buffer::Buffer, raster::Canvas},
    glass::tokens::{FAST_MS, GLIDE, NORMAL_MS, SMOOTH, SPRING},
};
use std::time::Instant;
use windows::{
    core::Result,
    Win32::{Foundation::*, Graphics::Gdi::*, UI::WindowsAndMessaging::*},
};

pub(super) const TIMER: usize = 1;
const GLIDE_MS: f32 = 170.0;
const OPEN_SCALE: f32 = 0.96;

/// Progress of the highlight that started moving at `start`, until it arrives.
pub(super) fn glide(start: Instant) -> Option<f32> {
    progress(Some(start), GLIDE_MS, GLIDE)
}

/// The window's size in pixels, with room for the shadow.
pub(super) fn size(scale: f32) -> (i32, i32) {
    let side = (paint::SIDE_ROOM * scale).round() as i32;
    let height = layout::HEIGHT + paint::TOP_ROOM + paint::BOTTOM_ROOM;
    (
        (layout::WIDTH * scale).ceil() as i32 + 2 * side,
        (height * scale).ceil() as i32,
    )
}

/// Draws one frame into the window, which stays where it is.
pub(super) unsafe fn display(state: &State, window: HWND) -> Result<()> {
    let scale = state.scale.get();
    let (w, h) = size(scale);
    let mut buffer = state.buffer.borrow_mut();
    if buffer
        .as_ref()
        .is_none_or(|b| (b.width, b.height) != (w, h))
    {
        *buffer = Some(Buffer::new(w, h)?);
    }
    let Some(buffer) = buffer.as_mut() else {
        return Err(E_UNEXPECTED.into());
    };
    state.painter.pictures.begin();
    draw(state, buffer, w, h)?;
    state.painter.pictures.request(window);
    let fade = progress(state.opened.get(), FAST_MS as f32, SMOOTH).unwrap_or(1.0);
    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: (255.0 * fade).round().clamp(0.0, 255.0) as u8,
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
    )
}

fn draw(state: &State, buffer: &mut Buffer, w: i32, h: i32) -> Result<()> {
    let look = paint::Look {
        scale: state.scale.get(),
        highlight: state.highlight(),
        hover: state.hover.get(),
    };
    let model = state.model.borrow();
    let paint = |pixels: &mut [u32]| {
        pixels.fill(0);
        let mut canvas = Canvas::new(pixels, w as usize, w, h);
        state.painter.draw(&mut canvas, &model, &look)
    };
    let Some(t) = progress(state.opened.get(), NORMAL_MS as f32, SPRING) else {
        return paint(buffer.pixels_mut());
    };
    let mut rest = vec![0; (w * h) as usize];
    paint(&mut rest)?;
    let anchor = (w as f32 / 2.0, paint::TOP_ROOM * look.scale);
    let grown = OPEN_SCALE + (1.0 - OPEN_SCALE) * t;
    Canvas::new(buffer.pixels_mut(), w as usize, w, h).scaled(&rest, w, h, anchor, grown);
    Ok(())
}

pub(super) fn redraw(state: &State, window: HWND) {
    // SAFETY: The window belongs to this thread; drawing to one that is already gone only fails.
    unsafe {
        if let Err(error) = display(state, window) {
            crate::runtime_log::io("symbols.draw", &std::io::Error::other(error.to_string()));
        }
        animate(state, window);
    }
}

pub(super) unsafe fn animate(state: &State, window: HWND) {
    if state.opened.get().is_some() || state.glide.get().is_some() {
        SetTimer(Some(window), TIMER, 8, None);
    }
}

pub(super) unsafe fn tick(state: &State, window: HWND) {
    if progress(state.opened.get(), NORMAL_MS as f32, SPRING).is_none() {
        state.opened.set(None);
    }
    if state
        .glide
        .get()
        .is_some_and(|(start, _)| glide(start).is_none())
    {
        state.glide.set(None);
    }
    if state.opened.get().is_none() && state.glide.get().is_none() {
        let _ = KillTimer(Some(window), TIMER);
    }
    redraw(state, window);
}
