//! The board: holds the core game, applies commands (the seam the HUD will use),
//! and keeps entities in sync with core state — tiles, pieces, Light Tents,
//! selection overlays and the unit-state animation.

use std::collections::HashMap;
use std::f32::consts::TAU;
use std::time::Duration;

use antiyoy_ai::{Ai, RandomAi};
use antiyoy_core::units::MoveKind;
use antiyoy_core::{Command, Coord, GameStatus, Object, State, UndoStack, legal_moves};
use bevy::prelude::*;
use bevy::window::RequestRedraw;
use bevy::winit::{UpdateMode, WinitSettings};

use crate::geom::{p, polar};
use crate::materials::{MatKey, MaterialLibrary, Variant};
use crate::models::*;
use crate::palette::{emission, fraction_color};
use crate::platform::Platform;
use crate::present::BoardTarget;
use crate::tent::{FaceState, face_angle, face_states, faces_at_corner};

/// One global clock for every ready-unit pulse (and the END TURN pulse).
pub const PULSE_PERIOD: f32 = 1.6;
const LIFT: f32 = 0.10;
const LIFT_TIME: f32 = 0.12;

// ------------------------------------------------------------------ game + seam

#[derive(Resource)]
pub struct GameRes {
    pub state: State,
    pub undo: UndoStack,
    /// Bumped on every state change; views rebuild from it.
    pub version: u64,
    /// The fraction the local human plays (always 0 in the campaign).
    pub human: u8,
    ai: RandomAi,
}

impl GameRes {
    pub fn new(mut state: State, seed: u64) -> Self {
        antiyoy_core::start(&mut state);
        Self {
            state,
            undo: UndoStack::new(),
            version: 1,
            human: 0,
            ai: RandomAi::new(seed ^ 0xA1),
        }
    }

    pub fn is_human_turn(&self) -> bool {
        self.state.game.current_turn == self.human && self.state.game.status == GameStatus::Playing
    }
}

/// What a HUD (or input) may ask for. The HUD only ever reads [`HudSnapshot`] and
/// sends these — Bevy UI or an HTML overlay can sit on either side of this seam.
#[derive(Message, Clone, Copy, Debug)]
pub enum UiCommand {
    Command(Command),
    Undo,
}

/// Read-only view of the game for the HUD.
#[derive(Resource, Default, Clone, Debug)]
pub struct HudSnapshot {
    pub current_turn: u8,
    pub round: u32,
    pub status: Option<GameStatus>,
    pub human_turn: bool,
    /// Any of the human's units can still act; when false, END TURN pulses.
    pub any_unit_ready: bool,
    /// Phase of the shared 1.6 s pulse clock, 0..1 (for the END TURN pulse).
    pub pulse_phase: f32,
    pub can_undo: bool,
    /// Funds and profit per turn of the selected unit's province.
    pub selected_funds: Option<(i32, i32)>,
}

#[derive(Resource, Default)]
pub struct Selection {
    pub unit: Option<Coord>,
    pub moves: Vec<(Coord, MoveKind)>,
    /// `Time::elapsed_secs` when selected (for the lift).
    pub since: f32,
}

pub fn apply_ui_commands(
    mut msgs: MessageReader<UiCommand>,
    mut game: ResMut<GameRes>,
    mut selection: ResMut<Selection>,
) {
    for msg in msgs.read() {
        let g = &mut *game;
        let result = match *msg {
            UiCommand::Undo => {
                if g.undo.undo(&mut g.state) {
                    Ok(())
                } else {
                    Err("nothing to undo".to_string())
                }
            }
            UiCommand::Command(cmd) => g
                .undo
                .apply(&mut g.state, cmd)
                .map(drop)
                .map_err(|e| e.to_string()),
        };
        match result {
            Ok(()) => {
                g.version += 1;
                *selection = Selection::default();
            }
            Err(e) => warn!("{msg:?} rejected: {e}"),
        }
        // Rival fractions play their whole turn through the stub AI.
        let mut guard = 0;
        while g.state.game.status == GameStatus::Playing
            && g.state.game.current_turn != g.human
            && guard < 500
        {
            let cmd = g.ai.next_command(&g.state);
            if antiyoy_core::apply(&mut g.state, cmd).is_err() {
                let _ = antiyoy_core::apply(&mut g.state, Command::EndTurn);
            }
            guard += 1;
            g.version += 1;
        }
    }
}

// ------------------------------------------------------------------- unit state

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UnitVis {
    Ready,
    Selected,
    Spent,
    Rival,
}

