//! Antiyoy Grid — Bevy app: renders core state, sends commands.
//!
//! Native: `cargo run -p antiyoy-game`. Env: `ANTIYOY_SCREENSHOT=<path.png>` saves a
//! screenshot after a few frames and exits; `ANTIYOY_SIZE=390x844` sets the window;
//! `ANTIYOY_SELECT=i1,i2` selects that hex's unit (or, without a ready unit there, its
//! province); `ANTIYOY_PLACE=<item>[:strength]` (item `unit`, `tower`, `fortress`,
//! `farm` or `tree`) then enters placement for the selected province, sent as
//! `UiCommand`s; `ANTIYOY_REDUCED_MOTION=1`,
//! `ANTIYOY_PHONE=1` mimic those devices; `ANTIYOY_DPR=<f32>` emulates a device pixel
//! ratio (window scale-factor override; the board renders at `min(dpr, 2)`);
//! `ANTIYOY_SAFE_AREA=t,r,b,l` emulates safe-area insets (css px); `ANTIYOY_PROBE=1`
//! logs `probe:` lines for scripted play-throughs (`camera::probe`; web: `?probe` on a
//! bundle built with `ANTIYOY_PROBE=1 pwa/build.sh`);
//! `ANTIYOY_PLACEHOLDERS=1` skips the .glb models
//! (web: `?placeholders`); `ANTIYOY_ZOOM=<f32>` sets the starting zoom (clamped to
//! 0.7..1.6); `ANTIYOY_LOOK=i1,i2` centres the camera on that hex; `ANTIYOY_SHOWCASE=1`
//! fills the human's province with units 1-4, tower, fortress, farm, pine, palm and grave
//! (coordinates go to stderr as `showcase: ...`); `ANTIYOY_STATUS=won|lost` loads `LEVEL`
//! with every rival (won) or human (lost) hex turned neutral, then ends the first turn
//! through `UiCommand`, so core's end-of-turn check decides the result (the game-over
//! overlay; RETRY restarts the real level). `SHOWCASE`, `STATUS`, `SCREENSHOT`, `SELECT`,
//! `PLACE` and `LOOK` sessions neither resume nor write a save.
//! `ANTIYOY_AI=easy|normal|hard|expert|balancer|master` makes the rivals play that
//! difficulty instead of the level's (web: `?ai=<name>`); `ANTIYOY_AI_INSTANT=1` plays
//! every rival turn at once instead of one command per 0.12 s (web: `?ai=instant`).
//!
//! Screens (M6): a plain run opens on the title. `ANTIYOY_LEVEL=N` (web: `?level=N`)
//! starts campaign level N fresh, straight in the game (an unknown N warns and opens
//! the title); the dev setups above start in the game on `LEVEL`.
//! `ANTIYOY_SCREEN=title|levels` opens that screen instead (for screenshots: there is
//! no tapping a native window); it reads the save, for CONTINUE, but never writes one.

mod board;
mod camera;
mod floor;
mod geom;
mod hud;
mod intent;
mod materials;
mod models;
mod palette;
mod platform;
mod present;
mod progress;
mod screens;
mod storage;
mod tent;

use bevy::prelude::*;
use bevy::window::WindowResolution;
use bevy::winit::WinitSettings;

use board::*;
use camera::*;
use materials::MaterialLibrary;
use platform::Platform;
use screens::{SaveInfo, Screen};

fn asset_root() -> String {
    if cfg!(target_arch = "wasm32") {
        // Versioned path, served cache-first by the service worker.
        format!(
            "pkg/{}/assets",
            option_env!("ANTIYOY_BUILD").unwrap_or("dev")
        )
    } else {
        concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets").to_string()
    }
}

