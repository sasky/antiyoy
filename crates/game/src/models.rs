//! Model library: every asset by its asset-spec.md name. Procedural placeholders
//! are built from the spec's numbers; if `assets/models/<name>.glb` exists at build
//! time it is loaded instead (glTF material names are the `MatKey` lookup keys), so
//! dropping in Blender output needs no code change.

use std::collections::HashMap;

use bevy::gltf::{Gltf, GltfMesh};
use bevy::prelude::*;

use crate::geom::*;
use crate::materials::{MatKey, MaterialLibrary, Tint, Variant};

include!(concat!(env!("OUT_DIR"), "/glb_models.rs"));

pub const TILE_R: f32 = 0.94;
pub const TILE_THICK: f32 = 0.41;
pub const TENT_APOTHEM: f32 = 2.17;
pub const TENT_CORNER: f32 = 2.51;
pub const TOWER_APEX: f32 = 4.48;
pub const FORT_APEX: f32 = 5.16;
pub const READY_RING_R0: f32 = 0.34;
pub const READY_RING_R1: f32 = 0.60;

/// Unit dimensions by strength (asset-spec.md "Units").
pub struct UnitDims {
    pub name: &'static str,
    pub half_diagonal: f32,
    pub body: f32,
    pub disc: f32,
}

pub const UNITS: [UnitDims; 4] = [
    UnitDims {
        name: "unit_1_peasant",
        half_diagonal: 0.18,
        body: 0.65,
        disc: 0.34,
    },
    UnitDims {
        name: "unit_2_spearman",
        half_diagonal: 0.20,
        body: 1.00,
        disc: 0.36,
    },
    UnitDims {
        name: "unit_3_baron",
        half_diagonal: 0.22,
        body: 1.75,
        disc: 0.38,
    },
    UnitDims {
        name: "unit_4_knight",
        half_diagonal: 0.24,
        body: 2.00,
        disc: 0.42,
    },
];

pub const NAMES: [&str; 25] = [
    "tile_hex",
    "unit_1_peasant",
    "unit_2_spearman",
    "unit_3_baron",
    "unit_4_knight",
    "bld_town",
    "bld_farm",
    "bld_tower",
    "bld_fortress",
    "tent_face",
    "tent_face_fort",
    "tent_edge",
    "tent_base",
    "tent_base_dashed",
    "tent_offline",
    "tent_offline_fort",
    "tent_crystal",
    "tent_crystal_fort",
    "fx_ready_ring",
    "fx_select_ring",
    "fx_attack_hex",
    "nat_pine",
    "nat_palm",
    "nat_grave",
    "fx_ready_ring_static",
];

