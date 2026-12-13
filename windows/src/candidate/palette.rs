use windows::{
    core::{w, Result},
    Win32::{
        Graphics::{Direct2D::Common::D2D1_COLOR_F, Gdi::*},
        System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD},
    },
};

fn rgb(value: u32) -> D2D1_COLOR_F {
    rgba(value, 1.0)
}
fn rgba(value: u32, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: ((value >> 16) & 255) as f32 / 255.0,
        g: ((value >> 8) & 255) as f32 / 255.0,
        b: (value & 255) as f32 / 255.0,
        a,
    }
}
/// Colors: a near-opaque glass surface (the candidate window lives in other apps' processes, so it has no
/// system blur), a hairline outline with a light top edge, a soft shadow and the 霧藍 accent.
pub(crate) struct Palette {
    pub(crate) background: D2D1_COLOR_F,
    pub(crate) border: D2D1_COLOR_F,
    pub(crate) text: D2D1_COLOR_F,
    pub(super) label: D2D1_COLOR_F,
    pub(super) number: D2D1_COLOR_F,
    pub(crate) accent: D2D1_COLOR_F,
    pub(crate) selected: D2D1_COLOR_F,
    pub(crate) hint: D2D1_COLOR_F,
    pub(super) edge: D2D1_COLOR_F,
    pub(super) mark: D2D1_COLOR_F,
    pub(super) divider: D2D1_COLOR_F,
    pub(super) shadow: f32,
}
impl Palette {
    pub(crate) fn new(theme: u32) -> Result<Self> {
        Self::with(theme, crate::appearance::Appearance::default())
    }
    pub(crate) fn with(theme: u32, appearance: crate::appearance::Appearance) -> Result<Self> {
        if crate::appearance::try_high_contrast()? {
            return Ok(Self::high_contrast());
        }
        let dark = theme == 2 || (theme == 0 && system_dark());
        let accent = appearance.accent(
            if matches!(
                appearance.accent,
                shanjie_shell::appearance::Accent::Windows
            ) {
                crate::appearance::system_accent()
            } else {
                crate::appearance::DEFAULT_ACCENT
            },
        );
        let selected = appearance.selected_text(accent);
        if dark {
            return Ok(Self {
                background: if appearance.pure_black {
                    rgb(0)
                } else {
                    rgba(0x1c1c20, 0.97)
                },
                border: rgba(0xffffff, 0.08),
                text: rgba(0xffffff, 0.94),
                label: rgba(0xffffff, 0.64),
                number: rgba(0xffffff, 0.4),
                accent: rgb(accent),
                selected: rgb(selected),
                hint: rgb(shanjie_shell::appearance::text_accent(
                    accent,
                    if appearance.pure_black { 0 } else { 0x1c1c20 },
                )),
                edge: rgba(0xffffff, 0.12),
                mark: rgba(accent, 0.3),
                divider: rgba(0xffffff, 0.08),
                shadow: 0.42,
            });
        }
        Ok(Self {
            background: rgba(0xf8f8fa, 0.97),
            border: rgba(0x000000, 0.08),
            text: rgba(0x141418, 0.92),
            label: rgba(0x141418, 0.62),
            number: rgba(0x141418, 0.42),
            accent: rgb(accent),
            selected: rgb(selected),
            hint: rgb(shanjie_shell::appearance::text_accent(accent, 0xf8f8fa)),
            edge: rgba(0xffffff, 0.8),
            mark: rgba(accent, 0.14),
            divider: rgba(0x000000, 0.06),
            shadow: 0.18,
        })
    }

    fn high_contrast() -> Self {
        let system = |role| {
            // SAFETY: GetSysColor only reads the supplied system color index.
            let c = unsafe { GetSysColor(role) };
            rgb(((c & 255) << 16) | (c & 0xff00) | ((c >> 16) & 255))
        };
        Self {
            background: system(COLOR_WINDOW),
            border: system(COLOR_WINDOWTEXT),
            text: system(COLOR_WINDOWTEXT),
            label: system(COLOR_WINDOWTEXT),
            number: system(COLOR_WINDOWTEXT),
            accent: system(COLOR_HIGHLIGHT),
            selected: system(COLOR_HIGHLIGHTTEXT),
            hint: system(COLOR_WINDOWTEXT),
            edge: rgba(0, 0.0),
            mark: rgba(0, 0.0),
            divider: system(COLOR_WINDOWTEXT),
            shadow: 0.0,
        }
    }
}

fn system_dark() -> bool {
    let mut light = 1u32;
    let mut size = 4;
    // An absent personalization value is Windows' default light appearance.
    // SAFETY: The DWORD buffer is writable and its size is passed in bytes.
    unsafe {
        let _ = RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&mut light as *mut u32).cast()),
            Some(&mut size),
        );
    }
    light == 0
}

#[cfg(test)]
mod tests {
    use super::Palette;
    #[test]
    fn custom_accent_and_black_surface_follow_the_profile() {
        if crate::appearance::high_contrast() {
            return;
        }
        let appearance = crate::appearance::Appearance {
            accent: shanjie_shell::appearance::Accent::Custom(0xffff00),
            pure_black: true,
            ..Default::default()
        };
        let dark = Palette::with(2, appearance).unwrap();
        assert_eq!(
            (
                dark.background.r,
                dark.background.g,
                dark.background.b,
                dark.background.a
            ),
            (0.0, 0.0, 0.0, 1.0)
        );
        assert_eq!(
            (dark.accent.r, dark.accent.g, dark.accent.b),
            (1.0, 1.0, 0.0)
        );
        assert_eq!(
            (dark.selected.r, dark.selected.g, dark.selected.b),
            (0.0, 0.0, 0.0),
            "a light accent selects with black text"
        );
        assert!(
            Palette::with(1, appearance).unwrap().background.r > 0.9,
            "pure black only applies to the dark theme"
        );
    }
}