fn main() {
    let platform = Platform::detect();
    let mut resolution = WindowResolution::default();
    if let Some((w, h)) = std::env::var("ANTIYOY_SIZE").ok().and_then(|s| {
        let (w, h) = s.split_once('x')?;
        Some((w.parse().ok()?, h.parse().ok()?))
    }) {
        resolution = WindowResolution::new(w, h);
    }
    if let Some(dpr) = platform::dpr_override() {
        // Keep the logical size (ANTIYOY_SIZE or the default) and emulate the ratio:
        // the window gets `logical × dpr` physical pixels.
        let logical = resolution.size();
        resolution.set_scale_factor_override(Some(dpr));
        resolution.set(logical.x, logical.y);
    }
    // The level state replaced by a dev setup (`ANTIYOY_SHOWCASE`, `ANTIYOY_STATUS`).
    #[allow(unused_mut)]
    let mut replaced: Option<antiyoy_core::State> = None;
    // Dev sessions (the level state replaced, a scripted screenshot, selection,
    // placement or camera, or a screen opened by `ANTIYOY_SCREEN`) never write a save
    // (docs/decisions.md I10).
    #[allow(unused_mut)]
    let mut dev_state = false;
    #[cfg(not(target_arch = "wasm32"))]
    if dev_vars_set(|k| std::env::var_os(k).is_some()) {
        dev_state = true;
    }
    #[cfg(not(target_arch = "wasm32"))]
    if std::env::var("ANTIYOY_SHOWCASE").is_ok_and(|v| v != "0") {
        let mut state = level_state(LEVEL);
        showcase(&mut state);
        replaced = Some(state);
        dev_state = true;
    }
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(lost) = forced_end() {
        replaced = Some(level_without(lost));
        dev_state = true;
    }
    let storage = storage::platform_storage();
    let mut note = None;
    let saved = storage
        .load(storage::SAVE_KEY)
        .and_then(|json| match storage::decode(&json) {
            Some(save) => Some(save),
            None => {
                note = Some("save: ignoring unreadable save");
                None
            }
        });
    let info = saved.as_ref().map(SaveInfo::of);
    let deep_link = platform
        .level
        .filter(|&n| antiyoy_levels::campaign().iter().any(|l| l.number == n));
    let bad_link = platform.level.filter(|_| deep_link.is_none());
    let mut resume = |save: storage::SaveGame| {
        note = Some(match save.level {
            LEVEL => "save: resumed level 37",
            _ => "save: resumed",
        });
        let seed = seed_for(save.level);
        GameRes::resume(save, seed)
    };
    // The screen to open on and its game. The title and the level select hold the saved
    // game (CONTINUE resumes it); a deep link or a dev setup plays a fresh one.
    let (screen, game) = if let Some(screen) = screen_override() {
        (screen, saved.map(&mut resume))
    } else if let Some(n) = deep_link {
        (Screen::Playing, Some(GameRes::start_level(n)))
    } else if let Some(state) = replaced {
        (Screen::Playing, Some(GameRes::new(state, seed_for(LEVEL))))
    } else if dev_state {
        (Screen::Playing, None)
    } else {
        (Screen::Title, saved.map(&mut resume))
    };
    let game = game
        .unwrap_or_else(|| GameRes::start_level(LEVEL))
        .with_ai(platform.ai_override);
    let sync = SaveSync {
        enabled: !dev_state,
        saved: game.version,
        note,
        info,
        progress: progress::load_progress(&*storage),
    };

    let mut app = App::new();
    app.insert_resource(ClearColor(palette::srgb(palette::VOID)))
        .insert_resource(WinitSettings::desktop_app())
        .insert_resource(platform)
        .insert_resource(game)
        .insert_resource(sync)
        .insert_resource(storage::GameStorage(storage))
        .init_resource::<Selection>()
        .init_resource::<HudSnapshot>()
        .init_resource::<PointerOverUi>()
        .init_resource::<BoardIndex>()
        .init_resource::<MaterialLibrary>()
        .add_message::<UiCommand>()
        .add_plugins(
            DefaultPlugins
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: "Antiyoy Grid".into(),
                        canvas: Some("#game".into()),
                        fit_canvas_to_parent: true,
                        prevent_default_event_handling: true,
                        resolution,
                        ..default()
                    }),
                    ..default()
                })
                .set(AssetPlugin {
                    file_path: asset_root(),
                    meta_check: bevy::asset::AssetMetaCheck::Never,
                    ..default()
                }),
        )
        .add_plugins(floor::FloorPlugin)
        .add_plugins(hud::HudPlugin);
    screens::add(&mut app, screen);
    if let Some(n) = bad_link {
        app.add_systems(Startup, move || {
            warn!("level: {n} is no campaign level; opening the title")
        });
    }
    app.add_systems(
        Startup,
        (
            log_save_note,
            log_ai,
            models::setup_models,
            (present::setup_present, setup_camera, floor::spawn_floor).chain(),
        ),
    )
    .add_systems(
        Update,
        (
            platform::refresh_safe_area,
            present::resize_target,
            models::load_gltf_models,
            pointer_over_ui,
            handle_input.run_if(in_state(Screen::Playing)),
            follow_window_zoom,
            apply_ui_commands,
            screens::apply_screen_commands,
            step_rivals.run_if(in_state(Screen::Playing)),
            keep_focus_above_sheet,
            sync_board.run_if(in_state(Screen::Playing)),
            sync_hud,
            screens::sync_screen,
            animate_units,
            apply_rig,
            floor::follow_camera,
            redraw_policy,
            log_frame_rate,
            log_window,
            log_first_frame,
        )
            .chain(),
    );
    // The HUD runs once the snapshot (`sync_hud`) and the pulse phase (`animate_units`)
    // are this frame's.
    app.configure_sets(Update, hud::HudSystems.after(animate_units));
    if probe_enabled() {
        // Once transforms and projections are final for the frame.
        app.add_systems(
            PostUpdate,
            (
                probe
                    .after(bevy::transform::TransformSystems::Propagate)
                    .after(bevy::camera::CameraUpdateSystems),
                hud::probe_ui.after(bevy::ui::UiSystems::Layout),
            ),
        );
    }
    dev::add(&mut app);
    app.run();
}