fn build(name: &str) -> Geo {
    use MatKey::*;
    let mut g = Geo::new();
    match name {
        "tile_hex" => {
            // Hex prism, circumradius 0.94, 0.41 thick, top face at 0.
            let ring = hex_corners(TILE_R, 0.0);
            g.prism(&ring, -TILE_THICK, 0.0, GlassBody, Some(TileTop), false);
            // Top rim: 0.02 strip, M_Edge × 1.5.
            let inner = hex_corners(TILE_R - 0.02 / (30f32.to_radians().cos()), 0.002);
            g.band(&hex_corners(TILE_R, 0.002), &inner, TileRim);
            // Lower front rim (the three south-facing sides): M_Underglow strip.
            let lo = hex_corners(TILE_R + 0.004, -TILE_THICK);
            let hi = hex_corners(TILE_R + 0.004, -TILE_THICK + 0.05);
            for k in [3, 4, 5] {
                let j = (k + 1) % 6;
                let out = (lo[k] + lo[j]).normalize_or_zero() * Vec3::new(1.0, 0.0, 1.0);
                g.poly_facing(Underglow, &[lo[k], lo[j], hi[j], hi[k]], out);
            }
        }
        n if n.starts_with("unit_") => {
            let d = UNITS.iter().find(|u| u.name == n).unwrap();
            let body = diamond(0.0, 0.0, d.half_diagonal, 0.0);
            g.prism(&body, 0.0, d.body, GlassBody, Some(Cap), false);
            // Front (south) vertical edge strip.
            let hd = d.half_diagonal + 0.006;
            g.rod(p(0.0, -hd, 0.0), p(0.0, -hd, d.body), 0.012, Edge);
            g.disc(d.disc, 0.004, 32, BaseDisc);
            match n {
                "unit_2_spearman" => g.octahedron(p(0.0, 0.0, 1.22), 0.10, 0.18, Cap),
                "unit_3_baron" => g.ring(0.0, 0.0, 0.38, 0.85, 0.02, 32, Edge),
                "unit_4_knight" => {
                    g.ring(0.0, 0.0, 0.42, 0.70, 0.02, 32, Edge);
                    g.ring(0.0, 0.0, 0.32, 1.35, 0.02, 32, Edge);
                    g.octahedron(p(0.0, 0.0, 2.40), 0.14, 0.22, Cap);
                }
                _ => {}
            }
        }
        "bld_town" => {
            for (h, x, n) in [(1.05, 0.0, 0.23), (0.70, -0.24, -0.10), (0.50, 0.24, -0.13)] {
                g.prism(
                    &diamond(x, n, 0.16, 0.0),
                    0.0,
                    h,
                    GlassBody,
                    Some(Edge),
                    false,
                );
                g.rod(p(x, n - 0.166, 0.0), p(x, n - 0.166, h), 0.01, Edge);
            }
            g.rod(p(0.0, 0.23, 1.18), p(0.0, 0.23, 1.55), 0.015, Edge);
            g.octahedron(p(0.0, 0.23, 1.61), 0.06, 0.06, Cap);
            g.annulus(0.52, 0.56, 0.004, 48, GroundRing);
        }
        "bld_farm" => {
            for (x, n) in [(0.0, 0.25), (0.25, 0.0), (0.0, -0.25), (-0.25, 0.0)] {
                g.prism(
                    &diamond(x, n, 0.20, 0.0),
                    0.02,
                    0.08,
                    GlassBody,
                    Some(FarmTop),
                    false,
                );
                g.strip(
                    p(x - 0.17, n, 0.082),
                    p(x + 0.17, n, 0.082),
                    0.025,
                    Vec3::Y,
                    Edge,
                );
            }
        }
        "bld_tower" | "bld_fortress" => {
            let (r0, h0, r1, h1, apex, crystal_hh) = if name == "bld_tower" {
                (0.39, 0.16, 0.22, 2.34, TOWER_APEX, 0.35)
            } else {
                (0.48, 1.09, 0.30, 1.79, FORT_APEX, 0.41)
            };
            g.prism(&hex_corners(r0, 0.0), 0.0, h0, GlassBody, Some(Edge), false);
            g.prism(&hex_corners(r1, 0.0), h0, h1, GlassBody, Some(Cap), false);
            for deg in [240.0, 300.0] {
                g.rod(
                    polar(r1 + 0.005, deg, h0),
                    polar(r1 + 0.005, deg, h1),
                    0.01,
                    Edge,
                );
                g.rod(
                    polar(r0 + 0.005, deg, 0.0),
                    polar(r0 + 0.005, deg, h0),
                    0.01,
                    Edge,
                );
            }
            g.rod(p(0.0, 0.0, h1), p(0.0, 0.0, apex - crystal_hh), 0.02, Edge);
        }
        "tent_face" | "tent_face_fort" => {
            // One triangle, pivot at the apex, over neighbour N; instanced ×6.
            let (h, ribs, key) = if name == "tent_face" {
                (TOWER_APEX, &[0.5][..], TentFace)
            } else {
                (FORT_APEX, &[0.5, 0.75][..], TentFaceFort)
            };
            let (a, b) = (polar(TENT_CORNER, 60.0, -h), polar(TENT_CORNER, 120.0, -h));
            let normal = (b - a).cross(Vec3::ZERO - a).normalize();
            let normal = if normal.z > 0.0 { -normal } else { normal }; // outward = north (−Z)
            g.tri_facing(key, Vec3::ZERO, a, b, normal);
            for &t in ribs {
                g.strip(
                    a * t + normal * 0.004,
                    b * t + normal * 0.004,
                    0.025,
                    normal,
                    Edge,
                );
            }
        }
        "tent_offline" | "tent_offline_fort" => {
            // Dashed outline: the face triangle inset to 80% about its centroid.
            let h = if name == "tent_offline" {
                TOWER_APEX
            } else {
                FORT_APEX
            };
            let tri = [
                Vec3::ZERO,
                polar(TENT_CORNER, 60.0, -h),
                polar(TENT_CORNER, 120.0, -h),
            ];
            let c = (tri[0] + tri[1] + tri[2]) / 3.0;
            let mut normal = (tri[1] - tri[0]).cross(tri[2] - tri[0]).normalize();
            if normal.z > 0.0 {
                normal = -normal;
            }
            let inset: Vec<Vec3> = tri
                .iter()
                .map(|v| c + (*v - c) * 0.8 + normal * 0.004)
                .collect();
            g.dashed_outline(&inset, 0.03, 0.16, 0.10, normal, OfflineOutline);
        }
        "tent_edge" => g.rod(Vec3::ZERO, Vec3::Y, 0.015, Edge),
        "tent_base" => g.rod(
            p(-TENT_CORNER / 2.0, 0.0, 0.0),
            p(TENT_CORNER / 2.0, 0.0, 0.0),
            0.012,
            Edge,
        ),
        "tent_base_dashed" => g.dashed_rod(
            p(-TENT_CORNER / 2.0, 0.0, 0.0),
            p(TENT_CORNER / 2.0, 0.0, 0.0),
            0.012,
            0.14,
            0.09,
            Edge,
        ),
        "tent_crystal" | "tent_crystal_fort" => {
            if name == "tent_crystal" {
                g.octahedron(Vec3::ZERO, 0.15, 0.35, Cap);
                g.polyline(&hex_corners(0.28, 0.0), 0.015, true, Cap, None);
            } else {
                g.octahedron(Vec3::ZERO, 0.20, 0.41, Cap);
                g.polyline(&hex_corners(0.35, 0.0), 0.015, true, Cap, None);
                g.polyline(
                    &hex_corners(0.48, 0.0),
                    0.012,
                    true,
                    Cap,
                    Some((0.08, 0.06)),
                );
            }
        }
        "fx_ready_ring" => g.annulus(0.94, 1.0, 0.006, 48, ReadyRing),
        "fx_ready_ring_static" => g.annulus(0.47, 0.50, 0.006, 48, ReadyRing),
        "fx_select_ring" => g.dashed_annulus(0.575, 0.605, 0.008, 24, 0.6, Select),
        "fx_attack_hex" => g.dashed_outline(
            &hex_corners(TILE_R * 0.75, 0.01),
            0.035,
            0.14,
            0.09,
            Vec3::Y,
            Select,
        ),
        "nat_pine" => {
            for (h, hd, x, n) in [
                (1.20, 0.12, 0.0, 0.0),
                (0.75, 0.10, -0.26, -0.13),
                (0.55, 0.09, 0.24, -0.20),
            ] {
                let base = diamond(x, n, hd, 0.0);
                let apex = p(x, n, h);
                g.shaded_pyramid(&base, apex, GrowthShade, GrowthLit);
                for v in &base {
                    g.rod(*v, apex, 0.008, Growth);
                }
                g.polyline(&base, 0.008, true, Growth, None);
            }
        }
        "nat_palm" => {
            g.rod(p(0.0, 0.0, 0.0), p(0.0, 0.0, 0.72 - 0.085), 0.02, Growth);
            for (h, x) in [(0.72, 0.0), (0.47, -0.22), (0.37, 0.22)] {
                let e = 0.085;
                let sq = [
                    p(x - e, -e, 0.0),
                    p(x + e, -e, 0.0),
                    p(x + e, e, 0.0),
                    p(x - e, e, 0.0),
                ];
                let lo: Vec<Vec3> = sq.iter().map(|v| *v + Vec3::Y * (h - e)).collect();
                let hi: Vec<Vec3> = sq.iter().map(|v| *v + Vec3::Y * (h + e)).collect();
                let c = p(x, 0.0, h);
                for i in 0..4 {
                    let j = (i + 1) % 4;
                    let face = [lo[i], lo[j], hi[j], hi[i]];
                    let lit = (face[0] + face[1]).x / 2.0 > c.x + 1e-4;
                    g.poly_out(if lit { GrowthLit } else { GrowthShade }, &face, c);
                    g.rod(lo[i], hi[i], 0.007, Growth);
                }
                g.poly_out(GrowthLit, &hi, c);
                g.polyline(&lo, 0.007, true, Growth, None);
                g.polyline(&hi, 0.007, true, Growth, None);
                if x != 0.0 {
                    g.rod(
                        p(0.0, 0.0, h - 0.12),
                        p(x - x.signum() * e, 0.0, h - 0.03),
                        0.012,
                        Growth,
                    );
                }
            }
        }
        "nat_grave" => {
            let (hd, h) = (0.18, 0.65);
            let lo = diamond(0.0, 0.0, hd, 0.0);
            let hi = diamond(0.0, 0.0, hd, h);
            let dash = Some((0.06, 0.045));
            g.polyline(&lo, 0.008, true, Grave, dash);
            g.polyline(&hi, 0.008, true, Grave, dash);
            for i in 0..4 {
                g.dashed_rod(lo[i], hi[i], 0.008, 0.06, 0.045, Grave);
            }
            // Small X on the east (south-east, camera-facing) face: lo[3]→lo[0] side.
            let (a, b) = (lo[3], lo[0]);
            let mid = (a + b) / 2.0;
            let out = Vec3::new(0.5, 0.0, 0.5).normalize() * 0.01;
            let along = (b - a).normalize() * 0.07;
            let c = mid + Vec3::Y * (h * 0.55) + out;
            g.rod(
                c - along - Vec3::Y * 0.07,
                c + along + Vec3::Y * 0.07,
                0.008,
                Grave,
            );
            g.rod(
                c - along + Vec3::Y * 0.07,
                c + along - Vec3::Y * 0.07,
                0.008,
                Grave,
            );
        }
        other => panic!("unknown model {other}"),
    }
    g
}