/// The unit-state rules from asset-spec.md sheet 13.
pub fn unit_vis(game: &GameRes, sel: &Selection, at: Coord, fraction: u8, ready: bool) -> UnitVis {
    if !game.is_human_turn() || fraction != game.human {
        UnitVis::Rival
    } else if sel.unit == Some(at) {
        UnitVis::Selected
    } else if ready {
        UnitVis::Ready
    } else {
        UnitVis::Spent
    }
}

fn unit_part_variant(vis: UnitVis, reduced_motion: bool) -> impl Fn(MatKey) -> Option<Variant> {
    move |k| match (vis, k) {
        (UnitVis::Spent, MatKey::BaseDisc) => None,
        (UnitVis::Spent, MatKey::Cap | MatKey::Edge) => Some(Variant::Spent),
        (UnitVis::Ready, MatKey::Cap) if !reduced_motion => Some(Variant::Breathing),
        _ => Some(Variant::Normal),
    }
}

// ------------------------------------------------------------------- views

#[derive(Component)]
pub struct TileView {
    pub coord: Coord,
    look: (u8, Variant),
}

#[derive(Component)]
pub struct UnitView {
    pub vis: UnitVis,
}

#[derive(Component)]
pub struct ReadyRing;

#[derive(Component)]
pub struct TentView;

#[derive(Component)]
pub struct Overlay;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct PieceSig {
    object: Object,
    fraction: u8,
    unit: Option<(u8, UnitVis)>,
}

#[derive(Resource, Default)]
pub struct BoardIndex {
    pieces: HashMap<Coord, (PieceSig, Entity)>,
    seen: (u64, u64, Option<Coord>, bool),
    tiles_spawned: bool,
}

pub fn world(c: Coord) -> Vec3 {
    let (x, n) = c.world_position();
    p(x, n, 0.0)
}

