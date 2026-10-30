//! HUD design tokens (docs/asset-spec.md §HUD) and the bundled fonts.

// Tokens and fonts are consumed by the widget tasks that build on this skeleton.
#![allow(dead_code)]

use bevy::prelude::*;

use super::Layout;

/// Glass fill: white at 4.5 %.
pub const GLASS_FILL: Color = Color::srgba(1.0, 1.0, 1.0, 0.045);
/// Glass border: white at 12 %.
pub const GLASS_BORDER: Color = Color::srgba(1.0, 1.0, 1.0, 0.12);
/// Phone fill: `rgba(10, 13, 19, 0.86)`.
pub const PHONE_FILL: Color = Color::srgba(10.0 / 255.0, 13.0 / 255.0, 19.0 / 255.0, 0.86);
/// The player's slot colour (`#8FF3FF`).
pub const ACCENT: Color = Color::srgb(143.0 / 255.0, 243.0 / 255.0, 1.0);
/// Text on the filled END TURN button (`#031317`).
pub const END_TURN_TEXT: Color = Color::srgb(3.0 / 255.0, 19.0 / 255.0, 23.0 / 255.0);

pub const R_BUTTON: f32 = 16.0;
pub const R_CHIP: f32 = 18.0;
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

/// Fill and border of a glass panel: the desktop glass, or the darker phone fill.
pub fn glass(layout: Layout) -> (BackgroundColor, BorderColor) {
    let fill = match layout {
        Layout::Desktop => GLASS_FILL,
        Layout::PhonePortrait | Layout::PhoneLandscape => PHONE_FILL,
    };
    (BackgroundColor(fill), BorderColor::all(GLASS_BORDER))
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
    fn icon_picks_density() {
        assert_eq!(icon("undo", 3.0), "icons/png/undo@3x.png");
        assert_eq!(icon("undo", 2.0), "icons/png/undo@2x.png");
    }
}
