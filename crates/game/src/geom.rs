//! Procedural geometry for the placeholder meshes. Everything is built in the
//! spec's frame — `p(x, north, up)` — and converted to Bevy (east +X, north −Z,
//! up +Y). Triangles are flat-shaded; each convex piece is oriented away from its
//! own centre, so winding never decides which faces show.

use std::collections::BTreeMap;
use std::f32::consts::TAU;

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Mesh, PrimitiveTopology};
use bevy::prelude::*;

use crate::materials::MatKey;

/// Spec coordinates (east, north, up) → Bevy world.
pub fn p(x: f32, north: f32, up: f32) -> Vec3 {
    Vec3::new(x, up, -north)
}

/// Point on a horizontal circle of radius `r` at plan angle `deg` (0° = east,
/// counter-clockwise, 90° = north).
pub fn polar(r: f32, deg: f32, up: f32) -> Vec3 {
    let a = deg.to_radians();
    p(r * a.cos(), r * a.sin(), up)
}

/// Flat-top hexagon corners (0°, 60°, … — east corner first) of circumradius `r`.
pub fn hex_corners(r: f32, up: f32) -> Vec<Vec3> {
    (0..6).map(|k| polar(r, 60.0 * k as f32, up)).collect()
}

/// Square rotated 45° (a diamond in plan) with half-diagonal `hd`, centred at (cx, cn).
pub fn diamond(cx: f32, cn: f32, hd: f32, up: f32) -> Vec<Vec3> {
    vec![
        p(cx + hd, cn, up),
        p(cx, cn + hd, up),
        p(cx - hd, cn, up),
        p(cx, cn - hd, up),
    ]
}

#[derive(Default)]
pub struct Geo {
    parts: BTreeMap<MatKeyOrd, Vec<[f32; 3]>>,
}

/// `MatKey` ordered by declaration (for deterministic primitive order).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct MatKeyOrd(usize);

fn ord(k: MatKey) -> MatKeyOrd {
    MatKeyOrd(
        crate::materials::ALL_KEYS
            .iter()
            .position(|&x| x == k)
            .unwrap(),
    )
}

impl Geo {
    pub fn new() -> Self {
        Self::default()
    }

    fn push(&mut self, key: MatKey, a: Vec3, b: Vec3, c: Vec3) {
        let v = self.parts.entry(ord(key)).or_default();
        v.extend([a.to_array(), b.to_array(), c.to_array()]);
    }

    /// Triangle whose normal points away from `centre`.
    pub fn tri_out(&mut self, key: MatKey, a: Vec3, b: Vec3, c: Vec3, centre: Vec3) {
        let n = (b - a).cross(c - a);
        if n.dot((a + b + c) / 3.0 - centre) < 0.0 {
            self.push(key, a, c, b)
        } else {
            self.push(key, a, b, c)
        }
    }

    /// Triangle whose normal points along `dir`.
    pub fn tri_facing(&mut self, key: MatKey, a: Vec3, b: Vec3, c: Vec3, dir: Vec3) {
        let n = (b - a).cross(c - a);
        if n.dot(dir) < 0.0 {
            self.push(key, a, c, b)
        } else {
            self.push(key, a, b, c)
        }
    }

    /// Convex polygon (fan) facing away from `centre`.
    pub fn poly_out(&mut self, key: MatKey, pts: &[Vec3], centre: Vec3) {
        for i in 1..pts.len() - 1 {
            self.tri_out(key, pts[0], pts[i], pts[i + 1], centre);
        }
    }

    pub fn poly_facing(&mut self, key: MatKey, pts: &[Vec3], dir: Vec3) {
        for i in 1..pts.len() - 1 {
            self.tri_facing(key, pts[0], pts[i], pts[i + 1], dir);
        }
    }