#[allow(clippy::too_many_arguments)]
pub fn sync_board(
    mut commands: Commands,
    game: Res<GameRes>,
    selection: Res<Selection>,
    lib: Res<ModelLibrary>,
    platform: Res<Platform>,
    mut mats: ResMut<MaterialLibrary>,
    mut assets: ResMut<Assets<StandardMaterial>>,
    mut index: ResMut<BoardIndex>,
    mut tiles: Query<(Entity, &mut TileView, &Children)>,
    mut parts: Query<(&Part, &mut MeshMaterial3d<StandardMaterial>)>,
    tents: Query<Entity, With<TentView>>,
    overlays: Query<Entity, With<Overlay>>,
    mut hud: ResMut<HudSnapshot>,
) {
    let key = (
        game.version,
        lib.version,
        selection.unit,
        platform.reduced_motion,
    );
    if index.seen == key && index.tiles_spawned {
        return;
    }
    let lib_changed = index.seen.1 != lib.version;
    index.seen = key;
    let state = &game.state;
    let mats = &mut *mats;
    let assets = &mut *assets;

    // Tiles: spawned once, re-materialed when ownership or highlight changes.
    let in_range = |c: Coord| {
        selection
            .moves
            .iter()
            .any(|&(t, k)| t == c && k != MoveKind::Attack)
    };
    let look_of = |c: Coord, fraction: u8| {
        let v = if selection.unit == Some(c) {
            Variant::Selected
        } else if in_range(c) {
            Variant::Range
        } else {
            Variant::Normal
        };
        (fraction, v)
    };
    if !index.tiles_spawned || lib_changed {
        for (e, _, _) in &tiles {
            commands.entity(e).despawn();
        }
        for hex in state.field.active_hexes() {
            let look = look_of(hex.coord, hex.fraction);
            let e = spawn_model(
                &mut commands,
                &lib,
                mats,
                assets,
                "tile_hex",
                Some(look.0),
                Transform::from_translation(world(hex.coord)),
                tile_variant(look.1),
            );
            commands.entity(e).insert(TileView {
                coord: hex.coord,
                look,
            });
        }
        index.tiles_spawned = true;
    } else {
        for (_, mut tile, children) in &mut tiles {
            let hex = state.field.hex(tile.coord);
            let look = look_of(tile.coord, hex.fraction);
            if tile.look == look {
                continue;
            }
            tile.look = look;
            for child in children.iter() {
                if let Ok((part, mut mat)) = parts.get_mut(child) {
                    let v = tile_variant(look.1)(part.0).unwrap_or(Variant::Normal);
                    mat.0 = mats.get(assets, part.0, Some(look.0), v);
                }
            }
        }
    }

    // Pieces: respawned per hex when what stands there (or its unit state) changes.
    let mut alive = Vec::new();
    for hex in state.field.active_hexes() {
        let unit = hex.unit.map(|u| {
            (
                u.strength,
                unit_vis(&game, &selection, hex.coord, hex.fraction, u.ready),
            )
        });
        let sig = PieceSig {
            object: hex.object,
            fraction: hex.fraction,
            unit,
        };
        if hex.object == Object::None && unit.is_none() {
            continue;
        }
        alive.push(hex.coord);
        if let Some((old, e)) = index.pieces.get(&hex.coord) {
            if *old == sig && !lib_changed {
                continue;
            }
            commands.entity(*e).despawn();
        }
        let root = commands
            .spawn((
                Transform::from_translation(world(hex.coord)),
                Visibility::default(),
            ))
            .id();
        let building = match hex.object {
            Object::Town => Some("bld_town"),
            Object::Farm => Some("bld_farm"),
            Object::Tower => Some("bld_tower"),
            Object::StrongTower => Some("bld_fortress"),
            Object::Pine => Some("nat_pine"),
            Object::Palm => Some("nat_palm"),
            Object::Grave => Some("nat_grave"),
            Object::None => None,
        };
        if let Some(name) = building {
            let tint = hex.object.is_building().then_some(hex.fraction);
            let b = spawn_model(
                &mut commands,
                &lib,
                mats,
                assets,
                name,
                tint,
                Transform::IDENTITY,
                |_| Some(Variant::Normal),
            );
            commands.entity(root).add_child(b);
        }
        if let Some((strength, vis)) = unit {
            let name = UNITS[strength as usize - 1].name;
            let tint = Some(hex.fraction);
            let u = spawn_model(
                &mut commands,
                &lib,
                mats,
                assets,
                name,
                tint,
                Transform::IDENTITY,
                unit_part_variant(vis, platform.reduced_motion),
            );
            commands.entity(u).insert(UnitView { vis });
            commands.entity(root).add_child(u);
            if vis == UnitVis::Ready {
                let (ring, v, scale) = if platform.reduced_motion {
                    ("fx_ready_ring_static", Variant::Static, 1.0)
                } else {
                    ("fx_ready_ring", Variant::Normal, READY_RING_R0)
                };
                let r = spawn_model(
                    &mut commands,
                    &lib,
                    mats,
                    assets,
                    ring,
                    tint,
                    Transform::from_scale(Vec3::new(scale, 1.0, scale)),
                    |_| Some(v),
                );
                if !platform.reduced_motion {
                    commands.entity(r).insert(ReadyRing);
                }
                commands.entity(root).add_child(r);
            }
        }
        index.pieces.insert(hex.coord, (sig, root));
    }
    let gone: Vec<Coord> = index
        .pieces
        .keys()
        .copied()
        .filter(|c| !alive.contains(c))
        .collect();
    for c in gone {
        if let Some((_, e)) = index.pieces.remove(&c) {
            commands.entity(e).despawn();
        }
    }

    // Light Tents: rebuilt whenever anything changes (cheap; recomputes face states).
    for e in &tents {
        commands.entity(e).despawn();
    }
    for hex in state.field.active_hexes().filter(|h| h.contains_tower()) {
        spawn_tent(
            &mut commands,
            &lib,
            mats,
            assets,
            state,
            hex.coord,
            hex.object == Object::StrongTower,
        );
    }

    // Selection overlays: dashed ring on the selected tile, dashed inset on attack targets.
    for e in &overlays {
        commands.entity(e).despawn();
    }
    if let Some(sel) = selection.unit {
        let e = spawn_model(
            &mut commands,
            &lib,
            mats,
            assets,
            "fx_select_ring",
            None,
            Transform::from_translation(world(sel)),
            |_| Some(Variant::Normal),
        );
        commands.entity(e).insert(Overlay);
        for &(c, k) in &selection.moves {
            if k == MoveKind::Attack {
                let e = spawn_model(
                    &mut commands,
                    &lib,
                    mats,
                    assets,
                    "fx_attack_hex",
                    None,
                    Transform::from_translation(world(c)),
                    |_| Some(Variant::Normal),
                );
                commands.entity(e).insert(Overlay);
            }
        }
    }

    // HUD snapshot.
    let human = game.human;
    hud.current_turn = state.game.current_turn;
    hud.round = state.game.round;
    hud.status = Some(state.game.status);
    hud.human_turn = game.is_human_turn();
    hud.any_unit_ready = hud.human_turn && state.ready_units(human).next().is_some();
    hud.can_undo = game.undo.can_undo();
    hud.selected_funds = selection.unit.and_then(|c| state.province_at(c)).map(|p| {
        (
            p.money,
            antiyoy_core::economy::province_profit(&state.field, p),
        )
    });
}

