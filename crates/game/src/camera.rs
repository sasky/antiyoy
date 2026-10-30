//! Orthographic camera (pitched 36.9° — sin 0.6 / cos 0.8 — yaw 0, looking north;
//! 46 px per unit at zoom 1), lighting, and input: mouse drag / wheel, touch drag /
//! pinch, tap to select and move, keyboard shortcuts.

use antiyoy_core::{Command, Coord};
use bevy::camera::ScalingMode;
use bevy::core_pipeline::tonemapping::{DebandDither, Tonemapping};
use bevy::input::mouse::{MouseScrollUnit, MouseWheel};
use bevy::input::touch::Touches;
use bevy::light::GlobalAmbientLight;
use bevy::post_process::bloom::{Bloom, BloomCompositeMode, BloomPrefilter};
use bevy::prelude::*;
use bevy::render::view::Msaa;
use bevy::window::{PrimaryWindow, RequestRedraw};

use crate::board::{GameRes, Selection, UiCommand, board_bounds, select_unit};
use crate::palette::{VOID, srgb};
use crate::platform::Platform;
use crate::present::BoardTarget;

pub const PX_PER_UNIT: f32 = 46.0;
pub const ZOOM_MIN: f32 = 0.7;
pub const ZOOM_MAX: f32 = 1.6;
/// Ground depth shows at ×0.6 on screen, heights at ×0.8.
pub const PITCH_SIN: f32 = 0.6;
pub const PITCH_COS: f32 = 0.8;
const DRAG_THRESHOLD: f32 = 6.0;

#[derive(Resource, Clone, Copy, Debug)]
pub struct CameraRig {
    /// Ground point at the centre of the view: (east, north).
    pub target: Vec2,
    pub zoom: f32,
    pub bounds: Rect,
    /// The zoom is still the layout default (`default_zoom`): no `ANTIYOY_ZOOM`, and the
    /// player has not zoomed. Such a zoom follows the window size (`follow_window_zoom`).
    pub follows_default: bool,
}

/// asset-spec "Zoom": desktop 1.0×, portrait phone (< 600 wide) 0.85×, landscape
/// phone (short side < 500) 0.62×.
pub fn default_zoom(width: f32, height: f32) -> f32 {
    if width < height && width < 600.0 {
        0.85
    } else if width >= height && height < 500.0 {
        0.62
    } else {
        1.0
    }
}

