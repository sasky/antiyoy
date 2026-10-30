//! Device-pixel-ratio cap (docs/decisions.md V7): the 3D camera renders into an
//! offscreen image sized `window logical × min(scale factor, 2)`, and a 2D camera
//! presents that image full-screen. The image's logical size equals the window's, so
//! the 3D camera's `viewport_to_world` still takes window logical pixels (picking) and
//! `ScalingMode::WindowSize` keeps 46 px per unit.

use bevy::camera::visibility::RenderLayers;
use bevy::camera::{ImageRenderTarget, RenderTarget};
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use bevy::render::view::Msaa;
use bevy::window::PrimaryWindow;

use crate::palette::{VOID, srgb};
use crate::platform::target_scale;

/// The board's offscreen render target.
#[derive(Resource, Clone, Debug)]
pub struct BoardTarget {
    pub image: Handle<Image>,
    /// Size in physical (image) pixels.
    pub physical: UVec2,
    /// Image pixels per logical pixel: `min(window scale factor, MAX_DPR)`.
    pub scale: f32,
}

impl BoardTarget {
    /// The render target for the 3D camera.
    pub fn render_target(&self) -> RenderTarget {
        RenderTarget::Image(ImageRenderTarget {
            handle: self.image.clone(),
            scale_factor: self.scale,
        })
    }
}

/// The full-screen sprite that shows the board image.
#[derive(Component)]
pub struct BoardSprite;

/// Layer of the presenting 2D camera and its sprite (the board lives on layer 0).
const PRESENT_LAYER: usize = 1;

/// `logical × scale`, rounded, at least 1×1.
pub(crate) fn physical_size(logical: Vec2, scale: f32) -> UVec2 {
    (logical * scale).round().max(Vec2::ONE).as_uvec2()
}

/// `Rgba8UnormSrgb` with no separate view format: a view format would put it in the
/// texture's `view_formats`, which needs `DownlevelFlags::VIEW_FORMATS`, and WebGL2
/// doesn't have it.
fn target_image(size: UVec2) -> Image {
    Image::new_target_texture(size.x, size.y, TextureFormat::Rgba8UnormSrgb, None)
}

/// Startup, before `setup_camera`: creates the target image and the presenting camera.
pub fn setup_present(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    window: Single<&Window, With<PrimaryWindow>>,
) {
    let logical = window.resolution.size();
    let scale = target_scale(window.resolution.scale_factor());
    let physical = physical_size(logical, scale);
    let image = images.add(target_image(physical));
    commands.spawn((
        Camera2d,
        // Bevy UI renders on this camera (the 3D one draws into the offscreen image).
        IsDefaultUiCamera,
        Camera {
            order: 1,
            clear_color: ClearColorConfig::Custom(srgb(VOID)),
            ..default()
        },
        RenderLayers::layer(PRESENT_LAYER),
        Tonemapping::None,
        Msaa::Off,
    ));
    commands.spawn((
        Sprite {
            image: image.clone(),
            custom_size: Some(logical),
            ..default()
        },
        RenderLayers::layer(PRESENT_LAYER),
        BoardSprite,
    ));
    commands.insert_resource(BoardTarget {
        image,
        physical,
        scale,
    });
}

/// Follows window size and scale-factor changes (phone rotation, browser zoom): a new
/// image replaces the old one, which is freed when its last handle drops here.
pub fn resize_target(
    window: Single<&Window, (With<PrimaryWindow>, Changed<Window>)>,
    mut target: ResMut<BoardTarget>,
    mut images: ResMut<Assets<Image>>,
    mut cameras: Query<(&mut RenderTarget, &mut Projection), With<Camera3d>>,
    mut sprites: Query<&mut Sprite, With<BoardSprite>>,
) {
    let logical = window.resolution.size();
    let scale = target_scale(window.resolution.scale_factor());
    let physical = physical_size(logical, scale);
    if physical == target.physical && scale == target.scale {
        return;
    }
    let image = images.add(target_image(physical));
    *target = BoardTarget {
        image: image.clone(),
        physical,
        scale,
    };
    for (mut render_target, mut projection) in &mut cameras {
        *render_target = target.render_target();
        // `camera_system` runs before the image's `AssetEvent::Added` is sent; marking
        // the projection changed makes it read the new size this frame.
        projection.set_changed();
    }
    for mut sprite in &mut sprites {
        sprite.image = image.clone();
        sprite.custom_size = Some(logical);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn physical_size_scales_and_rounds() {
        assert_eq!(
            physical_size(Vec2::new(390.0, 844.0), 2.0),
            UVec2::new(780, 1688)
        );
        assert_eq!(
            physical_size(Vec2::new(1440.0, 900.0), 1.0),
            UVec2::new(1440, 900)
        );
    }

    #[test]
    fn physical_size_is_never_zero() {
        assert_eq!(physical_size(Vec2::ZERO, 2.0), UVec2::ONE);
        assert_eq!(
            physical_size(Vec2::new(0.2, 500.0), 1.0),
            UVec2::new(1, 500)
        );
    }
}