/// Dev level setup (not a game action): replace the human's biggest province's contents,
/// except the capital, with one of each model, nearest the capital first.
#[cfg(not(target_arch = "wasm32"))]
fn showcase(state: &mut antiyoy_core::State) {
    use antiyoy_core::{Object, Unit};
    let Some(pi) = (0..state.provinces.len())
        .filter(|&i| state.provinces[i].fraction == 0)
        .max_by_key(|&i| state.provinces[i].size())
    else {
        return;
    };
    // Rich enough that turn-start upkeep does not turn the showcase units into graves.
    state.provinces[pi].money = 100_000;
    let p = &state.provinces[pi];
    let Some(cap) = p.capital(&state.field) else {
        return;
    };
    let cw = antiyoy_core::Coord::world_position(cap);
    let mut hexes: Vec<_> = p.hexes.iter().copied().filter(|&c| c != cap).collect();
    hexes.sort_by(|a, b| {
        let d = |c: &antiyoy_core::Coord| {
            let w = c.world_position();
            (w.0 - cw.0).powi(2) + (w.1 - cw.1).powi(2)
        };
        d(a).total_cmp(&d(b)).then((a.i1, a.i2).cmp(&(b.i1, b.i2)))
    });
    for &c in &hexes {
        let h = state.field.hex_mut(c);
        h.object = Object::None;
        h.unit = None;
    }
    let plan: [(&str, Object, u8); 9] = [
        ("peasant", Object::None, 1),
        ("spearman", Object::None, 2),
        ("baron", Object::None, 3),
        ("knight", Object::None, 4),
        ("tower", Object::Tower, 0),
        ("fortress", Object::StrongTower, 0),
        ("farm", Object::Farm, 0),
        ("pine", Object::Pine, 0),
        ("palm", Object::Palm, 0),
    ];
    if hexes.len() < plan.len() {
        eprintln!("showcase: province has only {} free hexes", hexes.len());
    }
    eprintln!("showcase: capital at {},{}", cap.i1, cap.i2);
    for (&c, (name, obj, strength)) in hexes.iter().zip(plan) {
        let h = state.field.hex_mut(c);
        h.object = obj;
        if strength > 0 {
            h.unit = Some(Unit::new(strength, true));
        }
        eprintln!("showcase: {name} at {},{}", c.i1, c.i2);
    }
    // The grave goes on a rival hex: `start` runs only the human's turn start, which
    // turns the human's graves into palms (R12) before the first frame.
    let rival = (0..state.provinces.len())
        .filter(|&i| !matches!(state.provinces[i].fraction, 0 | 7))
        .find_map(|i| {
            let p = &state.provinces[i];
            let cap = p.capital(&state.field);
            p.hexes.iter().copied().find(|&c| {
                Some(c) != cap && {
                    let h = state.field.hex(c);
                    h.object == Object::None && h.unit.is_none()
                }
            })
        });
    match rival {
        Some(c) => {
            state.field.hex_mut(c).object = Object::Grave;
            eprintln!("showcase: grave at {},{} (rival hex)", c.i1, c.i2);
        }
        None => eprintln!("showcase: no rival hex for the grave"),
    }
    if let Err(e) = antiyoy_core::invariants::check(state) {
        eprintln!("showcase: invariants violated: {e:?}");
    }
}

