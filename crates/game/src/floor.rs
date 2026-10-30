//! Floor grid (asset-spec "Camera & rendering", docs/decisions.md V8): a faint hex
//! lattice at board pitch on one large quad just under the tile bases, drawn by an
//! unlit material in the player's colour and fading out towards the top of the frame.

use bevy::asset::embedded_asset;
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::ShaderRef;

use crate::camera::CameraRig;
use crate::models::TILE_THICK;
use crate::palette::{self, FLOOR_ALPHA, FLOOR_HORIZON, FLOOR_LINE};

/// Side of the floor quad in world units; it follows the camera target.
const FLOOR_SIZE: f32 = 400.0;
/// Just under the tile bases.
const FLOOR_Y: f32 = -TILE_THICK - 0.01;

#[derive(Clone, Copy, Debug, Default, ShaderType)]
pub struct FloorParams {
    /// Linear rgb + alpha at the bottom edge of the frame.
    pub color: Vec4,
    /// Viewport-uv y (0 = top) where the grid has faded to 0.
    pub horizon: f32,
    /// Line width in world units.
    pub line_width: f32,
    pub _pad: Vec2,
}

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub struct FloorGridMaterial {
    #[uniform(0)]
    pub params: FloorParams,
}

impl Material for FloorGridMaterial {
    fn fragment_shader() -> ShaderRef {
        "embedded://antiyoy_game/floor_grid.wesl".into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Blend
    }

    /// Sort behind every other transparent item: the quad's centre says little about
    /// where its pixels are, and tent faces and underglow must blend over it.
    fn depth_bias(&self) -> f32 {
        -1.0e4
    }
}

/// Marker for the floor quad.
#[derive(Component)]
pub struct FloorGrid;

pub struct FloorPlugin;

impl Plugin for FloorPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "floor_grid.wesl");
        app.add_plugins(MaterialPlugin::<FloorGridMaterial>::default());
    }
}

/// The linear colour that, alpha-blended at `alpha` over the void, lands on the sRGB
/// mix `void + alpha × (color − void)`, i.e. "`color` at `alpha` opacity" as the spec
/// and the canvas mean it. Blending happens in linear light (HDR target), where the
/// plain slot colour at 12% would read about 2.5× brighter than that.
fn blend_over_void(color: Srgba, alpha: f32) -> LinearRgba {
    let void = palette::srgb(palette::VOID).to_srgba();
    let target = LinearRgba::from(void.mix(&color, alpha));
    let void = LinearRgba::from(void);
    let solve = |t: f32, v: f32| (t - v * (1.0 - alpha)) / alpha;
    LinearRgba::new(
        solve(target.red, void.red),
        solve(target.green, void.green),
        solve(target.blue, void.blue),
        alpha,
    )
}

fn floor_params() -> FloorParams {
    let player = palette::fraction_color(0).to_srgba();
    FloorParams {
        color: blend_over_void(player, FLOOR_ALPHA).to_vec4(),
        horizon: FLOOR_HORIZON,
        line_width: FLOOR_LINE,
        _pad: Vec2::ZERO,
    }
}

/// Startup, after `setup_camera` (needs the rig): the floor quad, on layer 0 with the
/// board, under the camera target.
pub fn spawn_floor(
    mut commands: Commands,
    rig: Res<CameraRig>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<FloorGridMaterial>>,
) {
    commands.spawn((
        Mesh3d(meshes.add(Plane3d::default().mesh().size(FLOOR_SIZE, FLOOR_SIZE))),
        MeshMaterial3d(materials.add(FloorGridMaterial {
            params: floor_params(),
        })),
        Transform::from_xyz(rig.target.x, FLOOR_Y, -rig.target.y),
        FloorGrid,
    ));
}

/// Keeps the quad under the camera target. Writes only when the rig changed, so it
/// never causes a redraw of its own.
pub fn follow_camera(rig: Res<CameraRig>, mut floor: Query<&mut Transform, With<FloorGrid>>) {
    if !rig.is_changed() {
        return;
    }
    for mut tf in &mut floor {
        tf.translation.x = rig.target.x;
        tf.translation.z = -rig.target.y;
    }
}

/// The shader's fade, kept here for the test and docs/decisions.md V8: 0 above the
/// horizon, rising linearly to 1 at the bottom edge (`v` = viewport-uv y, 0 = top).
#[cfg(test)]
fn fade(v: f32) -> f32 {
    ((v - FLOOR_HORIZON) / (1.0 - FLOOR_HORIZON)).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fade_is_zero_above_the_horizon_and_full_at_the_bottom() {
        assert_eq!(fade(0.0), 0.0);
        assert_eq!(fade(0.45), 0.0);
        assert!((fade(0.725) - 0.5).abs() < 0.01, "{}", fade(0.725));
        assert_eq!(fade(1.0), 1.0);
    }

    #[test]
    fn floor_colour_over_the_void_is_the_srgb_mix() {
        // asset-spec: grid lines in the player colour at 6–12% over the void.
        let player = palette::fraction_color(0).to_srgba();
        let c = blend_over_void(player, FLOOR_ALPHA);
        let void = LinearRgba::from(palette::srgb(palette::VOID));
        let a = c.alpha;
        let out = Srgba::from(LinearRgba::rgb(
            void.red * (1.0 - a) + c.red * a,
            void.green * (1.0 - a) + c.green * a,
            void.blue * (1.0 - a) + c.blue * a,
        ));
        let want = palette::srgb(palette::VOID).to_srgba().mix(&player, 0.12);
        for (got, want) in [
            (out.red, want.red),
            (out.green, want.green),
            (out.blue, want.blue),
        ] {
            assert!((got - want).abs() * 255.0 < 0.5, "{got} vs {want}");
        }
        // Far below the bloom threshold (1.3).
        assert!(c.red.max(c.green).max(c.blue) < 1.0);
    }
}
