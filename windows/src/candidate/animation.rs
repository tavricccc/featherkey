use std::time::{Duration, Instant};
use windows::{
    core::BOOL,
    Win32::UI::WindowsAndMessaging::{
        SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    },
};

/// Cubic Bézier easing (CSS `cubic-bezier`), `x` in 0..1.
fn ease(curve: [f32; 4], x: f32) -> f32 {
    let [x1, y1, x2, y2] = curve;
    let at = |a: f32, b: f32, t: f32| {
        3.0 * a * (1.0 - t) * (1.0 - t) * t + 3.0 * b * (1.0 - t) * t * t + t * t * t
    };
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..24 {
        let mid = (lo + hi) / 2.0;
        if at(x1, x2, mid) < x {
            lo = mid
        } else {
            hi = mid
        }
    }
    at(y1, y2, (lo + hi) / 2.0)
}
/// Eased progress of an animation that started at `start`, or `None` once it has ended.
pub(crate) fn progress(start: Option<Instant>, ms: f32, curve: [f32; 4]) -> Option<f32> {
    let t = start?.elapsed().as_secs_f32() * 1000.0 / ms;
    (t < 1.0).then(|| ease(curve, t.max(0.0)))
}
/// The start of an animation whose first frame is drawn now. That frame stands for one that is already under way:
/// starting at zero would draw nothing new (an entrance, nothing at all) until the timer's next tick.
pub(crate) fn begin() -> Instant {
    const FRAME: Duration = Duration::from_millis(16);
    let now = Instant::now();
    now.checked_sub(FRAME).unwrap_or(now)
}
/// Whether Windows' animation effects are on (and this is not a capture run, which needs the final frame).
pub(crate) fn animated(policy: shanjie_shell::appearance::Animation) -> bool {
    let mut on = BOOL(1);
    // SAFETY: SPI_GETCLIENTAREAANIMATION writes one BOOL to the live local.
    unsafe {
        let _ = SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&mut on as *mut BOOL).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        );
    }
    policy.enabled(on.as_bool()) && std::env::var_os("SHANJIE_VERIFY_UI").is_none()
}
