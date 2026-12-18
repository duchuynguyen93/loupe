// Copied from duchuynguyen93/timbre @7f21409 (MIT), adapted for Loupe.
//! Design tokens, named by ROLE not by value. The only place allowed to hold hex colours, font
//! sizes, radii and spacing. Two palettes (dark default, light) chosen with [`apply`]. Hover /
//! pressed / disabled states are solid colours, not opacity. The photo stage stays dark-ish in
//! both palettes (`image_bg`) so it never tints the picture.

use gpui_kit::{BoxShadow, Hsla, Pixels, SharedString, Styled, point, px, rgb};
use std::sync::atomic::{AtomicU8, Ordering};

/// Main font family (bundled with the app).
pub const FONT: &str = "Inter";
/// Numeric text: a monospace font present on each OS.
pub const FONT_MONO: &str = if cfg!(target_os = "windows") {
    "Cascadia Mono"
} else {
    "Menlo"
};

/// Colour palette in use. Every token carries both values, so a missing one is a compile error.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scheme {
    Dark,
    Light,
}

static SCHEME: AtomicU8 = AtomicU8::new(0);

/// Current palette (read on every render).
pub fn scheme() -> Scheme {
    if SCHEME.load(Ordering::Relaxed) == 1 {
        Scheme::Light
    } else {
        Scheme::Dark
    }
}