pub struct Model {
    pub parts: Vec<(MatKey, Handle<Mesh>)>,
}

#[derive(Resource)]
pub struct ModelLibrary {
    models: HashMap<&'static str, Model>,
    pending: Vec<(&'static str, Handle<Gltf>)>,
    /// Bumped when a .glb replaces a placeholder, so the board respawns pieces.
    pub version: u64,
    loaded: usize,
    summarised: bool,
}

/// `ANTIYOY_PLACEHOLDERS=1` (native) or `?placeholders` (web) skips the .glb files.
fn placeholders_forced() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        web_sys::window()
            .and_then(|w| w.location().search().ok())
            .is_some_and(|q| q.contains("placeholders"))
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::env::var("ANTIYOY_PLACEHOLDERS").is_ok_and(|v| v != "0")
    }
}

impl ModelLibrary {
    pub fn get(&self, name: &str) -> &Model {
        self.models
            .get(name)
            .unwrap_or_else(|| panic!("model {name}"))
    }
}

/// A spawned part of a model; remembers its material key so state changes can
/// swap materials without respawning.
#[derive(Component, Clone, Copy)]
pub struct Part(pub MatKey);

/// Spawn `name` as a parent entity with one child per material part. `variant`
/// picks each part's material variant, or `None` to leave the part out.
#[allow(clippy::too_many_arguments)]
pub fn spawn_model(
    commands: &mut Commands,
    lib: &ModelLibrary,
    mats: &mut MaterialLibrary,
    assets: &mut Assets<StandardMaterial>,
    name: &str,
    tint: Tint,
    transform: Transform,
    variant: impl Fn(MatKey) -> Option<Variant>,
) -> Entity {
    let parent = commands.spawn((transform, Visibility::default())).id();
    for (key, mesh) in &lib.get(name).parts {
        let Some(v) = variant(*key) else { continue };
        let material = mats.get(assets, *key, tint, v);
        let child = commands
            .spawn((Mesh3d(mesh.clone()), MeshMaterial3d(material), Part(*key)))
            .id();
        commands.entity(parent).add_child(child);
    }
    parent
}

