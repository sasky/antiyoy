//! HUD design tokens (docs/asset-spec.md §HUD) and the bundled fonts.

use bevy::prelude::*;

use super::Layout;

/// Glass fill: white at 4.5 % (CSS alpha; see [`css_white`]).
pub const GLASS_FILL_ALPHA: f32 = 0.045;
/// Glass border: white at 12 % (CSS alpha).
pub const GLASS_BORDER_ALPHA: f32 = 0.12;
/// Phone fill: `rgba(10, 13, 19, 0.86)`.
pub const PHONE_FILL: Color = Color::srgba(10.0 / 255.0, 13.0 / 255.0, 19.0 / 255.0, 0.86);
/// The player's slot colour (`#8FF3FF`).
pub const ACCENT: Color = Color::srgb(143.0 / 255.0, 243.0 / 255.0, 1.0);
/// Text on the filled END TURN button (`#031317`).
pub const END_TURN_TEXT: Color = Color::srgb(3.0 / 255.0, 19.0 / 255.0, 23.0 / 255.0);
/// Text colours of the canvas sheets 08–11: labels `#EEF6FF`, numbers `#F4FBFF`, the
/// turn chip `#B4C0CF`, icons and the hint body `#DFE8F2`.
pub const TEXT: Color = Color::srgb(238.0 / 255.0, 246.0 / 255.0, 1.0);
pub const TEXT_NUMBER: Color = Color::srgb(244.0 / 255.0, 251.0 / 255.0, 1.0);
pub const TEXT_MUTED: Color = Color::srgb(180.0 / 255.0, 192.0 / 255.0, 207.0 / 255.0);
pub const TEXT_ICON: Color = Color::srgb(223.0 / 255.0, 232.0 / 255.0, 242.0 / 255.0);

pub const R_BUTTON: f32 = 16.0;
pub const R_CHIP: f32 = 18.0;
/// The asset-spec pill radius. No M4 widget uses it: the pill-shaped chips round to half their
/// height, which equals 24 only at 48 px. Kept with the other tokens.
#[allow(dead_code)]
pub const R_PILL: f32 = 24.0;
pub const R_PICKER: f32 = 14.0;
pub const R_TRAY: f32 = 22.0;
pub const R_SHEET: f32 = 28.0;

pub const BUTTON: f32 = 64.0;
pub const BUTTON_PHONE: f32 = 56.0;
pub const CHIP: f32 = 48.0;
pub const CHIP_PHONE: f32 = 44.0;
pub const TOUCH_MIN: f32 = 44.0;
pub const MARGIN: f32 = 32.0;
pub const MARGIN_PHONE: f32 = 16.0;

pub const NUM: f32 = 24.0;
pub const NUM_PHONE: f32 = 18.0;
pub const TITLE: f32 = 30.0;
pub const LABEL: f32 = 12.0;
pub const BODY: f32 = 14.0;

/// Growth colour (`#E8F0FF`): the tree icon is never faction-tinted.
pub const GROWTH: Color = Color::srgb(232.0 / 255.0, 240.0 / 255.0, 1.0);
/// Secondary card text on sheet 10 (`#8693A5`).
pub const TEXT_DIM: Color = Color::srgb(134.0 / 255.0, 147.0 / 255.0, 165.0 / 255.0);
/// Tray, picker and card states (asset-spec §HUD): selected = accent tint 9–12 % with
/// a 60 % accent border (10 % on desktop as the brief says, 12 % on the phone sheets),
/// can't afford and disabled = 40 % opacity.
pub const SELECTED_FILL: f32 = 0.10;
pub const SELECTED_FILL_PHONE: f32 = 0.12;
pub const SELECTED_BORDER: f32 = 0.60;
pub const FADED: f32 = 0.40;

/// Fill and border of a glass panel: the desktop glass, or the darker phone fill.
pub fn glass(layout: Layout) -> (BackgroundColor, BorderColor) {
    let fill = match layout {
        Layout::Desktop => css_white(GLASS_FILL_ALPHA),
        Layout::PhonePortrait | Layout::PhoneLandscape => PHONE_FILL,
    };
    (
        BackgroundColor(fill),
        BorderColor::all(css_white(GLASS_BORDER_ALPHA)),
    )
}

/// White at a CSS alpha, as the sheets mean it. CSS composites in sRGB space; Bevy UI
/// blends in linear space, where white at 4.5 % over the void reads #3F3E3E instead of
/// about #121418. This returns the linear-space alpha that gives the CSS result over
/// the void (`palette::VOID`), the HUD's usual background (docs/decisions.md H4).
pub fn css_white(css_alpha: f32) -> Color {
    let void = crate::palette::srgb(crate::palette::VOID).to_srgba();
    let bg = (void.red + void.green + void.blue) / 3.0;
    let lin = |c: f32| Srgba::gamma_function(c);
    let target = lin(css_alpha + (1.0 - css_alpha) * bg);
    let alpha = (target - lin(bg)) / (1.0 - lin(bg));
    Color::srgba(1.0, 1.0, 1.0, alpha.clamp(0.0, 1.0))
}

/// `color` at a CSS alpha, as the sheets mean it (`rgba(…, a)` composited in sRGB over
/// the void): [`css_white`] for any colour. One alpha cannot match every channel in
/// linear blending, so this averages the per-channel alphas (docs/decisions.md H4, H9).
pub fn css_tint(color: Color, css_alpha: f32) -> Color {
    css_over(color, css_alpha, crate::palette::srgb(crate::palette::VOID))
}