    /// Vertical prism over a convex plan polygon given at height 0 (only x/z used),
    /// from `y0` to `y1`. `top` gets its own material (e.g. a unit cap).
    pub fn prism(
        &mut self,
        ring: &[Vec3],
        y0: f32,
        y1: f32,
        side: MatKey,
        top: Option<MatKey>,
        bottom: bool,
    ) {
        let lo: Vec<Vec3> = ring.iter().map(|v| Vec3::new(v.x, y0, v.z)).collect();
        let hi: Vec<Vec3> = ring.iter().map(|v| Vec3::new(v.x, y1, v.z)).collect();
        let c = (lo.iter().sum::<Vec3>() + hi.iter().sum::<Vec3>()) / (2 * ring.len()) as f32;
        for i in 0..ring.len() {
            let j = (i + 1) % ring.len();
            self.poly_out(side, &[lo[i], lo[j], hi[j], hi[i]], c);
        }
        if let Some(t) = top {
            self.poly_out(t, &hi, c);
        }
        if bottom {
            self.poly_out(side, &lo, c);
        }
    }

    /// Pyramid with its facets split by lighting side: east-facing facets get
    /// `lit`, the rest `shade` (M_Growth facets 0.6 / 0.3).
    pub fn shaded_pyramid(&mut self, ring: &[Vec3], apex: Vec3, shade: MatKey, lit: MatKey) {
        let c = (ring.iter().sum::<Vec3>() / ring.len() as f32 + apex) / 2.0;
        for i in 0..ring.len() {
            let j = (i + 1) % ring.len();
            let mid = (ring[i] + ring[j] + apex) / 3.0;
            let key = if mid.x - c.x > 1e-4 { lit } else { shade };
            self.tri_out(key, ring[i], ring[j], apex, c);
        }
    }

    /// Octahedron (a crystal/tip) centred at `c`.
    pub fn octahedron(&mut self, c: Vec3, half_width: f32, half_height: f32, key: MatKey) {
        let top = c + Vec3::Y * half_height;
        let bot = c - Vec3::Y * half_height;
        let ring = diamond(c.x, -c.z, half_width, c.y);
        for i in 0..4 {
            let j = (i + 1) % 4;
            self.tri_out(key, ring[i], ring[j], top, c);
            self.tri_out(key, ring[i], ring[j], bot, c);
        }
    }

    /// Square-section beam from `a` to `b` of half-thickness `r` (edges, rods, tubes).
    pub fn rod(&mut self, a: Vec3, b: Vec3, r: f32, key: MatKey) {
        let d = (b - a).normalize_or_zero();
        if d == Vec3::ZERO {
            return;
        }
        let helper = if d.y.abs() > 0.9 { Vec3::X } else { Vec3::Y };
        let u = d.cross(helper).normalize() * r;
        let v = d.cross(u).normalize() * r;
        let corners = [u + v, -u + v, -u - v, u - v];
        let ra: Vec<Vec3> = corners.iter().map(|o| a + *o).collect();
        let rb: Vec<Vec3> = corners.iter().map(|o| b + *o).collect();
        let c = (a + b) / 2.0;
        for i in 0..4 {
            let j = (i + 1) % 4;
            self.poly_out(key, &[ra[i], ra[j], rb[j], rb[i]], c);
        }
        self.poly_out(key, &ra, c);
        self.poly_out(key, &rb, c);
    }

    /// Dashed beam: dashes of `dash` length separated by `gap`.
    pub fn dashed_rod(&mut self, a: Vec3, b: Vec3, r: f32, dash: f32, gap: f32, key: MatKey) {
        let len = a.distance(b);
        let d = (b - a) / len;
        let mut t = 0.0;
        while t < len {
            let e = (t + dash).min(len);
            self.rod(a + d * t, a + d * e, r, key);
            t += dash + gap;
        }
    }

    /// Polyline of beams through `pts` (closed if `closed`).
    pub fn polyline(
        &mut self,
        pts: &[Vec3],
        r: f32,
        closed: bool,
        key: MatKey,
        dashed: Option<(f32, f32)>,
    ) {
        let n = pts.len();
        let segs = if closed { n } else { n - 1 };
        for i in 0..segs {
            let (a, b) = (pts[i], pts[(i + 1) % n]);
            match dashed {
                Some((dash, gap)) => self.dashed_rod(a, b, r, dash, gap, key),
                None => self.rod(a, b, r, key),
            }
        }
    }

    /// Horizontal ring (a torus approximated by beams) of radius `radius` at height `up`.
    #[allow(clippy::too_many_arguments)]
    pub fn ring(
        &mut self,
        cx: f32,
        cn: f32,
        radius: f32,
        up: f32,
        tube: f32,
        segments: usize,
        key: MatKey,
    ) {
        let pts: Vec<Vec3> = (0..segments)
            .map(|i| {
                let a = TAU * i as f32 / segments as f32;
                p(cx + radius * a.cos(), cn + radius * a.sin(), up)
            })
            .collect();
        self.polyline(&pts, tube, true, key, None);
    }

