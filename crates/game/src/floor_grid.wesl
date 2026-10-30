// Floor grid (docs/decisions.md V8): a faint hex lattice at board pitch on a plane
// under the tiles, unlit, fading to 0 at a horizon line. Uniforms only (WebGL2).
//
// WESL, not WGSL: Bevy 0.20 hands `.wgsl` sources to the device as-is (no import
// resolution); only `.wesl` resolves `import bevy_pbr::...`.

import bevy_pbr::render::{
    mesh_view_bindings::view,
    forward_io::VertexOutput,
    utils::coords_to_viewport_uv,
};

struct FloorParams {
    // Linear rgb + alpha at the bottom edge of the frame.
    color: vec4<f32>,
    // Viewport-uv y (0 = top) where the grid has faded to 0.
    horizon: f32,
    // Line width in world units.
    line_width: f32,
    _pad: vec2<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> params: FloorParams;

// Hex circumradius 1: apothem √3/2. Centres at (1.5·q, √3·(r + q/2)) in (east, north)
// form two rectangular grids with period (3, √3), the second offset by half a period.
const APOTHEM: f32 = 0.8660254;
const PERIOD: vec2<f32> = vec2<f32>(3.0, 1.7320508);

// Offset of `p` from the nearest point of the grid `k·PERIOD`.
fn grid_offset(p: vec2<f32>) -> vec2<f32> {
    let s = p + 0.5 * PERIOD;
    return s - PERIOD * floor(s / PERIOD) - 0.5 * PERIOD;
}

// Distance from `p` (east, north) to the nearest edge of the hex containing it:
// apothem minus the hex norm of the offset from that hex's centre.
fn edge_distance(p: vec2<f32>) -> f32 {
    let a = grid_offset(p);
    let b = grid_offset(p - 0.5 * PERIOD);
    // The nearer centre is the containing hex; arithmetic pick, no vector bools.
    let pick_a = step(dot(a, a), dot(b, b));
    let o = abs(mix(b, a, pick_a));
    // Edge normals N (0, 1) and NE/SE (√3/2, ±1/2); with |x|, |y| the SE term never wins.
    let h = max(o.y, APOTHEM * o.x + 0.5 * o.y);
    return APOTHEM - h;
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let p = vec2<f32>(in.world_position.x, -in.world_position.z);
    let d = edge_distance(p);
    // Derivative first, in uniform control flow (there is no branch in this shader).
    let fw = max(fwidth(d), 1e-4);
    let half_width = 0.5 * params.line_width;
    let mask = 1.0 - smoothstep(half_width - fw, half_width + fw, d);
    let v = coords_to_viewport_uv(in.position.xy, view.viewport).y;
    let fade = clamp((v - params.horizon) / (1.0 - params.horizon), 0.0, 1.0);
    return vec4<f32>(params.color.rgb, params.color.a * fade * mask);
}