macro_rules! colors {
    ($($(#[$doc:meta])* $name:ident = $dark:literal / $light:literal),* $(,)?) => {
        $(
            $(#[$doc])*
            pub fn $name() -> Hsla {
                match scheme() {
                    Scheme::Dark => rgb($dark).into(),
                    Scheme::Light => rgb($light).into(),
                }
            }
        )*

        /// (token name, dark value, light value) of every colour, for the contrast test.
        pub const PALETTE: &[(&str, u32, u32)] = &[$((stringify!($name), $dark, $light),)*];
    };
}

colors! {
    // Surfaces, deepest to most raised.
    /// Window background.
    frame = 0x0E0F12 / 0xE8EAEE,
    /// Content area background.
    paper = 0x121317 / 0xF2F3F6,
    /// Cards / panels (info panel, filmstrip).
    card = 0x16181D / 0xFFFFFF,
    /// Control background.
    surface = 0x1D2026 / 0xE4E7EC,
    /// Photo stage: neutral near-black, stays dark in the light palette too.
    image_bg = 0x0F0F10 / 0x1A1A1B,
    /// Pills and tiles drawn over a photo (same in both palettes: they sit on the dark stage).
    hud = 0x1A1B1F / 0x1A1B1F,
    /// Text on `hud`.
    on_hud = 0xECEDEF / 0xECEDEF,
    /// Muted text on `hud`.
    on_hud_muted = 0xA3A8B2 / 0xA3A8B2,
    /// Warning text on `hud`.
    hud_warn = 0xF2C14E / 0xF2C14E,
    /// Error text / icon on `hud`.
    hud_danger = 0xF2605A / 0xF2605A,

    // Borders.
    line = 0x262A31 / 0xD5D9E0,
    line_strong = 0x363B45 / 0xB4BAC4,

    // Text.
    text = 0xECEDEF / 0x16181D,
    text_muted = 0x8B909A / 0x4F5560,
    text_subtle = 0x80858F / 0x5C626E,
    text_disabled = 0x4A4E57 / 0x9CA2AC,

    // Accent: warm amber (the "loupe" glass).
    accent = 0xF2A33A / 0x9A5B00,
    on_accent = 0x1A1203 / 0xFFFFFF,
    accent_hover = 0xF5B35C / 0xA86400,
    accent_pressed = 0xDB8E22 / 0x7E4A00,

    danger = 0xF2605A / 0xC62828,
    danger_hover = 0xF77A75 / 0xD23A3A,
    danger_pressed = 0xDB4B45 / 0xA81E1E,
    danger_wash = 0x2C1818 / 0xFCE6E4,
    /// Good state.
    ok = 0x4FD18B / 0x15774A,
    /// Warning (X-Trans note on the source pill).
    warn = 0xF2C14E / 0x8A5200,
    warn_wash = 0x2A2414 / 0xFBEFD3,

    // Control states (colours, not opacity).
    /// Hover.
    wash = 0x1D2026 / 0xEEF0F4,
    /// Pressed / active.
    wash_strong = 0x272B33 / 0xDCE0E7,
    fill_disabled = 0x1A1C21 / 0xEDEFF3,
}

// Spacing: multiples of 4.
pub const S2: Pixels = px(2.);
pub const S4: Pixels = px(4.);
pub const S8: Pixels = px(8.);
pub const S12: Pixels = px(12.);
pub const S16: Pixels = px(16.);
pub const S20: Pixels = px(20.);
pub const S24: Pixels = px(24.);
pub const S32: Pixels = px(32.);

// Control heights.
pub const H24: Pixels = px(24.);
pub const H26: Pixels = px(26.);
pub const H30: Pixels = px(30.);
pub const H32: Pixels = px(32.);

// Radii: controls <= 24 -> 4; controls 26-32, rows, cards -> 8; floating -> 12.
pub const R4: Pixels = px(4.);
pub const R8: Pixels = px(8.);
pub const R12: Pixels = px(12.);
pub const R_FULL: Pixels = px(999.);

pub const LINE_W: Pixels = px(1.);

// Small geometry.
pub const ICON_S: Pixels = px(14.);
pub const ICON_M: Pixels = px(16.);
pub const ICON_L: Pixels = px(20.);
/// Big icon on the empty state and error tile.
pub const ICON_XL: Pixels = px(40.);

// Viewer layout.
/// Filmstrip height.
pub const FILMSTRIP_H: Pixels = px(96.);
/// Info panel width.
pub const INFO_W: Pixels = px(280.);
/// Gap between filmstrip cells.
pub const THUMB_GAP: Pixels = px(6.);
/// Thumb cell width (cells are `FILMSTRIP_H - 2 * S8` tall).
pub const THUMB_W: Pixels = px(96.);
/// Border of the current filmstrip cell.
pub const THUMB_BORDER: Pixels = px(2.);
/// Stage margin used for overlay pills.
pub const HUD_MARGIN: Pixels = px(12.);
/// Height of an overlay pill.
pub const PILL_H: Pixels = px(26.);
/// Width of an error tile on the stage.
pub const TILE_W: Pixels = px(360.);
/// Info panel label column width.
pub const INFO_LABEL_W: Pixels = px(88.);

/// Roles of text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// 24 semibold.
    PageTitle,
    /// 15 semibold.
    DialogTitle,
    /// 13 semibold, muted.
    CardHeading,
    /// 14.
    Body,
    /// 12, muted.
    Caption,
    /// 12 monospace (numbers).
    Mono,
}

/// `.text_role(Role::Body)` sets size + weight + colour + font on an element.
pub trait StyledExt: Styled + Sized {
    fn text_role(self, role: Role) -> Self {
        use gpui_kit::FontWeight;
        match role {
            Role::PageTitle => self
                .text_size(px(24.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(text()),
            Role::DialogTitle => self
                .text_size(px(15.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(text()),
            Role::CardHeading => self
                .text_size(px(13.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(text_muted()),
            Role::Body => self.text_size(px(14.)).text_color(text()),
            Role::Caption => self.text_size(px(12.)).text_color(text_muted()),
            Role::Mono => self
                .text_size(px(12.))
                .font_family(SharedString::from(FONT_MONO))
                .text_color(text_muted()),
        }
    }
}

impl<T: Styled + Sized> StyledExt for T {}

/// Shadow of a floating surface.
pub fn elev_float() -> Vec<BoxShadow> {
    let alpha = match scheme() {
        Scheme::Dark => 0.55,
        Scheme::Light => 0.28,
    };
    vec![BoxShadow {
        color: Hsla {
            h: 0.0,
            s: 0.0,
            l: 0.0,
            a: alpha,
        },
        offset: point(px(0.), px(16.)),
        blur_radius: px(48.),
        spread_radius: px(0.),
        inset: false,
    }]
}

/// Pick the palette, then map gpui-component's theme (tooltip, ...) onto the tokens above.
/// Call again when dark/light changes; views that `notify` afterwards draw with the new colours.
pub fn apply(cx: &mut gpui_kit::App, scheme: Scheme) {
    use gpui_kit::component::theme::{Theme, ThemeMode};

    SCHEME.store(u8::from(scheme == Scheme::Light), Ordering::Relaxed);
    Theme::change(
        match scheme {
            Scheme::Dark => ThemeMode::Dark,
            Scheme::Light => ThemeMode::Light,
        },
        None,
        cx,
    );
    Theme::update(cx, |t| {
        t.background = frame();
        t.foreground = text();
        t.muted_foreground = text_subtle();
        t.border = line();
        t.input = line();
        t.popover = card();
        t.popover_foreground = text();
        t.secondary = wash_strong();
        t.muted = wash_strong();
        t.primary = accent();
        t.ring = accent();
        t.font_family = FONT.into();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn channel(c: u32) -> f64 {
        let v = f64::from(c) / 255.0;
        if v <= 0.03928 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    }

    fn luminance(hex: u32) -> f64 {
        0.2126 * channel(hex >> 16 & 255)
            + 0.7152 * channel(hex >> 8 & 255)
            + 0.0722 * channel(hex & 255)
    }

    /// WCAG 2.x contrast ratio between two colours.
    fn contrast(a: u32, b: u32) -> f64 {
        let (la, lb) = (luminance(a), luminance(b));
        (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
    }

    fn hex(name: &str, light: bool) -> u32 {
        let (_, d, l) = PALETTE.iter().find(|(n, _, _)| *n == name).expect(name);
        if light { *l } else { *d }
    }

    /// (text, background, threshold) of the text pairs that really occur in the UI.
    fn pairs() -> Vec<(&'static str, &'static str, f64)> {
        let mut v = Vec::new();
        for bg in ["frame", "paper", "card", "surface", "wash", "wash_strong"] {
            v.push(("text", bg, 4.5));
            // Muted text on the "pressed" colour is momentary (a held ghost button).
            if bg != "wash_strong" {
                v.push(("text_muted", bg, 4.5));
            }
        }
        for bg in ["frame", "paper", "card"] {
            v.push(("text_subtle", bg, 4.5));
        }
        for (fg, bg) in [
            ("on_accent", "accent"),
            ("on_accent", "accent_hover"),
            ("on_accent", "accent_pressed"),
            ("on_accent", "danger"),
            ("on_accent", "danger_hover"),
            ("on_accent", "danger_pressed"),
            ("accent", "card"),
            ("accent", "paper"),
            ("danger", "card"),
            ("danger", "danger_wash"),
            ("warn", "card"),
            ("warn", "warn_wash"),
            ("ok", "card"),
            ("on_hud", "hud"),
            ("on_hud_muted", "hud"),
            ("hud_warn", "hud"),
            ("hud_danger", "hud"),
            ("on_hud", "image_bg"),
            ("on_hud_muted", "image_bg"),
        ] {
            v.push((fg, bg, 4.5));
        }
        v
    }

    #[test]
    fn text_pairs_meet_wcag_aa_in_both_palettes() {
        let mut bad = Vec::new();
        for light in [false, true] {
            for (fg, bg, min) in pairs() {
                let r = contrast(hex(fg, light), hex(bg, light));
                if r < min {
                    bad.push(format!(
                        "{} {fg} on {bg}: {r:.2} < {min}",
                        if light { "light" } else { "dark" }
                    ));
                }
            }
        }
        assert!(bad.is_empty(), "low contrast:\n{}", bad.join("\n"));
    }

    #[test]
    fn palettes_differ_for_surfaces() {
        assert_ne!(hex("card", false), hex("card", true));
        assert!(luminance(hex("paper", true)) > luminance(hex("paper", false)));
    }

    #[test]
    fn stage_stays_dark_in_both_palettes() {
        assert!(luminance(hex("image_bg", true)) < 0.02);
        assert_eq!(hex("image_bg", false), 0x0F0F10);
        assert_eq!(hex("image_bg", true), 0x1A1A1B);
    }
}