fn tile_variant(v: Variant) -> impl Fn(MatKey) -> Option<Variant> {
    move |k| match k {
        MatKey::TileTop => Some(v),
        MatKey::TileRim if v == Variant::Selected => Some(Variant::Selected),
        _ => Some(Variant::Normal),
    }
}

fn spawn_tent(
    commands: &mut Commands,
    lib: &ModelLibrary,
    mats: &mut MaterialLibrary,
    assets: &mut Assets<StandardMaterial>,
    state: &State,
    at: Coord,
    fort: bool,
) {
    let owner = state.field.hex(at).fraction;
    let apex_h = if fort { FORT_APEX } else { TOWER_APEX };
    let base = world(at);
    let apex = base + Vec3::Y * apex_h;
    let root = commands
        .spawn((Transform::IDENTITY, Visibility::default(), TentView))
        .id();
    let mut add = |commands: &mut Commands, name: &str, tint: Option<u8>, t: Transform| {
        let e = spawn_model(commands, lib, mats, assets, name, tint, t, |_| {
            Some(Variant::Normal)
        });
        commands.entity(root).add_child(e);
    };
    let states = face_states(&state.field, at);
    for (i, s) in states.iter().enumerate() {
        let rot = Quat::from_rotation_y((face_angle(i) - 90.0).to_radians());
        let base_t = Transform::from_translation(base + polar(TENT_APOTHEM, face_angle(i), 0.012))
            .with_rotation(rot);
        match *s {
            FaceState::Active => {
                add(
                    commands,
                    if fort { "tent_face_fort" } else { "tent_face" },
                    Some(owner),
                    Transform::from_translation(apex).with_rotation(rot),
                );
                add(commands, "tent_base", Some(owner), base_t);
            }
            FaceState::Offline { fraction } => {
                add(
                    commands,
                    if fort {
                        "tent_offline_fort"
                    } else {
                        "tent_offline"
                    },
                    None,
                    Transform::from_translation(apex).with_rotation(rot),
                );
                add(commands, "tent_base_dashed", Some(fraction), base_t);
            }
            FaceState::None => {}
        }
    }
    // Ribs along the tent edges where at least one adjacent face is lit.
    for k in 0..6 {
        if faces_at_corner(k)
            .iter()
            .any(|&i| states[i] == FaceState::Active)
        {
            let corner = base + polar(TENT_CORNER, 60.0 * k as f32, 0.0);
            let d = corner - apex;
            let t = Transform::from_translation(apex)
                .with_rotation(Quat::from_rotation_arc(Vec3::Y, d.normalize()))
                .with_scale(Vec3::new(1.0, d.length(), 1.0));
            add(commands, "tent_edge", Some(owner), t);
        }
    }
    add(
        commands,
        if fort {
            "tent_crystal_fort"
        } else {
            "tent_crystal"
        },
        Some(owner),
        Transform::from_translation(apex),
    );
}

// ------------------------------------------------------------------- animation

/// Pulse: ring radius 0.34 → 0.60 and alpha 0.8 → 0 over 1.6 s; caps breathe
/// 5.0 ↔ 3.0 on the same clock. Selected units lift 0.10 over 120 ms (ease-out).
#[allow(clippy::too_many_arguments)]
pub fn animate_units(
    time: Res<Time>,
    selection: Res<Selection>,
    platform: Res<Platform>,
    mats: Res<MaterialLibrary>,
    mut assets: ResMut<Assets<StandardMaterial>>,
    mut rings: Query<&mut Transform, (With<ReadyRing>, Without<UnitView>)>,
    mut units: Query<(&UnitView, &mut Transform), Without<ReadyRing>>,
    mut hud: ResMut<HudSnapshot>,
) {
    let t = time.elapsed_secs();
    let phase = (t / PULSE_PERIOD).fract();
    hud.pulse_phase = phase;
    if !platform.reduced_motion {
        let radius = READY_RING_R0 + (READY_RING_R1 - READY_RING_R0) * phase;
        for mut tf in &mut rings {
            tf.scale = Vec3::new(radius, 1.0, radius);
        }
        let alpha = 0.8 * (1.0 - phase);
        for (_, h) in mats.instances(MatKey::ReadyRing, Variant::Normal) {
            if let Some(mut m) = assets.get_mut(h) {
                m.base_color.set_alpha(alpha);
            }
        }
        let breath = 4.0 + (TAU * phase).cos();
        for (tint, h) in mats.instances(MatKey::Cap, Variant::Breathing) {
            if let (Some(mut m), Some(f)) = (assets.get_mut(h), tint) {
                m.emissive = emission(fraction_color(f), breath);
            }
        }
    }
    let lift = LIFT * ease_out(((t - selection.since) / LIFT_TIME).clamp(0.0, 1.0));
    for (view, mut tf) in &mut units {
        let y = if view.vis == UnitVis::Selected {
            lift
        } else {
            0.0
        };
        if tf.translation.y != y {
            tf.translation.y = y;
        }
    }
}

