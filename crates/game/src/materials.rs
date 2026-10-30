//! Material library. The spec's material names are the lookup keys (also used to
//! map glTF materials); faction colour and unit state are applied here at runtime
//! by handing out per-(key, fraction, variant) material instances.

use std::collections::HashMap;

use bevy::prelude::*;

use crate::palette::{self, emission, fraction_color, srgb};

/// Spec material names (asset-spec.md "Materials"), plus a few derived keys for
/// percentages the asset list gives relative to them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MatKey {
    GlassBody,
    Edge,
    Cap,
    TileTop,
    Underglow,
    TentFace,
    TentFaceFort,
    Growth,
    GrowthShade,
    GrowthLit,
    Grave,
    /// M_Edge × 1.5 (tile top rim).
    TileRim,
    /// "emissive at 22%" unit base disc: M_Edge at 22%.
    BaseDisc,
    /// Town ground ring "at 55%": M_Edge at 55%.
    GroundRing,
    /// Farm panel tops "M_Cap at 35%".
    FarmTop,
    /// Dashed #6B7686 outline for OFFLINE tent faces.
    OfflineOutline,
    /// Select #FFFFFF accents (selected rim, dashed rings, attack inset).
    Select,
    /// `fx_ready_ring`: M_Edge with animated alpha.
    ReadyRing,
}

impl MatKey {
    /// The glTF material name this key answers to.
    pub fn spec_name(self) -> &'static str {
        match self {
            MatKey::GlassBody => "M_GlassBody",
            MatKey::Edge => "M_Edge",
            MatKey::Cap => "M_Cap",
            MatKey::TileTop => "M_TileTop",
            MatKey::Underglow => "M_Underglow",
            MatKey::TentFace => "M_TentFace",
            MatKey::TentFaceFort => "M_TentFace_Fort",
            MatKey::Growth => "M_Growth",
            MatKey::GrowthShade => "M_Growth_Shade",
            MatKey::GrowthLit => "M_Growth_Lit",
            MatKey::Grave => "M_Grave",
            MatKey::TileRim => "M_TileRim",
            MatKey::BaseDisc => "M_BaseDisc",
            MatKey::GroundRing => "M_GroundRing",
            MatKey::FarmTop => "M_FarmTop",
            MatKey::OfflineOutline => "M_OfflineOutline",
            MatKey::Select => "M_Select",
            MatKey::ReadyRing => "M_ReadyRing",
        }
    }

    pub fn from_spec_name(name: &str) -> Option<MatKey> {
        ALL_KEYS.iter().copied().find(|k| k.spec_name() == name)
    }
}

pub const ALL_KEYS: [MatKey; 18] = [
    MatKey::GlassBody,
    MatKey::Edge,
    MatKey::Cap,
    MatKey::TileTop,
    MatKey::Underglow,
    MatKey::TentFace,
    MatKey::TentFaceFort,
    MatKey::Growth,
    MatKey::GrowthShade,
    MatKey::GrowthLit,
    MatKey::Grave,
    MatKey::TileRim,
    MatKey::BaseDisc,
    MatKey::GroundRing,
    MatKey::FarmTop,
    MatKey::OfflineOutline,
    MatKey::Select,
    MatKey::ReadyRing,
];

/// How an instance differs from the plain faction material.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Variant {
    Normal,
    /// MOVED / spent unit: M_Cap × 0.25, M_Edge × 0.35, no base disc.
    Spent,
    /// READY unit cap: emission animated 5.0 ↔ 3.0 (one shared instance per fraction).
    Breathing,
    /// Tile top in move range / placeable: tint 0.26.
    Range,
    /// Selected tile: tint 0.40 (rim goes white).
    Selected,
    /// Reduced motion: the static ready ring at 50% alpha.
    Static,
}

/// Per-fraction tint source: `Some(fraction)` uses that faction's colour.
pub type Tint = Option<u8>;

#[derive(Resource, Default)]
pub struct MaterialLibrary {
    cache: HashMap<(MatKey, Tint, Variant), Handle<StandardMaterial>>,
    /// Material properties loaded from glTF, keyed by spec name (overrides the defaults).
    pub gltf_overrides: HashMap<MatKey, StandardMaterial>,
}

pub const EDGE: f32 = 3.0;
pub const CAP: f32 = 5.0;
pub const SPENT_CAP: f32 = 0.25;
pub const SPENT_EDGE: f32 = 0.35;
pub const TILE_TINT: f32 = 0.13;
pub const RANGE_TINT: f32 = 0.26;
pub const SELECTED_TINT: f32 = 0.40;

impl MaterialLibrary {
    pub fn get(
        &mut self,
        assets: &mut Assets<StandardMaterial>,
        key: MatKey,
        tint: Tint,
        variant: Variant,
    ) -> Handle<StandardMaterial> {
        if let Some(h) = self.cache.get(&(key, tint, variant)) {
            return h.clone();
        }
        let mat = self.build(key, tint, variant);
        let h = assets.add(mat);
        self.cache.insert((key, tint, variant), h.clone());
        h
    }