    /// Flat annulus lying on a horizontal plane, facing up.
    pub fn annulus(&mut self, r_in: f32, r_out: f32, up: f32, segments: usize, key: MatKey) {
        for i in 0..segments {
            let a0 = 360.0 * i as f32 / segments as f32;
            let a1 = 360.0 * (i + 1) as f32 / segments as f32;
            let q = [
                polar(r_in, a0, up),
                polar(r_out, a0, up),
                polar(r_out, a1, up),
                polar(r_in, a1, up),
            ];
            self.poly_facing(key, &q, Vec3::Y);
        }
    }

    /// Dashed flat annulus (dash count `dashes`, dash fraction `fill`).
    pub fn dashed_annulus(
        &mut self,
        r_in: f32,
        r_out: f32,
        up: f32,
        dashes: usize,
        fill: f32,
        key: MatKey,
    ) {
        let step = 360.0 / dashes as f32;
        for i in 0..dashes {
            let a0 = step * i as f32;
            let sub = 4;
            for s in 0..sub {
                let b0 = a0 + step * fill * s as f32 / sub as f32;
                let b1 = a0 + step * fill * (s + 1) as f32 / sub as f32;
                let q = [
                    polar(r_in, b0, up),
                    polar(r_out, b0, up),
                    polar(r_out, b1, up),
                    polar(r_in, b1, up),
                ];
                self.poly_facing(key, &q, Vec3::Y);
            }
        }
    }

    /// Flat disc facing up.
    pub fn disc(&mut self, r: f32, up: f32, segments: usize, key: MatKey) {
        let pts: Vec<Vec3> = (0..segments)
            .map(|i| polar(r, 360.0 * i as f32 / segments as f32, up))
            .collect();
        self.poly_facing(key, &pts, Vec3::Y);
    }

    /// Flat band between two concentric similar polygons (e.g. a hex rim), facing up.
    pub fn band(&mut self, outer: &[Vec3], inner: &[Vec3], key: MatKey) {
        let n = outer.len();
        for i in 0..n {
            let j = (i + 1) % n;
            self.poly_facing(key, &[inner[i], outer[i], outer[j], inner[j]], Vec3::Y);
        }
    }

    /// Dashed outline of a closed polygon as flat strips facing `normal`.
    pub fn dashed_outline(
        &mut self,
        pts: &[Vec3],
        width: f32,
        dash: f32,
        gap: f32,
        normal: Vec3,
        key: MatKey,
    ) {
        let n = pts.len();
        for i in 0..n {
            let (a, b) = (pts[i], pts[(i + 1) % n]);
            let len = a.distance(b);
            let d = (b - a) / len;
            let side = normal.cross(d).normalize() * (width / 2.0);
            let mut t = 0.0;
            while t < len {
                let e = (t + dash).min(len);
                let (s, f) = (a + d * t, a + d * e);
                self.poly_facing(key, &[s - side, f - side, f + side, s + side], normal);
                t += dash + gap;
            }
        }
    }

    /// Thin flat strip between `a` and `b` facing `normal` (ribs, stripes).
    pub fn strip(&mut self, a: Vec3, b: Vec3, width: f32, normal: Vec3, key: MatKey) {
        let d = (b - a).normalize();
        let side = normal.cross(d).normalize() * (width / 2.0);
        self.poly_facing(key, &[a - side, b - side, b + side, a + side], normal);
    }

    /// One mesh per material, flat-shaded.
    pub fn into_meshes(self) -> Vec<(MatKey, Mesh)> {
        self.parts
            .into_iter()
            .map(|(k, verts)| {
                let mut mesh = Mesh::new(
                    PrimitiveTopology::TriangleList,
                    RenderAssetUsages::RENDER_WORLD,
                )
                .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, verts);
                mesh.compute_flat_normals();
                (crate::materials::ALL_KEYS[k.0], mesh)
            })
            .collect()
    }
}

pub const SQRT3: f32 = 1.732_050_8;