/// Native dev env vars that act on the loaded game without replacing it: their mere
/// presence makes the session a dev session, so it never writes a save (and, in the
/// game, plays a fresh `LEVEL` rather than resuming the developer's save; the screens
/// `ANTIYOY_SCREEN` opens read it for CONTINUE). `ANTIYOY_SHOWCASE` and `ANTIYOY_STATUS`
/// count too (they replace the level state; see `main`).
#[cfg(not(target_arch = "wasm32"))]
const DEV_VARS: [&str; 5] = [
    "ANTIYOY_SCREENSHOT",
    "ANTIYOY_SELECT",
    "ANTIYOY_PLACE",
    "ANTIYOY_LOOK",
    "ANTIYOY_SCREEN",
];

/// Whether any of [`DEV_VARS`] is set, by `is_set`.
#[cfg(not(target_arch = "wasm32"))]
fn dev_vars_set(is_set: impl Fn(&str) -> bool) -> bool {
    DEV_VARS.iter().any(|k| is_set(k))
}

/// `ANTIYOY_SCREEN=title|levels`: open on that screen (native only).
fn screen_override() -> Option<Screen> {
    #[cfg(not(target_arch = "wasm32"))]
    match std::env::var("ANTIYOY_SCREEN").ok()?.as_str() {
        "title" => return Some(Screen::Title),
        "levels" => return Some(Screen::Levels),
        other => eprintln!("ANTIYOY_SCREEN: expected title or levels, got {other:?}"),
    }
    None
}

/// `ANTIYOY_STATUS`: `Some(false)` for `won`, `Some(true)` for `lost`.
#[cfg(not(target_arch = "wasm32"))]
fn forced_end() -> Option<bool> {
    match std::env::var("ANTIYOY_STATUS").ok()?.as_str() {
        "won" => Some(false),
        "lost" => Some(true),
        other => {
            eprintln!("ANTIYOY_STATUS: expected won or lost, got {other:?}");
            None
        }
    }
}

/// Dev level setup (not a game action): the bundled level with every rival hex (or,
/// with `lost`, every human hex) turned neutral and stripped of its buildings and
/// units, before the loader detects provinces. The first END TURN then wins (no rival
/// province left) or loses (no human province) through core's own check.
#[cfg(not(target_arch = "wasm32"))]
fn level_without(lost: bool) -> antiyoy_core::State {
    use antiyoy_core::Object;
    use antiyoy_core::rules::{NEUTRAL_FRACTION, PLAYER_FRACTION};
    let mut level = antiyoy_levels::bundled(LEVEL).expect("bundled level");
    for h in &mut level.hexes {
        let gone = if lost {
            h.fraction == PLAYER_FRACTION
        } else {
            h.fraction != PLAYER_FRACTION && h.fraction != NEUTRAL_FRACTION
        };
        if gone {
            h.fraction = NEUTRAL_FRACTION;
            h.unit = None;
            if matches!(
                h.object,
                Object::Town | Object::Tower | Object::StrongTower | Object::Farm
            ) {
                h.object = Object::None;
            }
        }
    }
    eprintln!(
        "status: level {LEVEL} without {} land; ending the first turn",
        if lost { "human" } else { "rival" }
    );
    antiyoy_levels::load_level(&level, seed_for(LEVEL))
}