/// `color` at a CSS alpha, with the linear-blend alpha that gives the CSS result over
/// `backdrop` (averaged over the channels).
pub fn css_over(color: Color, css_alpha: f32, backdrop: Color) -> Color {
    let c = color.to_srgba();
    let bg = backdrop.to_srgba();
    let lin = |v: f32| Srgba::gamma_function(v);
    let alpha = |fg: f32, bg: f32| {
        let target = lin(css_alpha * fg + (1.0 - css_alpha) * bg);
        let (f, b) = (lin(fg), lin(bg));
        if (f - b).abs() < 1e-4 {
            css_alpha
        } else {
            ((target - b) / (f - b)).clamp(0.0, 1.0)
        }
    };
    let a = (alpha(c.red, bg.red) + alpha(c.green, bg.green) + alpha(c.blue, bg.blue)) / 3.0;
    c.with_alpha(a).into()
}

/// The bottom sheet's fill: `PHONE_FILL` matched to CSS over a white backdrop (the
/// worst case: lit tiles, END TURN). Over the void both are near black; uncompensated
/// 0.86 let bright content show through at about 4× the CSS strength (decisions H9).
pub fn sheet_fill() -> Color {
    css_over(PHONE_FILL.with_alpha(1.0), PHONE_FILL.alpha(), Color::WHITE)
}

/// The game-over dim: the void `#07090D` at 70 % (CSS alpha; see [`overlay_dim`]).
pub const DIM_ALPHA: f32 = 0.70;

/// The game-over overlay's full-window dim: the void at [`DIM_ALPHA`] matched to CSS over
/// a white backdrop, as [`sheet_fill`] is. Linear blending lets bright tiles through a
/// raw 0.70 at about twice the CSS strength; matched over white, mid and dark tiles come
/// out a few sRGB steps darker than CSS instead (docs/decisions.md H12).
pub fn overlay_dim() -> Color {
    css_over(
        crate::palette::srgb(crate::palette::VOID),
        DIM_ALPHA,
        Color::WHITE,
    )
}

/// Asset path (relative to the asset root) of an icon's PNG: `@3x` above a pixel
/// ratio of 2, else `@2x`.
pub fn icon(name: &str, dpr: f32) -> &'static str {
    // Names are a closed set; a leaked string per distinct call would grow, so map
    // to static paths.
    macro_rules! table {
        ($($n:literal),*) => {
            match (name, dpr > 2.0) {
                $(($n, true) => concat!("icons/png/", $n, "@3x.png"),
                  ($n, false) => concat!("icons/png/", $n, "@2x.png"),)*
                _ => panic!("unknown icon {name}"),
            }
        };
    }
    table!(
        "peasant", "spearman", "baron", "knight", "town", "tower", "fortress", "farm", "tree",
        "funds", "end_turn", "undo", "menu", "attack", "move"
    )
}

/// Michroma (numbers, titles, button labels) and Saira (variable weight; labels and
/// body). Loaded from `fonts/` next to the models.
#[derive(Resource, Clone)]
pub struct Fonts {
    pub michroma: Handle<Font>,
    pub saira: Handle<Font>,
}

impl Fonts {
    pub fn load(assets: &AssetServer) -> Self {
        Self {
            michroma: assets.load("fonts/Michroma-Regular.ttf"),
            saira: assets.load("fonts/Saira-VariableFont.ttf"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::palette::fraction_color;

    #[test]
    fn accent_is_the_player_slot_colour() {
        assert_eq!(ACCENT, fraction_color(0));
    }

    #[test]
    fn css_white_matches_srgb_compositing_over_the_void() {
        // Composite in linear space as the GPU does, then compare in sRGB with CSS.
        let bg = crate::palette::srgb(crate::palette::VOID).to_srgba();
        for css in [0.045, 0.08, 0.12, 0.14] {
            let a = css_white(css).alpha();
            for ch in [bg.red, bg.green, bg.blue] {
                let lin = a + (1.0 - a) * Srgba::gamma_function(ch);
                let got = Srgba::gamma_function_inverse(lin);
                let want = css + (1.0 - css) * ch;
                assert!((got - want).abs() < 2.0 / 255.0, "{css}: {got} vs {want}");
            }
            assert!(a < css);
        }
    }

    #[test]
    fn css_tint_matches_srgb_compositing_of_the_accent() {
        let bg = crate::palette::srgb(crate::palette::VOID).to_srgba();
        let fg = ACCENT.to_srgba();
        for css in [0.10, 0.12, 0.60] {
            let a = css_tint(ACCENT, css).alpha();
            for (f, b) in [(fg.red, bg.red), (fg.green, bg.green), (fg.blue, bg.blue)] {
                let lin = a * Srgba::gamma_function(f) + (1.0 - a) * Srgba::gamma_function(b);
                let got = Srgba::gamma_function_inverse(lin);
                let want = css * f + (1.0 - css) * b;
                // Averaged over channels: within a few sRGB steps of CSS.
                assert!((got - want).abs() < 6.0 / 255.0, "{css}: {got} vs {want}");
            }
            assert!(a < css);
        }
        // The sheet fill: CSS 0.86 over white needs a far more opaque linear alpha.
        let a = sheet_fill().alpha();
        assert!(a > 0.95 && a < 1.0, "{a}");
        // White matches `css_white`.
        let w = css_tint(Color::WHITE, 0.045).alpha();
        assert!((w - css_white(0.045).alpha()).abs() < 0.002);
    }

    #[test]
    fn icon_picks_density() {
        assert_eq!(icon("undo", 3.0), "icons/png/undo@3x.png");
        assert_eq!(icon("undo", 2.0), "icons/png/undo@2x.png");
    }
}
