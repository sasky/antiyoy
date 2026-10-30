//! Antiyoy Grid — Bevy app: renders core state, sends commands.
//!
//! Native: `cargo run -p antiyoy-game`. Env: `ANTIYOY_SCREENSHOT=<path.png>` saves a
//! screenshot after a few frames and exits; `ANTIYOY_SIZE=390x844` sets the window;
//! `ANTIYOY_SELECT=i1,i2` selects that hex's unit; `ANTIYOY_REDUCED_MOTION=1`,
//! `ANTIYOY_PHONE=1` mimic those devices; `ANTIYOY_PLACEHOLDERS=1` skips the .glb models
//! (web: `?placeholders`); `ANTIYOY_ZOOM=<f32>` sets the starting zoom (clamped to
//! 0.7..1.6); `ANTIYOY_LOOK=i1,i2` centres the camera on that hex.

mod board;
mod camera;
mod geom;
mod materials;
mod models;
mod palette;
mod platform;
mod tent;

use bevy::prelude::*;
use bevy::window::WindowResolution;
use bevy::winit::WinitSettings;

use board::*;
use camera::*;
use materials::MaterialLibrary;
use platform::Platform;

const LEVEL: u32 = 1;
const SEED: u64 = 1;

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
    let level = antiyoy_levels::bundled(LEVEL).expect("bundled level");
    let state = antiyoy_levels::load_level(&level, SEED);

    let mut app = App::new();
    app.insert_resource(ClearColor(palette::srgb(palette::VOID)))
        .insert_resource(WinitSettings::desktop_app())
        .insert_resource(platform)
        .insert_resource(GameRes::new(state, SEED))
        .init_resource::<Selection>()
        .init_resource::<HudSnapshot>()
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
        .add_systems(Startup, (models::setup_models, setup_camera))
        .add_systems(
            Update,
            (
                models::load_gltf_models,
                handle_input,
                apply_ui_commands,
                sync_board,
                animate_units,
                apply_rig,
                redraw_policy,
                log_frame_rate,
                log_window,
            )
                .chain(),
        );
    dev::add(&mut app);
    app.run();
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
                        select_unit(&game.state, &mut sel, antiyoy_core::Coord::new(i1, i2), 0.0);
                    },
                );
            }
        }
        if let Ok(path) = std::env::var("ANTIYOY_SCREENSHOT") {
            use bevy::render::view::screenshot::{Screenshot, save_to_disk};
            app.insert_resource(WinitSettings::game());
            app.add_systems(
                Update,
                move |mut n: Local<u32>,
                      mut commands: Commands,
                      mut exit: MessageWriter<AppExit>| {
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