/// Native-only helpers for screenshots and inspection.
mod dev {
    use super::*;

    #[cfg(not(target_arch = "wasm32"))]
    pub fn add(app: &mut App) {
        if let Ok(spec) = std::env::var("ANTIYOY_SELECT") {
            let c: Vec<i32> = spec
                .split(',')
                .filter_map(|s| s.trim().parse().ok())
                .collect();
            if let [i1, i2] = c[..] {
                app.add_systems(
                    Startup,
                    move |game: Res<GameRes>, mut sel: ResMut<Selection>| {
                        let at = antiyoy_core::Coord::new(i1, i2);
                        let ready = game
                            .state
                            .field
                            .land(at)
                            .and_then(|h| h.unit)
                            .is_some_and(|u| u.ready);
                        if ready {
                            select_unit(&game.state, &mut sel, at, 0.0);
                        } else {
                            select_province(&mut sel, at);
                        }
                    },
                );
            }
        }
        if let Ok(spec) = std::env::var("ANTIYOY_PLACE") {
            use intent::TrayItem;
            let (item, strength) = spec.split_once(':').unwrap_or((&spec, "1"));
            let item = match item {
                "unit" => Some(TrayItem::Unit),
                "tower" => Some(TrayItem::Tower),
                "fortress" => Some(TrayItem::Fortress),
                "farm" => Some(TrayItem::Farm),
                "tree" => Some(TrayItem::Tree),
                _ => None,
            };
            match (item, strength.parse::<u8>()) {
                (Some(item), Ok(strength)) => {
                    app.add_systems(Startup, move |mut out: MessageWriter<UiCommand>| {
                        out.write(UiCommand::Strength(strength));
                        out.write(UiCommand::Tray(item));
                    });
                }
                _ => eprintln!("ANTIYOY_PLACE: expected <item>[:strength], got {spec:?}"),
            }
        }
        if forced_end().is_some() {
            app.add_systems(Startup, |mut out: MessageWriter<UiCommand>| {
                out.write(UiCommand::Command(antiyoy_core::Command::EndTurn));
            });
        }
        if let Ok(path) = std::env::var("ANTIYOY_SCREENSHOT") {
            use bevy::render::view::screenshot::{Screenshot, save_to_disk};
            app.insert_resource(WinitSettings::game());
            app.add_systems(
                Update,
                move |mut n: Local<u32>,
                      mut commands: Commands,
                      mut exit: MessageWriter<AppExit>,
                      mut redraw: MessageWriter<bevy::window::RequestRedraw>| {
                    // Keep frames coming even when nothing animates (reactive mode).
                    redraw.write(bevy::window::RequestRedraw);
                    *n += 1;
                    if *n == 40 {
                        commands
                            .spawn(Screenshot::primary_window())
                            .observe(save_to_disk(path.clone()));
                    }
                    if *n == 70 {
                        exit.write(AppExit::Success);
                    }
                },
            );
        }
    }

    #[cfg(target_arch = "wasm32")]
    pub fn add(_app: &mut App) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    /// docs/decisions.md I10: a scripted screenshot, selection, placement or camera is a
    /// dev session, so it never loads or clobbers the developer's save.
    #[test]
    fn scripted_dev_vars_make_a_dev_session() {
        for var in [
            "ANTIYOY_SCREENSHOT",
            "ANTIYOY_SELECT",
            "ANTIYOY_PLACE",
            "ANTIYOY_LOOK",
            "ANTIYOY_SCREEN",
        ] {
            assert!(dev_vars_set(|k| k == var), "{var}");
        }
        assert!(!dev_vars_set(|_| false));
        // Platform emulation alone is a normal session that saves.
        for var in [
            "ANTIYOY_SIZE",
            "ANTIYOY_PHONE",
            "ANTIYOY_DPR",
            "ANTIYOY_REDUCED_MOTION",
            "ANTIYOY_SAFE_AREA",
            "ANTIYOY_PROBE",
            "ANTIYOY_LEVEL",
        ] {
            assert!(!dev_vars_set(|k| k == var), "{var}");
        }
    }
}
