//! Orthographic camera (pitched 36.9° — sin 0.6 / cos 0.8 — yaw 0, looking north;
//! 46 px per unit at zoom 1), lighting, and input: mouse drag / wheel, touch drag /
//! pinch, tap to select, move and place, hover and long-press hex info, keyboard
//! shortcuts.

use antiyoy_core::{Command, Coord};
use bevy::camera::ScalingMode;
use bevy::core_pipeline::tonemapping::{DebandDither, Tonemapping};
use bevy::input::mouse::{MouseScrollUnit, MouseWheel};
use bevy::input::touch::Touches;
use bevy::light::GlobalAmbientLight;
use bevy::picking::hover::{HoverMap, Hovered};
use bevy::post_process::bloom::{Bloom, BloomCompositeMode, BloomPrefilter};
use bevy::prelude::*;
use bevy::render::view::Msaa;
use bevy::window::{PrimaryWindow, RequestRedraw};

use crate::board::{
    GameRes, Selection, UiCommand, board_bounds, close_stale_sheet, select_province, select_unit,
};
use crate::intent::{TrayItem, tray_command};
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
/// A single touch held this long (seconds) without moving shows hex info.
const LONG_PRESS: f32 = 0.4;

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
    let rig = CameraRig {
        target: look.unwrap_or_else(|| home_target(&game)),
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

/// AgX and TonyMcMapface read lookup tables that only the `luts` feature compiles in.
#[cfg(feature = "luts")]
fn lut_tonemapping(_name: &str, t: Tonemapping) -> Tonemapping {
    t
}

#[cfg(not(feature = "luts"))]
fn lut_tonemapping(name: &str, _t: Tonemapping) -> Tonemapping {
    warn!("ANTIYOY_TONEMAP={name}: needs `cargo run --features luts`; using none");
    Tonemapping::None
}

fn tonemapping() -> Tonemapping {
    match std::env::var("ANTIYOY_TONEMAP").as_deref() {
        Ok("none") => Tonemapping::None,
        Ok("agx") => lut_tonemapping("agx", Tonemapping::AgX),
        Ok("aces") => Tonemapping::AcesFitted,
        Ok("reinhard") => Tonemapping::ReinhardLuminance,
        Ok("tony") => lut_tonemapping("tony", Tonemapping::TonyMcMapface),
        // Default: no tonemapping, so the dark glass and void land on the spec's hex
        // values; threshold bloom supplies the glow (docs/decisions.md V1).
        _ => Tonemapping::None,
    }
}

/// Where a game opens: the human's capital (their largest province's), else the board
/// centre.
pub fn home_target(game: &GameRes) -> Vec2 {
    game.state
        .provinces
        .iter()
        .filter(|p| p.fraction == game.human)
        .max_by_key(|p| p.size())
        .and_then(|p| p.capital(&game.state.field))
        .map(|c| Vec2::from(c.world_position()))
        .unwrap_or_else(|| board_bounds(&game.state).center())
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

    /// Frame a newly started game: its board's bounds, centred on its home (the zoom
    /// stays as the player left it).
    pub fn frame(&mut self, game: &GameRes) {
        self.bounds = board_bounds(&game.state);
        self.target = home_target(game);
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

/// Clearance (css px) between the focus hex and the top of an open bottom sheet.
pub const SHEET_CLEARANCE: f32 = 24.0;

/// The `pan_pixels` delta that lifts a hex centred at `focus` (east, north) so its near
/// (south) edge projects at or above `window_h − sheet_h − SHEET_CLEARANCE` (logical px
/// from the top), or `None` when it already does. Only lifts, never zooms (V9).
pub fn sheet_pan(rig: &CameraRig, focus: Vec2, window_h: f32, sheet_h: f32) -> Option<Vec2> {
    let limit = window_h - sheet_h - SHEET_CLEARANCE;
    if limit <= 0.0 {
        return None;
    }
    let near_edge = focus.y - crate::geom::SQRT3 / 2.0;
    let y = window_h / 2.0 - PX_PER_UNIT * rig.zoom * PITCH_SIN * (near_edge - rig.target.y);
    (y > limit).then(|| Vec2::new(0.0, limit - y))
}

/// When the phone sheet opens (`Selection.sheet` becomes `Some(h)`, or changes height on
/// a rotation) in any layout, pans once so the focus hex — the selected unit, else the
/// selected province's capital — stays above it (docs/decisions.md H10).
pub fn keep_focus_above_sheet(
    selection: Res<Selection>,
    game: Res<GameRes>,
    window: Single<&Window, With<PrimaryWindow>>,
    mut rig: ResMut<CameraRig>,
    mut last: Local<Option<f32>>,
    mut redraw: MessageWriter<RequestRedraw>,
) {
    if selection.sheet == *last {
        return;
    }
    *last = selection.sheet;
    let Some(h) = selection.sheet else {
        return;
    };
    let state = &game.state;
    let focus = selection.unit.or_else(|| {
        let at = selection.province?;
        Some(
            state
                .province_at(at)
                .and_then(|p| p.capital(&state.field))
                .unwrap_or(at),
        )
    });
    let Some(focus) = focus else {
        return;
    };
    let delta = sheet_pan(&rig, Vec2::from(focus.world_position()), window.height(), h);
    if let Some(d) = delta {
        info!(
            "camera: pan {:.0} px to keep {focus:?} above the sheet",
            d.y
        );
        rig.pan_pixels(d);
        redraw.write(RequestRedraw);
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

/// Whether pointers are over the HUD: some pointer (mouse or any touch) hovers a UI
/// node that carries `Hovered` (every HUD widget does). `handle_input` gives a press
/// that starts while `now` to the HUD for its whole life (no tap, pan, pinch or
/// long-press on the board), ignores the wheel while `now`, and refuses a board tap on
/// a release while `held`. This reads Bevy components and picking state only, never
/// HUD types, so the HUD seam holds.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PointerOverUi {
    /// A pointer is over a HUD node this frame.
    pub now: bool,
    /// `now`, or it was on the previous frame and no new press has begun since, so the
    /// frame a pointer leaves a closing widget is not read as a board tap.
    pub held: bool,
}

/// One frame of the gate. `last` keeps the previous raw value. A new press (mouse
/// button or touch going down this frame) ends the hold: in render-on-demand mode the
/// next frame after a HUD tap can be the next touchstart, and the old hold must not
/// swallow that gesture (docs/decisions.md H1).
pub fn ui_gate(last: &mut bool, now: bool, new_press: bool) -> PointerOverUi {
    let held = now || (*last && !new_press);
    *last = now;
    PointerOverUi { now, held }
}

/// Sets [`PointerOverUi`]; runs before `handle_input`. It walks the picking
/// `HoverMap` of every pointer rather than reading the `Hovered` values: Bevy 0.20.1
/// updates `Hovered` from the mouse pointer only (`update_is_hovered`), so a touch on
/// a button would never set it (docs/decisions.md H1).
pub fn pointer_over_ui(
    hover_map: Option<Res<HoverMap>>,
    hud_nodes: Query<(), (With<Hovered>, With<Node>)>,
    parents: Query<&ChildOf>,
    mouse: Res<ButtonInput<MouseButton>>,
    touches: Res<Touches>,
    mut last: Local<bool>,
    mut over: ResMut<PointerOverUi>,
) {
    let now = hover_map.is_some_and(|map| {
        map.values().flat_map(|hits| hits.keys()).any(|&e| {
            std::iter::once(e)
                .chain(parents.iter_ancestors(e))
                .any(|a| hud_nodes.contains(a))
        })
    });
    let new_press = touches.any_just_pressed()
        || mouse.any_just_pressed([MouseButton::Left, MouseButton::Right, MouseButton::Middle]);
    let gate = ui_gate(&mut last, now, new_press);
    if *over != gate {
        *over = gate;
    }
}

#[derive(Default)]
pub struct Gesture {
    press: Option<Vec2>,
    last: Option<Vec2>,
    dragging: bool,
    pinch: Option<f32>,
    /// `Time::elapsed_secs` when the current single touch went down.
    pressed_at: f32,
    /// The current touch became a long-press (its release is not a tap).
    long: bool,
    /// The current press began on the HUD: it never pans, long-presses or taps.
    ui: bool,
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
    platform: Res<Platform>,
    over_ui: Res<PointerOverUi>,
    mut selection: ResMut<Selection>,
    time: Res<Time>,
    mut out: MessageWriter<UiCommand>,
    mut redraw: MessageWriter<RequestRedraw>,
) {
    let over_ui = *over_ui;
    let centre = Vec2::new(window.width(), window.height()) / 2.0;
    let now = time.elapsed_secs();
    let mut tap: Option<Vec2> = None;
    // The land hex under a window position (logical px), if any.
    let pick = |screen: Vec2| {
        let (cam, cam_tf) = *camera;
        let ray = cam.viewport_to_world(cam_tf, screen).ok()?;
        let d = ray.intersect_plane(Vec3::ZERO, InfinitePlane3d::new(Vec3::Y))?;
        let w = ray.get_point(d);
        let c = hex_at(w.x, -w.z);
        game.state.field.land(c).map(|_| c)
    };

    // Wheel zoom about the cursor (not over the HUD).
    for ev in wheel.read() {
        if over_ui.now {
            continue;
        }
        let lines = match ev.unit {
            MouseScrollUnit::Line => ev.y,
            MouseScrollUnit::Pixel => ev.y / 40.0,
        };
        let anchor = window.cursor_position().map_or(Vec2::ZERO, |c| c - centre);
        rig.zoom_about(1.1f32.powf(lines), anchor);
    }

    // Touch: one finger drags/taps, two fingers pinch + pan.
    let active: Vec<_> = touches.iter().collect();
    if active.len() >= 2 && gesture.ui {
        // A press that began on the HUD stays the HUD's, even when a second finger lands.
    } else if active.len() >= 2 {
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
            gesture.pressed_at = now;
            gesture.long = false;
            gesture.ui = over_ui.now;
        }
        if !gesture.ui {
            drag(&mut gesture, &mut rig, pos);
        }
        // Long-press: hex info for the held hex until release.
        if !gesture.ui && !gesture.long && !gesture.dragging && gesture.pinch.is_none() {
            if now - gesture.pressed_at >= LONG_PRESS
                && t.start_position().distance(pos) < DRAG_THRESHOLD
            {
                gesture.long = true;
                selection.info = pick(pos);
            } else {
                // A still finger sends no events; keep frames coming to time the hold.
                redraw.write(RequestRedraw);
            }
        }
    } else {
        // A quick tap can press and release within one frame, so judge it by how far
        // the touch travelled rather than by whether we saw it held.
        for t in touches.iter_just_released() {
            if !gesture.dragging
                && !gesture.ui
                && !over_ui.held
                && !gesture.long
                && gesture.pinch.is_none()
                && t.start_position().distance(t.position()) <= DRAG_THRESHOLD
            {
                tap = Some(t.position());
            }
        }
        if selection.info.is_some() {
            selection.info = None;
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
            gesture.ui = over_ui.now;
        }
        if mouse.any_pressed([MouseButton::Left, MouseButton::Right, MouseButton::Middle])
            && active.is_empty()
            && !gesture.ui
        {
            drag(&mut gesture, &mut rig, pos);
        }
        if mouse.just_released(MouseButton::Left) {
            if gesture.press.is_some() && !gesture.dragging && !gesture.ui && !over_ui.held {
                tap = Some(pos);
            }
            *gesture = Gesture::default();
        }
        if mouse.any_just_released([MouseButton::Right, MouseButton::Middle]) {
            *gesture = Gesture::default();
        }
    }

    // Hover (desktop pointer): the hex under the cursor, for hex info; none while the
    // cursor is over the HUD.
    if !platform.phone {
        let hover = window
            .cursor_position()
            .filter(|_| !over_ui.now)
            .and_then(pick);
        if selection.hover != hover {
            selection.hover = hover;
        }
    }

    if let Some(screen) = tap {
        // Water and off-map taps go through as an off-board hex: they clear.
        let c = pick(screen).unwrap_or(Coord::new(-1, -1));
        if let Some(cmd) = on_tap(c, &game, &mut selection, now) {
            out.write(cmd);
        }
    }

    for cmd in key_commands(|k| keys.just_pressed(k), selection.menu_open) {
        out.write(cmd);
    }
    if rig.is_changed() {
        redraw.write(RequestRedraw);
    }
}

/// Keys: 1–4 unit strength + UNIT placement, T tower, F farm, E end turn, Z undo, Esc
/// cancel. While the menu is open Esc closes it and every other key does nothing, so no
/// key plays under the panel (docs/decisions.md I11).
pub fn key_commands(just_pressed: impl Fn(KeyCode) -> bool, menu_open: bool) -> Vec<UiCommand> {
    let mut out = Vec::new();
    if menu_open {
        if just_pressed(KeyCode::Escape) {
            out.push(UiCommand::Menu(false));
        }
        return out;
    }
    let digits = [
        KeyCode::Digit1,
        KeyCode::Digit2,
        KeyCode::Digit3,
        KeyCode::Digit4,
    ];
    for (strength, key) in (1..).zip(digits) {
        if just_pressed(key) {
            out.push(UiCommand::Strength(strength));
            out.push(UiCommand::Tray(TrayItem::Unit));
        }
    }
    let rest = [
        (KeyCode::KeyT, UiCommand::Tray(TrayItem::Tower)),
        (KeyCode::KeyF, UiCommand::Tray(TrayItem::Farm)),
        (KeyCode::KeyE, UiCommand::Command(Command::EndTurn)),
        (KeyCode::KeyZ, UiCommand::Undo),
        (KeyCode::Escape, UiCommand::Cancel),
    ];
    for (key, cmd) in rest {
        if just_pressed(key) {
            out.push(cmd);
        }
    }
    out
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

/// Tap logic, in order: while placing, a lit hex places (the command goes out) and
/// any other hex ends the placement only; with a unit selected, a lit hex moves it;
/// an own ready unit selects it and its province; other own land (a spent unit, the
/// selected unit again) selects the province; anything else clears the selection
/// (which also closes the phone sheet, `close_stale_sheet`).
pub fn on_tap(c: Coord, game: &GameRes, sel: &mut Selection, now: f32) -> Option<UiCommand> {
    if let Some(p) = &sel.placing {
        let target = p.targets.iter().find(|t| t.at == c).copied();
        return match (target, sel.province) {
            (Some(t), Some(province)) => Some(UiCommand::Command(tray_command(
                p.item, p.strength, province, t,
            ))),
            _ => {
                sel.placing = None;
                None
            }
        };
    }
    if let Some(from) = sel.unit
        && sel.moves.iter().any(|&(to, _)| to == c)
    {
        sel.clear_unit();
        return Some(UiCommand::Command(Command::Move { from, to: c }));
    }
    let own = game
        .state
        .field
        .land(c)
        .filter(|h| game.is_human_turn() && h.fraction == game.human)
        .filter(|_| game.state.province_at(c).is_some());
    match own {
        Some(h) if h.unit.is_some_and(|u| u.ready) && sel.unit != Some(c) => {
            select_unit(&game.state, sel, c, now)
        }
        Some(_) => select_province(sel, c),
        None => sel.clear(),
    }
    close_stale_sheet(game, sel);
    None
}

/// Dev probe for scripted play-throughs (M4 Task 8; native `ANTIYOY_PROBE=1`; web
/// `?probe` on a bundle built with `ANTIYOY_PROBE=1 pwa/build.sh`, so the shipped
/// bundles carry none of it): logs what a test driver needs to tap like a player
/// without reading pixels. Never on unless asked; nothing reads these lines in the game.
/// - `probe: view <ox>,<oy> <xx>,<xy> <zx>,<zy>`: window positions (logical px) of the
///   world points (0,0,0), (1,0,0) and (0,0,1) on the tile plane. The camera is
///   orthographic, so a hex at world (x, z) is at `o + x·(ex − o) + z·(ez − o)`.
/// - `probe: state {json}` on every game change: turn, round, status, every land hex
///   `[i1, i2, fraction, object, unit strength, ready]` and every province
///   `[fraction, money, hex count, [i1, i2]]`.
/// - `probe: sel {json}` on every selection change: unit, province, unit moves
///   `[i1, i2, kind]` and placement targets `[i1, i2, attack]`.
pub fn probe_enabled() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        // A compile-time switch: without it the branch that adds the probe systems is
        // dead and the optimiser drops them from the wasm.
        option_env!("ANTIYOY_PROBE").is_some_and(|v| v != "0")
            && web_sys::window()
                .and_then(|w| w.location().search().ok())
                .is_some_and(|q| q.contains("probe"))
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::env::var("ANTIYOY_PROBE").is_ok_and(|v| v != "0")
    }
}

pub fn probe(
    camera: Single<(&Camera, &GlobalTransform), With<Camera3d>>,
    game: Res<GameRes>,
    selection: Res<Selection>,
    mut last_view: Local<String>,
    mut last_version: Local<Option<u64>>,
) {
    let (cam, tf) = *camera;
    let at = |p: Vec3| cam.world_to_viewport(tf, p).ok();
    if let (Some(o), Some(x), Some(z)) = (at(Vec3::ZERO), at(Vec3::X), at(Vec3::Z)) {
        let view = format!(
            "{:.2},{:.2} {:.2},{:.2} {:.2},{:.2}",
            o.x, o.y, x.x, x.y, z.x, z.y
        );
        if *last_view != view {
            info!("probe: view {view}");
            *last_view = view;
        }
    }
    let state = &game.state;
    if *last_version != Some(game.version) {
        *last_version = Some(game.version);
        let hexes: Vec<_> = state
            .field
            .active_hexes()
            .map(|h| {
                let (s, r) = h.unit.map_or((0, false), |u| (u.strength, u.ready));
                serde_json::json!([
                    h.coord.i1,
                    h.coord.i2,
                    h.fraction,
                    format!("{:?}", h.object),
                    s,
                    r
                ])
            })
            .collect();
        let provinces: Vec<_> = state
            .provinces
            .iter()
            .map(|p| {
                let first = p.hexes.first().map(|c| [c.i1, c.i2]);
                serde_json::json!([p.fraction, p.money, p.hexes.len(), first])
            })
            .collect();
        let json = serde_json::json!({
            "version": game.version,
            "turn": state.game.current_turn,
            "round": state.game.round,
            "status": format!("{:?}", state.game.status),
            "hexes": hexes,
            "provinces": provinces,
        });
        info!("probe: state {json}");
    }
    if selection.is_changed() {
        let c = |c: Coord| [c.i1, c.i2];
        let moves: Vec<_> = selection
            .moves
            .iter()
            .map(|(m, k)| serde_json::json!([m.i1, m.i2, format!("{k:?}")]))
            .collect();
        let placing = selection.placing.as_ref().map(|p| {
            let targets: Vec<_> = p
                .targets
                .iter()
                .map(|t| serde_json::json!([t.at.i1, t.at.i2, t.attack]))
                .collect();
            serde_json::json!({ "item": format!("{:?}", p.item), "strength": p.strength, "targets": targets })
        });
        let json = serde_json::json!({
            "unit": selection.unit.map(c),
            "province": selection.province.map(c),
            "moves": moves,
            "placing": placing,
            "sheet": selection.sheet,
            "menu": selection.menu_open,
        });
        info!("probe: sel {json}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ------------------------------------------------------------ tap + seam
    use crate::board::{GameRes, HudSnapshot, Selection, UiCommand, fill_snapshot, handle_ui};
    use crate::intent::tests::{board, c, set_money};
    use crate::intent::{Target, TrayItem};
    use antiyoy_core::{GameStatus, Object, Unit};

    /// The intent test board (human (2,2) town + (2,3) with 20, rival (2,4)…(2,6)),
    /// started, with `money` in the human province.
    fn game(money: i32) -> GameRes {
        let mut g = GameRes::new(board(), 1);
        set_money(&mut g.state, money);
        g
    }

    fn money(g: &GameRes) -> i32 {
        g.state.province_at(c(2, 2)).unwrap().money
    }

    fn send(g: &mut GameRes, sel: &mut Selection, cmd: UiCommand) {
        handle_ui(g, sel, cmd, 0.0);
    }

    fn snapshot(g: &GameRes, sel: &Selection) -> HudSnapshot {
        let mut hud = HudSnapshot::default();
        fill_snapshot(&mut hud, g, sel, &test_platform(false));
        hud
    }

    fn test_platform(reduced_motion: bool) -> Platform {
        Platform {
            reduced_motion,
            dpr: 1.0,
            phone: false,
            pulse_fps: 30.0,
            safe_area: [0.0; 4],
            ai_override: None,
            ai_instant: false,
            level: None,
        }
    }

    #[test]
    fn snapshot_carries_reduced_motion_for_the_hud() {
        let (g, sel) = (game(20), Selection::default());
        let mut hud = HudSnapshot::default();
        fill_snapshot(&mut hud, &g, &sel, &test_platform(true));
        assert!(hud.reduced_motion);
        fill_snapshot(&mut hud, &g, &sel, &test_platform(false));
        assert!(!hud.reduced_motion);
    }

    #[test]
    fn taps_select_provinces_and_units() {
        let mut g = game(20);
        g.state.field.hex_mut(c(2, 3)).unit = Some(Unit::new(1, true));
        let mut sel = Selection::default();
        // Own land: the province, no unit.
        assert_eq!(on_tap(c(2, 2), &g, &mut sel, 0.0), None);
        assert_eq!((sel.province, sel.unit), (Some(c(2, 2)), None));
        // Own ready unit: it and its province.
        on_tap(c(2, 3), &g, &mut sel, 0.0);
        assert_eq!((sel.province, sel.unit), (Some(c(2, 3)), Some(c(2, 3))));
        assert!(!sel.moves.is_empty());
        // The selected unit again: back to the province only.
        on_tap(c(2, 3), &g, &mut sel, 0.0);
        assert_eq!((sel.province, sel.unit), (Some(c(2, 3)), None));
        // A spent own unit selects its province.
        g.state.field.hex_mut(c(2, 3)).unit = Some(Unit::new(1, false));
        sel.clear();
        on_tap(c(2, 3), &g, &mut sel, 0.0);
        assert_eq!((sel.province, sel.unit), (Some(c(2, 3)), None));
        // Rival or neutral land clears everything.
        on_tap(c(2, 5), &g, &mut sel, 0.0);
        assert_eq!((sel.province, sel.unit), (None, None));
    }

    /// R20: a building on a lone hex stays (levels 72, Java 107: lone towers; 111,
    /// Java 148: the human's lone farms). A tap on one, own or rival, selects nothing
    /// (it is in no province) and its hex info shows the owner with no province money.
    #[test]
    fn a_tap_on_a_lone_building_selects_nothing() {
        let (mut own, mut rival) = (0, 0);
        for level in [72, 111] {
            let g = GameRes::start_level(level);
            assert!(g.is_human_turn());
            let lone: Vec<_> = g
                .state
                .field
                .active_hexes()
                .filter(|h| !h.is_neutral() && h.contains_building())
                .filter(|h| g.state.province_at(h.coord).is_none())
                .map(|h| (h.coord, h.fraction))
                .collect();
            for (at, fraction) in lone {
                if fraction == g.human {
                    own += 1;
                } else {
                    rival += 1;
                }
                // A province selected before: the tap clears it.
                let mut sel = Selection {
                    province: Some(g.state.provinces[0].hexes[0]),
                    ..Default::default()
                };
                assert_eq!(on_tap(at, &g, &mut sel, 0.0), None, "level {level} {at:?}");
                assert_eq!((sel.province, sel.unit), (None, None), "{at:?}");
                sel.info = Some(at);
                let (shown, info) = snapshot(&g, &sel).hex_info.expect("hex info");
                assert_eq!(shown, at);
                assert_eq!((info.owner, info.province_money), (fraction, None));
            }
        }
        assert!(own > 0 && rival > 0, "own {own}, rival {rival}");
    }

    #[test]
    fn a_tap_on_a_move_target_moves_and_keeps_the_province() {
        let mut g = game(20);
        g.state.field.hex_mut(c(2, 3)).unit = Some(Unit::new(1, true));
        let mut sel = Selection::default();
        on_tap(c(2, 3), &g, &mut sel, 0.0);
        let to = sel.moves[0].0;
        let cmd = on_tap(to, &g, &mut sel, 0.0);
        assert_eq!(
            cmd,
            Some(UiCommand::Command(Command::Move { from: c(2, 3), to }))
        );
        assert_eq!((sel.province, sel.unit), (Some(c(2, 3)), None));
    }

    #[test]
    fn recruit_on_own_land_through_the_seam() {
        let mut g = game(20);
        let mut sel = Selection::default();
        on_tap(c(2, 2), &g, &mut sel, 0.0);
        send(&mut g, &mut sel, UiCommand::Strength(1));
        send(&mut g, &mut sel, UiCommand::Tray(TrayItem::Unit));
        let hud = snapshot(&g, &sel);
        assert_eq!(hud.placing, Some(TrayItem::Unit));
        assert_eq!(hud.hint, "Tap a lit hex to recruit");
        assert_eq!(hud.province.map(|p| p.money), Some(20));
        let cmd = on_tap(c(2, 3), &g, &mut sel, 0.0).expect("lit hex places");
        assert_eq!(
            cmd,
            UiCommand::Command(Command::BuyUnit {
                at: c(2, 3),
                strength: 1
            })
        );
        send(&mut g, &mut sel, cmd);
        assert_eq!(money(&g), 10);
        assert_eq!(g.state.field.hex(c(2, 3)).unit, Some(Unit::new(1, true)));
        assert!(sel.placing.is_none(), "placement ends after a command");
        assert_eq!(sel.province, Some(c(2, 2)), "the province stays");
        assert_eq!(snapshot(&g, &sel).province.map(|p| p.money), Some(10));
    }

    #[test]
    fn purchase_attack_then_undo_clears_placement() {
        let mut g = game(20);
        let mut sel = Selection::default();
        on_tap(c(2, 2), &g, &mut sel, 0.0);
        send(&mut g, &mut sel, UiCommand::Tray(TrayItem::Unit));
        let p = sel.placing.as_ref().unwrap();
        assert!(p.targets.contains(&Target {
            at: c(2, 4),
            attack: true
        }));
        let cmd = on_tap(c(2, 4), &g, &mut sel, 0.0).expect("lit enemy hex places");
        send(&mut g, &mut sel, cmd);
        let hex = g.state.field.hex(c(2, 4));
        assert_eq!((hex.fraction, hex.unit), (0, Some(Unit::new(1, false))));
        assert_eq!(money(&g), 10);
        // Undo restores the hex and money, and ends a placement started since.
        send(&mut g, &mut sel, UiCommand::Tray(TrayItem::Tower));
        assert!(sel.placing.is_some());
        send(&mut g, &mut sel, UiCommand::Undo);
        assert_eq!(g.state.field.hex(c(2, 4)).fraction, 1);
        assert_eq!(money(&g), 20);
        assert!(sel.placing.is_none());
        assert_eq!(sel.province, Some(c(2, 2)));
    }

    #[test]
    fn cancel_and_taps_elsewhere_end_placement_first() {
        let mut g = game(20);
        let mut sel = Selection::default();
        on_tap(c(2, 2), &g, &mut sel, 0.0);
        send(&mut g, &mut sel, UiCommand::Tray(TrayItem::Tower));
        // A hex that is not lit (the town) ends the placement only.
        assert_eq!(on_tap(c(2, 2), &g, &mut sel, 0.0), None);
        assert_eq!((sel.placing.is_none(), sel.province), (true, Some(c(2, 2))));
        // Cancel: placement and sheet first, then the selection.
        send(&mut g, &mut sel, UiCommand::Tray(TrayItem::Tower));
        send(&mut g, &mut sel, UiCommand::Sheet(Some(320.0)));
        assert_eq!(snapshot(&g, &sel).sheet, Some(320.0));
        send(&mut g, &mut sel, UiCommand::Cancel);
        assert_eq!(
            (sel.placing.is_none(), sel.sheet, sel.province),
            (true, None, Some(c(2, 2)))
        );
        send(&mut g, &mut sel, UiCommand::Cancel);
        assert_eq!(sel.province, None);
        // No province: the tray does nothing.
        send(&mut g, &mut sel, UiCommand::Tray(TrayItem::Unit));
        assert!(sel.placing.is_none());
        assert_eq!(
            snapshot(&g, &sel).hint,
            "Tap your land to select a province"
        );
    }

    #[test]
    fn a_broke_province_lights_nothing_and_says_so() {
        let mut g = game(0);
        let mut sel = Selection::default();
        on_tap(c(2, 3), &g, &mut sel, 0.0);
        let hud = snapshot(&g, &sel);
        assert!(hud.tray.iter().all(|t| !t.affordable && t.targets == 0));
        assert_eq!(hud.tray[1].cost, Some(15));
        send(&mut g, &mut sel, UiCommand::Tray(TrayItem::Unit));
        let hud = snapshot(&g, &sel);
        assert_eq!(hud.placing, Some(TrayItem::Unit));
        assert_eq!(hud.hint, "Nothing affordable there");
        // Any tap just ends the placement.
        assert_eq!(on_tap(c(2, 4), &g, &mut sel, 0.0), None);
        assert!(sel.placing.is_none());
    }

    #[test]
    fn a_broke_province_disables_the_tray_and_the_hint_says_why() {
        use crate::hud::tray::{TrayLook, strength_look, tray_look};
        let mut g = game(0);
        let mut sel = Selection::default();
        on_tap(c(2, 3), &g, &mut sel, 0.0);
        let hud = snapshot(&g, &sel);
        assert!(hud.units.iter().all(|u| !u.affordable && u.targets == 0));
        assert_eq!(hud.hint, "Not enough funds to buy anything");
        for item in TrayItem::ALL {
            assert_eq!(tray_look(&hud, item), TrayLook::Disabled, "{item:?}");
        }
        assert!((1..=4).all(|s| strength_look(&hud, s) == TrayLook::Disabled));
        // A key still enters placement (I3): no lit hex, the placement hint, no panic.
        send(&mut g, &mut sel, UiCommand::Strength(4));
        send(&mut g, &mut sel, UiCommand::Tray(TrayItem::Unit));
        let hud = snapshot(&g, &sel);
        assert_eq!(hud.hint, "Nothing affordable there");
        assert_eq!(tray_look(&hud, TrayItem::Unit), TrayLook::Disabled);
        // With money the tray comes back and the usual hint returns.
        send(&mut g, &mut sel, UiCommand::Cancel);
        set_money(&mut g.state, 20);
        let hud = snapshot(&g, &sel);
        assert_eq!(hud.hint, "Pick from the tray, or tap a unit");
        assert_eq!(tray_look(&hud, TrayItem::Tower), TrayLook::Default);
    }

    #[test]
    fn units_cover_every_strength_whatever_is_picked() {
        let mut g = game(25);
        let mut sel = Selection::default();
        on_tap(c(2, 2), &g, &mut sel, 0.0);
        send(&mut g, &mut sel, UiCommand::Strength(4));
        let hud = snapshot(&g, &sel);
        let costs: Vec<_> = hud.units.iter().map(|u| (u.cost, u.upkeep)).collect();
        assert_eq!(costs, [(10, 2), (20, 6), (30, 18), (40, 36)]);
        let afford: Vec<_> = hud.units.iter().map(|u| u.affordable).collect();
        assert_eq!(afford, [true, true, false, false]);
        assert!(hud.units[0].targets > 0 && hud.units[1].targets > 0);
        assert_eq!((hud.units[2].targets, hud.units[3].targets), (0, 0));
        // The tray's UNIT (priced at the picked knight) cannot pay, yet stays tappable.
        assert_eq!(hud.tray[0].targets, 0);
        assert_eq!(
            crate::hud::tray::tray_look(&hud, TrayItem::Unit),
            crate::hud::tray::TrayLook::CantAfford
        );
        assert_eq!(hud.hint, "Pick from the tray, or tap a unit");
    }

    #[test]
    fn strength_refreshes_unit_targets() {
        let mut g = game(20);
        g.state.field.hex_mut(c(2, 5)).object = Object::Tower; // (2,4) defends with 2
        let mut sel = Selection::default();
        on_tap(c(2, 2), &g, &mut sel, 0.0);
        send(&mut g, &mut sel, UiCommand::Tray(TrayItem::Unit));
        let lit = |sel: &Selection| {
            sel.placing
                .as_ref()
                .unwrap()
                .targets
                .iter()
                .any(|t| t.at == c(2, 4))
        };
        assert!(!lit(&sel));
        set_money(&mut g.state, 40);
        send(&mut g, &mut sel, UiCommand::Strength(3));
        assert_eq!(sel.placing.as_ref().map(|p| p.strength), Some(3));
        assert!(lit(&sel));
        assert_eq!(snapshot(&g, &sel).tray[0].cost, Some(30));
    }

    /// docs/decisions.md I11: Esc closes the menu first; under the open menu the play
    /// keys do nothing.
    #[test]
    fn esc_closes_the_menu_and_keys_are_inert_under_it() {
        use KeyCode::*;
        let keys = |pressed: &[KeyCode], menu_open: bool| {
            key_commands(|k| pressed.contains(&k), menu_open)
        };
        let mut g = game(20);
        let mut sel = Selection::default();
        on_tap(c(2, 2), &g, &mut sel, 0.0);
        send(&mut g, &mut sel, UiCommand::Tray(TrayItem::Tower));
        send(&mut g, &mut sel, UiCommand::Menu(true));
        let version = g.version;
        // E, 1–4, T, F and Z under the menu: nothing goes out, nothing changes.
        for k in [KeyE, Digit1, Digit2, Digit3, Digit4, KeyT, KeyF, KeyZ] {
            assert_eq!(keys(&[k], true), [], "{k:?}");
        }
        assert_eq!(keys(&[KeyE, Digit2], sel.menu_open), []);
        // Esc closes the menu and keeps the placement and the province.
        for cmd in keys(&[Escape], sel.menu_open) {
            send(&mut g, &mut sel, cmd);
        }
        assert!(!sel.menu_open);
        assert_eq!(
            (sel.placing.as_ref().map(|p| p.item), sel.province),
            (Some(TrayItem::Tower), Some(c(2, 2)))
        );
        assert_eq!(g.version, version);
        // With the menu closed, Esc cancels as before and the keys act again.
        assert_eq!(keys(&[Escape], false), [UiCommand::Cancel]);
        assert_eq!(
            keys(&[Digit2], false),
            [UiCommand::Strength(2), UiCommand::Tray(TrayItem::Unit)]
        );
        assert_eq!(keys(&[KeyE], false), [UiCommand::Command(Command::EndTurn)]);
        assert_eq!(keys(&[KeyT], false), [UiCommand::Tray(TrayItem::Tower)]);
        assert_eq!(keys(&[KeyF], false), [UiCommand::Tray(TrayItem::Farm)]);
        assert_eq!(keys(&[KeyZ], false), [UiCommand::Undo]);
        // Esc with the menu open never cancels in the same press.
        assert_eq!(keys(&[Escape], true), [UiCommand::Menu(false)]);
    }

    #[test]
    fn snapshot_mirrors_menu_and_hex_info() {
        let mut g = game(20);
        let mut sel = Selection::default();
        send(&mut g, &mut sel, UiCommand::Menu(true));
        sel.hover = Some(c(2, 4));
        let hud = snapshot(&g, &sel);
        assert!(hud.menu_open);
        assert_eq!(
            hud.hex_info.map(|(at, i)| (at, i.owner)),
            Some((c(2, 4), 1))
        );
        // A long-press outranks the hover.
        sel.info = Some(c(2, 2));
        assert_eq!(snapshot(&g, &sel).hex_info.map(|(at, _)| at), Some(c(2, 2)));
        send(&mut g, &mut sel, UiCommand::Menu(false));
        assert!(!snapshot(&g, &sel).menu_open);
    }

    #[test]
    fn restart_reloads_the_level_and_resets_the_selection() {
        let mut g = GameRes::new(
            crate::board::level_state(crate::board::LEVEL),
            crate::board::seed_for(crate::board::LEVEL),
        );
        let fresh = g.state.clone();
        let mut sel = Selection::default();
        send(&mut g, &mut sel, UiCommand::Command(Command::EndTurn));
        assert_ne!(g.state, fresh);
        sel.strength = 3;
        sel.menu_open = true;
        let version = g.version;
        send(&mut g, &mut sel, UiCommand::Restart);
        assert_eq!(g.state, fresh);
        assert!(!g.undo.can_undo());
        assert!(g.version > version, "views must rebuild");
        assert_eq!((sel.strength, sel.menu_open), (1, false));
    }

    /// docs/decisions.md I9: the sheet closes once no province is selected, off the
    /// human's turn, or when the game is not running; it survives anything else.
    #[test]
    fn the_sheet_closes_with_the_province_the_turn_or_the_game() {
        let mut g = game(20);
        let mut sel = Selection::default();
        on_tap(c(2, 2), &g, &mut sel, 0.0);
        send(&mut g, &mut sel, UiCommand::Sheet(Some(369.0)));
        assert_eq!(sel.sheet, Some(369.0));
        // Picking and placing keep it (I3), as does another hex of own land.
        send(&mut g, &mut sel, UiCommand::Strength(2));
        on_tap(c(2, 3), &g, &mut sel, 0.0);
        assert_eq!(sel.sheet, Some(369.0));
        // A tap on rival land drops the province: the sheet goes with it.
        on_tap(c(2, 5), &g, &mut sel, 0.0);
        assert_eq!((sel.province, sel.sheet), (None, None));
        // With no province it cannot open at all.
        send(&mut g, &mut sel, UiCommand::Sheet(Some(369.0)));
        assert_eq!(sel.sheet, None);
        // Off the human's turn.
        on_tap(c(2, 2), &g, &mut sel, 0.0);
        send(&mut g, &mut sel, UiCommand::Sheet(Some(369.0)));
        g.state.game.current_turn = 1;
        send(&mut g, &mut sel, UiCommand::Menu(false));
        assert_eq!(sel.sheet, None);
        // Won or lost.
        g.state.game.current_turn = 0;
        send(&mut g, &mut sel, UiCommand::Sheet(Some(369.0)));
        assert_eq!(sel.sheet, Some(369.0));
        g.state.game.status = GameStatus::Lost;
        send(&mut g, &mut sel, UiCommand::Menu(false));
        assert_eq!(sel.sheet, None);
    }

    /// docs/decisions.md I9: after a win or loss, keys and stray buttons cannot play on,
    /// undo out of the result or start a placement; RETRY (`Restart`) still works.
    #[test]
    fn a_finished_game_refuses_play_and_undo_but_restarts() {
        let mut g = game(20);
        let mut sel = Selection::default();
        on_tap(c(2, 2), &g, &mut sel, 0.0);
        send(
            &mut g,
            &mut sel,
            UiCommand::Command(Command::BuyUnit {
                at: c(2, 3),
                strength: 1,
            }),
        );
        assert!(g.undo.can_undo());
        g.state.game.status = GameStatus::Won;
        let (state, version) = (g.state.clone(), g.version);
        // Z, E, 1–4 / T / F (as the keys send them).
        for msg in [
            UiCommand::Undo,
            UiCommand::Command(Command::EndTurn),
            UiCommand::Strength(3),
            UiCommand::Tray(TrayItem::Unit),
            UiCommand::Tray(TrayItem::Tower),
        ] {
            send(&mut g, &mut sel, msg);
        }
        assert_eq!(g.state, state, "Z must not undo out of a win");
        assert_eq!(g.version, version);
        assert_eq!((sel.strength, sel.placing.is_none()), (1, true));
        // The overlay and the hint follow the status; RETRY starts the level again.
        let hud = snapshot(&g, &sel);
        assert_eq!(hud.status, Some(GameStatus::Won));
        assert!(!hud.human_turn);
        send(&mut g, &mut sel, UiCommand::Restart);
        assert_eq!(g.state.game.status, GameStatus::Playing);
        assert_eq!(g.state.game.round, 0);
    }

    // ------------------------------------------------------------ HUD gate

    #[test]
    fn the_gate_holds_one_frame_after_the_pointer_leaves() {
        let mut last = false;
        // (over a HUD node, a press begins) per frame.
        let frames = [
            (false, false),
            (true, true),
            (true, false),
            (false, false), // left: held one frame
            (false, false),
            (true, false),
            (false, false),
        ];
        let held: Vec<bool> = frames
            .iter()
            .map(|&(now, press)| ui_gate(&mut last, now, press).held)
            .collect();
        assert_eq!(held, [false, true, true, true, false, true, true]);
    }

    #[test]
    fn a_board_press_right_after_a_hud_tap_is_the_boards() {
        // Render on demand: HUD press, HUD release (the touch pointer still hovers until
        // `Last`), then the very next frame is the next touchstart, on the board.
        let mut last = false;
        assert_eq!(
            ui_gate(&mut last, true, true),
            PointerOverUi {
                now: true,
                held: true
            }
        );
        assert_eq!(
            ui_gate(&mut last, true, false),
            PointerOverUi {
                now: true,
                held: true
            }
        );
        let next = ui_gate(&mut last, false, true);
        // The press is not the HUD's, and a quick tap released in this same frame is a
        // board tap.
        assert_eq!(next, PointerOverUi::default());
    }

    #[test]
    fn pointer_over_ui_follows_any_pointer_over_a_hud_node_and_holds_a_frame() {
        use bevy::picking::backend::HitData;
        use bevy::picking::pointer::PointerId;
        let mut world = World::new();
        world.init_resource::<PointerOverUi>();
        world.init_resource::<HoverMap>();
        world.init_resource::<ButtonInput<MouseButton>>();
        world.init_resource::<Touches>();
        let camera = world.spawn_empty().id();
        // A HUD button with an icon child (hits can land on either).
        let button = world.spawn((Node::default(), Hovered(false))).id();
        let icon = world.spawn((Node::default(), ChildOf(button))).id();
        // A UI node without `Hovered` (a layout container) and a non-UI entity.
        let container = world.spawn(Node::default()).id();
        let other = world.spawn(Hovered(false)).id();
        // A registered system keeps its `Local` (the held frame) between runs.
        let system = world.register_system(pointer_over_ui);
        let frame = |world: &mut World, pointer: PointerId, hit: Option<Entity>, press: bool| {
            let mut mouse = world.resource_mut::<ButtonInput<MouseButton>>();
            mouse.clear();
            mouse.release_all();
            if press {
                mouse.press(MouseButton::Left);
            }
            let mut map = world.resource_mut::<HoverMap>();
            map.clear();
            if let Some(e) = hit {
                map.entry(pointer)
                    .or_default()
                    .insert(e, HitData::new(camera, 0.0, None, None));
            }
            world.run_system(system).unwrap();
            *world.resource::<PointerOverUi>()
        };
        let off = PointerOverUi::default();
        let on = PointerOverUi {
            now: true,
            held: true,
        };
        let held = PointerOverUi {
            now: false,
            held: true,
        };
        assert_eq!(frame(&mut world, PointerId::Mouse, None, false), off);
        assert_eq!(
            frame(&mut world, PointerId::Mouse, Some(container), false),
            off
        );
        assert_eq!(frame(&mut world, PointerId::Mouse, Some(other), false), off);
        // A touch (which `Hovered` itself ignores) on the button's icon.
        assert_eq!(
            frame(&mut world, PointerId::Touch(3), Some(icon), false),
            on
        );
        // The pointer leaves (a release, a panel closing): held one more frame only.
        assert_eq!(frame(&mut world, PointerId::Touch(3), None, false), held);
        assert_eq!(frame(&mut world, PointerId::Touch(3), None, false), off);
        // HUD tap, then a board press on the very next frame: not held.
        assert_eq!(frame(&mut world, PointerId::Mouse, Some(button), true), on);
        assert_eq!(frame(&mut world, PointerId::Mouse, Some(button), false), on);
        assert_eq!(frame(&mut world, PointerId::Mouse, None, true), off);
    }

    #[test]
    fn sheet_pan_lifts_the_focus_hex_above_the_sheet_only_when_needed() {
        let mut rig = CameraRig {
            target: Vec2::new(0.0, 0.0),
            zoom: 0.85,
            bounds: Rect::new(-50.0, -50.0, 50.0, 50.0),
            follows_default: true,
        };
        let (h, sheet) = (844.0, 369.0);
        let limit = h - sheet - SHEET_CLEARANCE;
        let s = PX_PER_UNIT * rig.zoom * PITCH_SIN;
        let near_edge_y = |rig: &CameraRig, focus: Vec2| {
            h / 2.0 - s * (focus.y - crate::geom::SQRT3 / 2.0 - rig.target.y)
        };
        // The hex at the centre of the view: its near edge (y ≈ 442) is above 451.
        assert_eq!(sheet_pan(&rig, Vec2::ZERO, h, sheet), None);
        // A capital low on the screen (4 units south of the centre).
        let focus = Vec2::new(1.5, -4.0);
        assert!(near_edge_y(&rig, focus) > limit);
        let zoom = rig.zoom;
        let d = sheet_pan(&rig, focus, h, sheet).expect("pans");
        assert_eq!(d.x, 0.0);
        assert!(d.y < 0.0, "content moves up");
        rig.pan_pixels(d);
        assert!((near_edge_y(&rig, focus) - limit).abs() < 1e-3);
        assert_eq!(rig.zoom, zoom, "never zooms (V9)");
        assert!(rig.follows_default);
        // Once lifted, opening again does not move it further.
        assert_eq!(sheet_pan(&rig, focus, h, sheet), None);
        // Landscape: a shorter window and sheet use the same rule.
        let l = 390.0 - 277.0 - SHEET_CLEARANCE;
        let mut rig = CameraRig {
            zoom: 0.62,
            target: Vec2::ZERO,
            ..rig
        };
        let d = sheet_pan(&rig, Vec2::new(0.0, -1.0), 390.0, 277.0).expect("pans");
        rig.pan_pixels(d);
        let y = 195.0
            - PX_PER_UNIT * 0.62 * PITCH_SIN * (-1.0 - crate::geom::SQRT3 / 2.0 - rig.target.y);
        assert!((y - l).abs() < 1e-3, "{y} vs {l}");
        // A sheet taller than the window: nothing sensible to do.
        assert_eq!(sheet_pan(&rig, Vec2::new(0.0, -9.0), 300.0, 290.0), None);
    }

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