pub fn setup_camera(
    mut commands: Commands,
    game: Res<GameRes>,
    platform: Res<Platform>,
    target: Res<BoardTarget>,
    window: Single<&Window, With<PrimaryWindow>>,
) {
    let bounds = board_bounds(&game.state);
    // Only an explicit ANTIYOY_ZOOM is clamped; the landscape-phone default (0.62) is
    // below ZOOM_MIN on purpose (asset-spec).
    let env_zoom = std::env::var("ANTIYOY_ZOOM")
        .ok()
        .and_then(|v| v.parse::<f32>().ok())
        .filter(|z| z.is_finite());
    let zoom = match env_zoom {
        Some(z) => z.clamp(ZOOM_MIN, ZOOM_MAX),
        None => default_zoom(window.width(), window.height()),
    };
    let look = std::env::var("ANTIYOY_LOOK").ok().and_then(|spec| {
        let c: Vec<i32> = spec
            .split(',')
            .filter_map(|s| s.trim().parse().ok())
            .collect();
        match c[..] {
            [i1, i2] => Some(Vec2::from(Coord::new(i1, i2).world_position())),
            _ => None,
        }
    });
    // Open on the human's capital (their largest province's), else the board centre.
    let home = game
        .state
        .provinces
        .iter()
        .filter(|p| p.fraction == game.human)
        .max_by_key(|p| p.size())
        .and_then(|p| p.capital(&game.state.field))
        .map(|c| Vec2::from(c.world_position()));
    let rig = CameraRig {
        target: look.or(home).unwrap_or(bounds.center()),
        zoom,
        bounds,
        follows_default: env_zoom.is_none(),
    };
    // Threshold bloom: only HDR values above ~1.3 glow, so dark glass and the void stay
    // at their spec colours, and spent units (cap 1.25, edge 1.05) add no bloom.
    if platform.over_dpr_cap() {
        info!(
            "device pixel ratio {} exceeds the cap; the board renders at {}",
            platform.dpr,
            crate::platform::MAX_DPR
        );
    }
    let mut bloom = Bloom {
        intensity: knob("ANTIYOY_BLOOM", 0.22),
        composite_mode: BloomCompositeMode::Additive,
        prefilter: BloomPrefilter {
            threshold: knob("ANTIYOY_BLOOM_T", 1.3),
            threshold_softness: 0.2,
        },
        ..Bloom::NATURAL
    };
    if platform.phone {
        // Half-resolution bloom on phones.
        bloom.max_mip_dimension /= 2;
    }
    // Renders into the offscreen board image (DPR cap, present.rs); the 2D camera
    // (order 1) shows it.
    commands.spawn((
        Camera3d::default(),
        Camera {
            order: 0,
            clear_color: ClearColorConfig::Custom(srgb(VOID)),
            ..default()
        },
        target.render_target(),
        Projection::from(OrthographicProjection {
            scaling_mode: ScalingMode::WindowSize,
            scale: 1.0 / (PX_PER_UNIT * zoom),
            near: -100.0,
            far: 200.0,
            ..OrthographicProjection::default_3d()
        }),
        rig_transform(&rig),
        tonemapping(),
        DebandDither::Disabled,
        bloom,
        if platform.phone {
            Msaa::Off
        } else {
            Msaa::Sample4
        },
    ));
    commands.insert_resource(rig);

    // Dim ambient + one dim key light from the east (body faces ≈ #0C1018 west / #172030 east).
    commands.insert_resource(GlobalAmbientLight {
        color: Color::WHITE,
        brightness: knob("ANTIYOY_AMBIENT", AMBIENT),
        ..default()
    });
    commands.spawn((
        DirectionalLight {
            illuminance: knob("ANTIYOY_KEY", KEY_LUX),
            shadow_maps_enabled: false,
            ..default()
        },
        Transform::from_xyz(1.0, 0.35, 0.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
}

/// Ambient brightness and key-light illuminance, calibrated so M_GlassBody faces
/// read ≈ #0C1018 (west) and #172030 (east) — see docs/decisions.md V-entries.
pub const AMBIENT: f32 = 875.0;
pub const KEY_LUX: f32 = 5600.0;

/// Native calibration knob (env var), default otherwise.
fn knob(name: &str, default: f32) -> f32 {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

fn tonemapping() -> Tonemapping {
    match std::env::var("ANTIYOY_TONEMAP").as_deref() {
        Ok("none") => Tonemapping::None,
        Ok("agx") => Tonemapping::AgX,
        Ok("aces") => Tonemapping::AcesFitted,
        Ok("reinhard") => Tonemapping::ReinhardLuminance,
        Ok("tony") => Tonemapping::TonyMcMapface,
        // Default: no tonemapping, so the dark glass and void land on the spec's hex
        // values; threshold bloom supplies the glow (docs/decisions.md V1).
        _ => Tonemapping::None,
    }
}

fn rig_transform(rig: &CameraRig) -> Transform {
    let target = Vec3::new(rig.target.x, 0.0, -rig.target.y);
    // Eye behind (south of) and above the target, along −forward (0, −0.6, −0.8).
    Transform::from_translation(target + Vec3::new(0.0, PITCH_SIN, PITCH_COS) * 60.0)
        .looking_at(target, Vec3::Y)
}

pub fn apply_rig(
    rig: Res<CameraRig>,
    mut cam: Query<(&mut Transform, &mut Projection), With<Camera3d>>,
) {
    if !rig.is_changed() {
        return;
    }
    for (mut tf, mut proj) in &mut cam {
        *tf = rig_transform(&rig);
        if let Projection::Orthographic(o) = &mut *proj {
            o.scale = 1.0 / (PX_PER_UNIT * rig.zoom);
        }
    }
}

/// On the web the window can reach its real size only after Startup (WebGL2 starts
/// from winit's default 1280×720 and fits the canvas a frame later), so a default zoom
/// is re-derived from the window until the player zooms. Rotation re-applies it too.
pub fn follow_window_zoom(
    window: Single<&Window, (With<PrimaryWindow>, Changed<Window>)>,
    mut rig: ResMut<CameraRig>,
) {
    if rig
        .bypass_change_detection()
        .follow_default_zoom(window.width(), window.height())
    {
        rig.set_changed();
    }
}

impl CameraRig {
    /// Sets the layout default zoom for a `width`×`height` (logical px) window while the
    /// zoom still follows it (unclamped, like the start value). Returns whether it changed.
    pub fn follow_default_zoom(&mut self, width: f32, height: f32) -> bool {
        let zoom = default_zoom(width, height);
        if !self.follows_default || zoom == self.zoom {
            return false;
        }
        self.zoom = zoom;
        true
    }

    /// Pan by a screen-space drag of `delta` logical pixels (content follows the finger).
    pub fn pan_pixels(&mut self, delta: Vec2) {
        let s = PX_PER_UNIT * self.zoom;
        self.target.x -= delta.x / s;
        self.target.y += delta.y / (s * PITCH_SIN);
        self.target = self.target.clamp(self.bounds.min, self.bounds.max);
    }

    /// Zoom by `factor`, keeping the ground point under `anchor` (logical px from
    /// the window centre) fixed.
    pub fn zoom_about(&mut self, factor: f32, anchor: Vec2) {
        let old = self.zoom;
        self.follows_default = false;
        self.zoom = (self.zoom * factor).clamp(ZOOM_MIN, ZOOM_MAX);
        let k = 1.0 / (PX_PER_UNIT * old) - 1.0 / (PX_PER_UNIT * self.zoom);
        self.target.x += anchor.x * k;
        self.target.y -= anchor.y * k / PITCH_SIN;
        self.target = self.target.clamp(self.bounds.min, self.bounds.max);
    }
}

/// Fractional axial → nearest hex (cube rounding).
pub fn hex_at(x: f32, north: f32) -> Coord {
    let q = x / 1.5;
    let r = north / crate::geom::SQRT3 - q / 2.0;
    let s = -q - r;
    let (mut rq, mut rr, rs) = (q.round(), r.round(), s.round());
    let (dq, dr, ds) = ((rq - q).abs(), (rr - r).abs(), (rs - s).abs());
    if dq > dr && dq > ds {
        rq = -rr - rs;
    } else if dr > ds {
        rr = -rq - rs;
    }
    Coord::new(rr as i32, rq as i32)
}

#[derive(Default)]
pub struct Gesture {
    press: Option<Vec2>,
    last: Option<Vec2>,
    dragging: bool,
    pinch: Option<f32>,
}

#[allow(clippy::too_many_arguments)]
pub fn handle_input(
    mut gesture: Local<Gesture>,
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    mut wheel: MessageReader<MouseWheel>,
    touches: Res<Touches>,
    window: Single<&Window, With<PrimaryWindow>>,
    camera: Single<(&Camera, &GlobalTransform), With<Camera3d>>,
    mut rig: ResMut<CameraRig>,
    game: Res<GameRes>,
    mut selection: ResMut<Selection>,
    time: Res<Time>,
    mut out: MessageWriter<UiCommand>,
    mut redraw: MessageWriter<RequestRedraw>,
) {
    let centre = Vec2::new(window.width(), window.height()) / 2.0;
    let mut tap: Option<Vec2> = None;

    // Wheel zoom about the cursor.
    for ev in wheel.read() {
        let lines = match ev.unit {
            MouseScrollUnit::Line => ev.y,
            MouseScrollUnit::Pixel => ev.y / 40.0,
        };
        let anchor = window.cursor_position().map_or(Vec2::ZERO, |c| c - centre);
        rig.zoom_about(1.1f32.powf(lines), anchor);
    }

    // Touch: one finger drags/taps, two fingers pinch + pan.
    let active: Vec<_> = touches.iter().collect();
    if active.len() >= 2 {
        let (a, b) = (active[0].position(), active[1].position());
        let dist = a.distance(b);
        let mid = (a + b) / 2.0;
        if let (Some(prev), Some(last)) = (gesture.pinch, gesture.last) {
            rig.zoom_about(dist / prev.max(1.0), mid - centre);
            rig.pan_pixels(mid - last);
        }
        gesture.pinch = Some(dist);
        gesture.last = Some(mid);
        gesture.press = None;
        gesture.dragging = true;
    } else if let Some(t) = active.first() {
        let pos = t.position();
        if touches.just_pressed(t.id()) || gesture.press.is_none() && gesture.pinch.is_none() {
            gesture.press = Some(pos);
            gesture.last = Some(pos);
            gesture.dragging = false;
        }
        drag(&mut gesture, &mut rig, pos);
    } else {
        // A quick tap can press and release within one frame, so judge it by how far
        // the touch travelled rather than by whether we saw it held.
        for t in touches.iter_just_released() {
            if !gesture.dragging
                && gesture.pinch.is_none()
                && t.start_position().distance(t.position()) <= DRAG_THRESHOLD
            {
                tap = Some(t.position());
            }
        }
        if touches.iter_just_released().next().is_some()
            || touches.iter_just_canceled().next().is_some()
        {
            *gesture = Gesture::default();
        }
    }

    // Mouse: left drag pans (a click without drag is a tap); right/middle drag pans.
    if let Some(pos) = window.cursor_position() {
        if mouse.any_just_pressed([MouseButton::Left, MouseButton::Right, MouseButton::Middle]) {
            gesture.press = Some(pos);
            gesture.last = Some(pos);
            gesture.dragging = !mouse.just_pressed(MouseButton::Left);
        }
        if mouse.any_pressed([MouseButton::Left, MouseButton::Right, MouseButton::Middle])
            && active.is_empty()
        {
            drag(&mut gesture, &mut rig, pos);
        }
        if mouse.just_released(MouseButton::Left) {
            if gesture.press.is_some() && !gesture.dragging {
                tap = Some(pos);
            }
            *gesture = Gesture::default();
        }
        if mouse.any_just_released([MouseButton::Right, MouseButton::Middle]) {
            *gesture = Gesture::default();
        }
    }

    if let Some(screen) = tap {
        let (cam, cam_tf) = *camera;
        if let Ok(ray) = cam.viewport_to_world(cam_tf, screen)
            && let Some(d) = ray.intersect_plane(Vec3::ZERO, InfinitePlane3d::new(Vec3::Y))
        {
            let w = ray.get_point(d);
            on_tap(
                hex_at(w.x, -w.z),
                &game,
                &mut selection,
                time.elapsed_secs(),
                &mut out,
            );
        }
    }

    // Keys: E end turn, Z undo, Esc cancel.
    if keys.just_pressed(KeyCode::KeyE) {
        out.write(UiCommand::Command(Command::EndTurn));
    }
    if keys.just_pressed(KeyCode::KeyZ) {
        out.write(UiCommand::Undo);
    }
    if keys.just_pressed(KeyCode::Escape) {
        *selection = Selection::default();
    }
    if rig.is_changed() {
        redraw.write(RequestRedraw);
    }
}

fn drag(g: &mut Gesture, rig: &mut CameraRig, pos: Vec2) {
    let (Some(press), Some(last)) = (g.press, g.last) else {
        return;
    };
    if !g.dragging && pos.distance(press) > DRAG_THRESHOLD {
        g.dragging = true;
    }
    if g.dragging {
        rig.pan_pixels(pos - last);
    }
    g.last = Some(pos);
}

/// Tap logic: tap a lit hex to move there; tap an own ready unit to select it;
/// anything else clears the selection.
fn on_tap(
    c: Coord,
    game: &GameRes,
    sel: &mut Selection,
    now: f32,
    out: &mut MessageWriter<UiCommand>,
) {
    if let Some(from) = sel.unit
        && sel.moves.iter().any(|&(to, _)| to == c)
    {
        out.write(UiCommand::Command(Command::Move { from, to: c }));
        *sel = Selection::default();
        return;
    }
    let own_ready = game.is_human_turn()
        && game
            .state
            .field
            .land(c)
            .is_some_and(|h| h.fraction == game.human && h.unit.is_some_and(|u| u.ready));
    if own_ready && sel.unit != Some(c) {
        select_unit(&game.state, sel, c, now);
    } else {
        *sel = Selection::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_at_inverts_world_position() {
        for i1 in -3..8 {
            for i2 in -3..8 {
                let c = Coord::new(i1, i2);
                let (x, n) = c.world_position();
                assert_eq!(hex_at(x, n), c);
                assert_eq!(hex_at(x + 0.4, n - 0.3), c);
            }
        }
    }

    #[test]
    fn default_zoom_by_layout() {
        assert_eq!(default_zoom(1440.0, 900.0), 1.0);
        assert_eq!(default_zoom(390.0, 844.0), 0.85);
        assert_eq!(default_zoom(844.0, 390.0), 0.62);
    }

    #[test]
    fn default_zoom_follows_the_real_window_until_the_player_zooms() {
        // WebGL2 starts at winit's 1280×720 (zoom 1.0) before the canvas fit to 390×844.
        let mut rig = CameraRig {
            target: Vec2::ZERO,
            zoom: default_zoom(1280.0, 720.0),
            bounds: Rect::new(-9.0, -9.0, 9.0, 9.0),
            follows_default: true,
        };
        assert!(rig.follow_default_zoom(390.0, 844.0));
        assert_eq!(rig.zoom, 0.85);
        assert!(!rig.follow_default_zoom(390.0, 844.0));
        // Rotation to a landscape phone: 0.62, below ZOOM_MIN on purpose (unclamped).
        assert!(rig.follow_default_zoom(844.0, 390.0));
        assert_eq!(rig.zoom, 0.62);
        // Once the player zooms, the window no longer sets the zoom.
        rig.zoom_about(1.2, Vec2::ZERO);
        let zoomed = rig.zoom;
        assert!(!rig.follow_default_zoom(1440.0, 900.0));
        assert_eq!(rig.zoom, zoomed);
        // ANTIYOY_ZOOM starts with follows_default false: never re-derived.
        let mut env = CameraRig {
            zoom: 1.3,
            follows_default: false,
            ..rig
        };
        assert!(!env.follow_default_zoom(390.0, 844.0));
        assert_eq!(env.zoom, 1.3);
    }

    #[test]
    fn camera_matches_the_spec_projection() {
        // screen_x = 46·x, screen_y = −46·(0.6·north + 0.8·height) at zoom 1.
        let rig = CameraRig {
            target: Vec2::ZERO,
            zoom: 1.0,
            bounds: Rect::new(-9.0, -9.0, 9.0, 9.0),
            follows_default: true,
        };
        let tf = rig_transform(&rig);
        let right = tf.right();
        let up = tf.up();
        let pt = Vec3::new(2.0, 0.5, -3.0); // x 2, height 0.5, north 3
        let sx = PX_PER_UNIT * pt.dot(*right);
        let sy = -PX_PER_UNIT * pt.dot(*up);
        assert!((sx - 46.0 * 2.0).abs() < 1e-3);
        assert!((sy + 46.0 * (0.6 * 3.0 + 0.8 * 0.5)).abs() < 1e-3, "{sy}");
    }

    #[test]
    fn tap_maps_through_a_capped_render_target() {
        use bevy::camera::RenderTargetInfo;
        // DPR-3 phone, 390×844 css: the board image is 780×1688 at scale 2 (V7), and a
        // tap arrives in window logical pixels.
        let logical = Vec2::new(390.0, 844.0);
        let scale = crate::platform::target_scale(3.0);
        let physical = crate::present::physical_size(logical, scale);
        let info = |scale_factor| RenderTargetInfo {
            physical_size: physical,
            scale_factor,
        };
        let zoom = 0.85;
        let rig = CameraRig {
            target: Vec2::from(Coord::new(4, 7).world_position()),
            zoom,
            bounds: Rect::new(-50.0, -50.0, 50.0, 50.0),
            follows_default: true,
        };
        let mut projection = Projection::from(OrthographicProjection {
            scaling_mode: ScalingMode::WindowSize,
            scale: 1.0 / (PX_PER_UNIT * zoom),
            near: -100.0,
            far: 200.0,
            ..OrthographicProjection::default_3d()
        });
        let mut camera = Camera::default();
        // Using the window's ratio on the capped image would shrink the logical size.
        camera.computed.target_info = Some(info(3.0));
        assert_ne!(camera.logical_viewport_size(), Some(logical));
        camera.computed.target_info = Some(info(scale));
        // What bevy_render's camera_system does with an image target.
        let size = camera.logical_viewport_size().unwrap();
        assert_eq!(size, logical);
        projection.update(size.x, size.y);
        camera.computed.clip_from_view = projection.get_clip_from_view();
        let tf = GlobalTransform::from(rig_transform(&rig));
        let mut checked = 0;
        for i1 in 0..9 {
            for i2 in 3..12 {
                let c = Coord::new(i1, i2);
                let (x, n) = c.world_position();
                // Spec projection of a ground point, offset inside the hex.
                let (x, n) = (x + 0.3, n - 0.25);
                let screen = logical / 2.0
                    + PX_PER_UNIT
                        * zoom
                        * Vec2::new(x - rig.target.x, -PITCH_SIN * (n - rig.target.y));
                if !Rect::from_corners(Vec2::ZERO, logical).contains(screen) {
                    continue;
                }
                let ray = camera.viewport_to_world(&tf, screen).unwrap();
                let d = ray
                    .intersect_plane(Vec3::ZERO, InfinitePlane3d::new(Vec3::Y))
                    .unwrap();
                let w = ray.get_point(d);
                assert_eq!(hex_at(w.x, -w.z), c, "tap at {screen}");
                checked += 1;
            }
        }
        assert!(checked > 20, "{checked}");
    }
}