pub fn setup_models(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    server: Res<AssetServer>,
) {
    let mut models = HashMap::new();
    for name in NAMES {
        let parts = build(name)
            .into_meshes()
            .into_iter()
            .map(|(k, m)| (k, meshes.add(m)))
            .collect();
        models.insert(name, Model { parts });
    }
    let pending = if placeholders_forced() {
        Vec::new()
    } else {
        GLB_MODELS
            .iter()
            .filter_map(|n| NAMES.iter().find(|m| *m == n))
            .map(|&n| (n, server.load(format!("models/{n}.glb"))))
            .collect()
    };
    commands.insert_resource(ModelLibrary {
        models,
        pending,
        version: 0,
        loaded: 0,
        summarised: false,
    });
}

impl ModelLibrary {
    /// The `.glb` files not yet swapped in (loading, or failed).
    pub fn pending_handles(&self) -> impl Iterator<Item = &Handle<Gltf>> {
        self.pending.iter().map(|(_, h)| h)
    }

    /// Every model as its procedural placeholder, nothing pending (tests that spawn the
    /// board without an asset server).
    #[cfg(test)]
    pub fn placeholders(meshes: &mut Assets<Mesh>) -> Self {
        let models = NAMES
            .iter()
            .map(|&name| {
                let parts = build(name)
                    .into_meshes()
                    .into_iter()
                    .map(|(k, m)| (k, meshes.add(m)))
                    .collect();
                (name, Model { parts })
            })
            .collect();
        Self {
            models,
            ..Self::empty()
        }
    }

