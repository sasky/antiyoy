//! Colours from asset-spec.md "Palette".

use antiyoy_core::rules::NEUTRAL_FRACTION;
use bevy::prelude::*;

/// Faction slots 01–10, in slot order.
pub const SLOTS: [u32; 10] = [
    0x8FF3FF, // 01 Ice (player default)
    0xFFB04A, // 02 Amber
    0xFF5FD2, // 03 Magenta
    0x4D8DFF, // 04 Azure
    0x3DFF8F, // 05 Green
    0xA879FF, // 06 Violet
    0xFF4D5E, // 07 Red
    0xFFE45C, // 08 Gold
    0x2FD6B5, // 09 Teal
    0xFF7A3D, // 10 Coral
];

pub const NEUTRAL: u32 = 0x323D50;
pub const GROWTH: u32 = 0xE8F0FF;
pub const GRAVE: u32 = 0x8A93A3;
pub const OFFLINE_OUTLINE: u32 = 0x6B7686;
pub const SELECT: u32 = 0xFFFFFF;
pub const VOID: u32 = 0x07090D;
pub const TILE_TOP: u32 = 0x11161F;
pub const GLASS_BODY: u32 = 0x121927;

/// Floor grid (asset-spec "Camera & rendering", docs/decisions.md V8): player colour at
/// this opacity at the bottom edge of the frame…
pub const FLOOR_ALPHA: f32 = 0.12;
/// …fading linearly to 0 at this fraction of the frame height from the top…
pub const FLOOR_HORIZON: f32 = 0.45;
/// …with lines this wide, in world units.
pub const FLOOR_LINE: f32 = 0.03;

pub fn srgb(hex: u32) -> Color {
    Color::srgb_u8((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

/// Fraction → colour: fractions 0–6 → slots 01–07, 7 = neutral, 8–10 → slots 08–10.
pub fn fraction_hex(fraction: u8) -> u32 {
    match fraction {
        f if f == NEUTRAL_FRACTION => NEUTRAL,
        f @ 0..=6 => SLOTS[f as usize],
        f @ 8..=10 => SLOTS[f as usize - 1],
        _ => NEUTRAL,
    }
}

pub fn fraction_color(fraction: u8) -> Color {
    srgb(fraction_hex(fraction))
}

/// Linear emission of `color` × `strength` (the spec's "faction × 3.0" etc.).
pub fn emission(color: Color, strength: f32) -> LinearRgba {
    let l = color.to_linear();
    LinearRgba::rgb(l.red * strength, l.green * strength, l.blue * strength)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fraction_slot_mapping() {
        assert_eq!(fraction_hex(0), 0x8FF3FF);
        assert_eq!(fraction_hex(6), 0xFF4D5E);
        assert_eq!(fraction_hex(7), NEUTRAL);
        assert_eq!(fraction_hex(8), 0xFFE45C);
        assert_eq!(fraction_hex(10), 0xFF7A3D);
    }
}