fn ease_out(x: f32) -> f32 {
    1.0 - (1.0 - x).powi(3)
}

/// Render on demand: redraw at ~30 fps only while something animates (ready
/// pulses, the selection lift); otherwise wait for input.
pub fn redraw_policy(
    time: Res<Time>,
    selection: Res<Selection>,
    platform: Res<Platform>,
    rings: Query<(), With<ReadyRing>>,
    mut winit: ResMut<WinitSettings>,
    mut redraw: MessageWriter<RequestRedraw>,
) {
    let pulsing = !platform.reduced_motion && !rings.is_empty();
    let lifting =
        selection.unit.is_some() && time.elapsed_secs() - selection.since < LIFT_TIME + 0.05;
    let mode = if pulsing {
        UpdateMode::reactive(Duration::from_secs_f32(1.0 / platform.pulse_fps))
    } else {
        UpdateMode::reactive_low_power(Duration::from_secs(30))
    };
    if winit.focused_mode != mode {
        winit.focused_mode = mode;
        winit.unfocused_mode = mode;
    }
    if lifting {
        redraw.write(RequestRedraw);
    }
}

/// Logs the window's physical/logical size and scale factor, and the board's render
/// target (DPR cap, present.rs), whenever they change.
pub fn log_window(
    window: Single<&Window, Changed<Window>>,
    target: Res<BoardTarget>,
    mut last: Local<(u32, u32, f32)>,
    mut last_target: Local<(UVec2, f32)>,
) {
    let r = &window.resolution;
    let key = (r.physical_width(), r.physical_height(), r.scale_factor());
    if *last != key {
        *last = key;
        info!(
            "window: physical {}x{}, logical {}x{}, scale factor {} (override {:?})",
            key.0,
            key.1,
            r.width(),
            r.height(),
            key.2,
            r.scale_factor_override()
        );
    }
    let t = (target.physical, target.scale);
    if *last_target != t {
        *last_target = t;
        info!(
            "target: {}x{} px, scale {}, logical {}x{}",
            t.0.x,
            t.0.y,
            t.1,
            t.0.x as f32 / t.1,
            t.0.y as f32 / t.1
        );
    }
}

/// Logs `first frame` on the second `Update` run (the first presented frame); the headless
/// check times it for time-to-first-frame.
pub fn log_first_frame(mut n: Local<u32>) {
    *n += 1;
    if *n == 2 {
        info!("first frame");
    }
}

/// Frames per second over 5 s windows, logged (the redraw cap is measured from this).
pub fn log_frame_rate(
    time: Res<Time<Real>>,
    mut acc: Local<(f32, u32)>,
    rings: Query<(), With<ReadyRing>>,
) {
    acc.0 += time.delta_secs();
    acc.1 += 1;
    if acc.0 >= 5.0 {
        info!(
            "frames: {:.1} fps over {:.1}s (pulsing: {})",
            acc.1 as f32 / acc.0,
            acc.0,
            !rings.is_empty()
        );
        *acc = (0.0, 0);
    }
}

pub fn select_unit(state: &State, sel: &mut Selection, at: Coord, now: f32) {
    *sel = Selection {
        unit: Some(at),
        moves: legal_moves(state, at),
        since: now,
    };
}

/// The world-space bounds of the board's land (x, north).
pub fn board_bounds(state: &State) -> Rect {
    let mut r = Rect {
        min: Vec2::splat(f32::MAX),
        max: Vec2::splat(f32::MIN),
    };
    for h in state.field.active_hexes() {
        let (x, n) = h.coord.world_position();
        r = r.union_point(Vec2::new(x, n));
    }
    r
}