    /// No models and nothing pending (tests of systems that only read the library).
    #[cfg(test)]
    pub fn empty() -> Self {
        Self {
            models: HashMap::new(),
            pending: Vec::new(),
            version: 0,
            loaded: 0,
            summarised: true,
        }
    }
}

/// Swap in loaded glTF meshes. Each primitive's material name picks its `MatKey`;
/// primitives with unknown material names keep `M_GlassBody`.
pub fn load_gltf_models(
    mut lib: ResMut<ModelLibrary>,
    gltfs: Res<Assets<Gltf>>,
    gltf_meshes: Res<Assets<GltfMesh>>,
) {
    if lib.pending.is_empty() {
        if !lib.summarised {
            lib.summarised = true;
            info!(
                "models: {} glb loaded, {} placeholders",
                lib.loaded,
                NAMES.len() - lib.loaded
            );
        }
        return;
    }
    let mut done = Vec::new();
    for (i, (name, handle)) in lib.pending.iter().enumerate() {
        let Some(gltf) = gltfs.get(handle) else {
            continue;
        };
        let mesh = gltf.named_meshes.get(*name).or(gltf.meshes.first());
        let Some(gm) = mesh.and_then(|h| gltf_meshes.get(h)) else {
            continue;
        };
        let parts = gm
            .primitives
            .iter()
            .map(|prim| {
                let named = prim
                    .material
                    .as_ref()
                    .and_then(|m| gltf.named_materials.iter().find(|(_, h)| h.id() == m.id()))
                    .map(|(n, _)| n);
                if prim.material.is_some() && named.is_none() {
                    warn!("unnamed material in models/{name}.glb");
                }
                let key = named
                    .and_then(|n| {
                        let k = MatKey::from_spec_name(n);
                        if k.is_none() {
                            warn!("unknown material {n} in models/{name}.glb");
                        }
                        k
                    })
                    .unwrap_or(MatKey::GlassBody);
                (key, prim.mesh.clone())
            })
            .collect();
        done.push((i, *name, parts));
    }
    for (i, name, parts) in done.into_iter().rev() {
        lib.pending.remove(i);
        lib.models.insert(name, Model { parts });
        lib.version += 1;
        lib.loaded += 1;
        info!("loaded models/{name}.glb");
    }
}