    fn build(&self, key: MatKey, tint: Tint, variant: Variant) -> StandardMaterial {
        let faction = tint.map(fraction_color).unwrap_or(srgb(palette::NEUTRAL));
        let neutral = tint.is_none_or(|f| f == antiyoy_core::rules::NEUTRAL_FRACTION);
        let base = self.gltf_overrides.get(&key).cloned().unwrap_or_default();
        let glass = || StandardMaterial {
            base_color: srgb(palette::GLASS_BODY),
            perceptual_roughness: 0.4,
            metallic: 0.2,
            // The albedo is so dark that any ambient specular washes it to grey;
            // calibrated to the spec's west/east face colours instead.
            reflectance: 0.0,
            ..base.clone()
        };
        let glow = |color: Color, strength: f32| StandardMaterial {
            base_color: Color::BLACK,
            emissive: emission(color, strength),
            perceptual_roughness: 1.0,
            ..base.clone()
        };
        let blend = |mut m: StandardMaterial, alpha: f32| {
            m.base_color = m.base_color.with_alpha(alpha);
            m.alpha_mode = AlphaMode::Blend;
            m.double_sided = true;
            m.cull_mode = None;
            m
        };
        let edge = if variant == Variant::Spent {
            EDGE * SPENT_EDGE
        } else {
            EDGE
        };
        match key {
            MatKey::GlassBody => glass(),
            MatKey::Edge => glow(faction, if neutral { 0.6 } else { edge }),
            MatKey::Cap => glow(
                faction,
                match variant {
                    Variant::Spent => CAP * SPENT_CAP,
                    _ => CAP,
                },
            ),
            MatKey::TileTop => {
                let t = match variant {
                    Variant::Range => RANGE_TINT,
                    Variant::Selected => SELECTED_TINT,
                    _ => TILE_TINT,
                };
                StandardMaterial {
                    base_color: srgb(palette::TILE_TOP),
                    perceptual_roughness: 0.5,
                    reflectance: 0.0,
                    emissive: if neutral && variant == Variant::Normal {
                        LinearRgba::BLACK
                    } else {
                        overlay_emission(faction, t)
                    },
                    ..base.clone()
                }
            }
            MatKey::TileRim => {
                if variant == Variant::Selected {
                    glow(srgb(palette::SELECT), 1.5)
                } else if neutral {
                    // Neutral: rim #323D50, no glow.
                    StandardMaterial {
                        base_color: srgb(palette::NEUTRAL),
                        unlit: true,
                        ..base.clone()
                    }
                } else {
                    glow(faction, EDGE * 1.5)
                }
            }
            MatKey::Underglow => {
                if neutral {
                    StandardMaterial {
                        base_color: srgb(palette::NEUTRAL).with_alpha(0.0),
                        alpha_mode: AlphaMode::Blend,
                        unlit: true,
                        ..base.clone()
                    }
                } else {
                    blend(glow(faction, 1.2), 0.6)
                }
            }
            MatKey::TentFace | MatKey::TentFaceFort => {
                let alpha = if key == MatKey::TentFace { 0.07 } else { 0.09 };
                // Blended emission is multiplied by alpha: the face reads as a faint veil.
                blend(glow(faction, 1.0), alpha)
            }
            MatKey::Growth => glow(srgb(palette::GROWTH), 2.5),
            MatKey::GrowthShade | MatKey::GrowthLit => {
                let alpha = if key == MatKey::GrowthShade { 0.3 } else { 0.6 };
                // Translucent quartz facets: lit by the key light, faint self-glow.
                let m = StandardMaterial {
                    base_color: srgb(palette::GROWTH),
                    emissive: emission(srgb(palette::GROWTH), 0.15),
                    perceptual_roughness: 0.4,
                    ..base.clone()
                };
                blend(m, alpha)
            }
            MatKey::Grave => glow(srgb(palette::GRAVE), 0.8),
            MatKey::BaseDisc => glow(faction, EDGE * 0.22),
            MatKey::GroundRing => glow(faction, EDGE * 0.55),
            MatKey::FarmTop => glow(faction, CAP * 0.35),
            MatKey::OfflineOutline => glow(srgb(palette::OFFLINE_OUTLINE), 1.0),
            MatKey::Select => glow(srgb(palette::SELECT), 1.2),
            MatKey::ReadyRing => {
                // Alpha (animated 0.8 → 0) also scales the emission.
                blend(
                    glow(faction, EDGE),
                    if variant == Variant::Static { 0.5 } else { 0.8 },
                )
            }
        }
    }

    /// All cached instances of `key` with `variant`, with their tint.
    pub fn instances(
        &self,
        key: MatKey,
        variant: Variant,
    ) -> impl Iterator<Item = (Tint, &Handle<StandardMaterial>)> {
        self.cache
            .iter()
            .filter(move |((k, _, v), _)| *k == key && *v == variant)
            .map(|((_, t, _), h)| (*t, h))
    }
}

/// Emission that makes a lit `#11161F` tile top read like the canvas's tint: the
/// faction colour at `t` opacity over the tile colour, mixed in sRGB (sheet 03 draws
/// "tint 13%" as `fill-opacity: 0.13`). Lighting is calibrated so the bare top reads
/// `#11161F`, so the difference in linear space is what emission must add.
pub fn overlay_emission(faction: Color, t: f32) -> LinearRgba {
    let base = srgb(palette::TILE_TOP).to_srgba();
    let f = faction.to_srgba();
    let mixed = Srgba::rgb(
        base.red + (f.red - base.red) * t,
        base.green + (f.green - base.green) * t,
        base.blue + (f.blue - base.blue) * t,
    );
    let (m, b) = (LinearRgba::from(mixed), LinearRgba::from(base));
    LinearRgba::rgb(m.red - b.red, m.green - b.green, m.blue - b.blue)
}
