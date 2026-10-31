//! The HUD: a Bevy UI plugin that only reads `HudSnapshot` and writes `UiCommand`
//! (so an HTML pivot would replace this directory): the root node, layout
//! detection, theme tokens and fonts, and the widgets on top (`status`: funds, turn,
//! menu, hint, undo, END TURN; `tray`: the build tray and strength picker; `sheet`:
//! the phone RECRUIT / BUILD bottom sheet).

pub mod sheet;
pub mod status;
pub mod theme;
pub mod tray;
pub mod widgets;

use bevy::picking::Pickable;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;

/// Which HUD arrangement fits the window (docs/asset-spec.md §Layouts & input).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    PhonePortrait,
    PhoneLandscape,
    Desktop,
}

impl Layout {
    fn name(self) -> &'static str {
        match self {
            Layout::PhonePortrait => "phone-portrait",
            Layout::PhoneLandscape => "phone-landscape",
            Layout::Desktop => "desktop",
        }
    }
}

/// Portrait phone: narrower than tall and under 600 wide. Landscape phone: at least as
/// wide as tall and under 500 high. Everything else is desktop, including widths
/// 600–899 with a short side of 500 or more (a V-series interpretation: no separate
/// tablet layout).
pub fn layout_for(width: f32, height: f32) -> Layout {
    if width < height && width < 600.0 {
        Layout::PhonePortrait
    } else if width >= height && height < 500.0 {
        Layout::PhoneLandscape
    } else {
        Layout::Desktop
    }
}

/// The layout currently in use.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct CurrentLayout(pub Layout);

/// Every HUD system. The app orders the set after the snapshot is final for the frame
/// (`main.rs`), so the HUD names no game system.
#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub struct HudSystems;

/// The single full-window root node of the HUD.
#[derive(Component)]
pub struct HudRoot;

pub struct HudPlugin;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(CurrentLayout(Layout::Desktop))
            .init_resource::<sheet::SheetTab>()
            .add_systems(Startup, setup_hud)
            .add_systems(
                Update,
                (
                    update_layout,
                    status::build_status,
                    tray::build_tray,
                    sheet::build_sheet,
                    status::sync_status,
                    tray::sync_tray,
                    tray::sync_unit_icon,
                    sheet::sync_sheet,
                    status::pulse_end_turn,
                    widgets::style_buttons,
                )
                    .chain()
                    .in_set(HudSystems),
            );
    }
}

fn setup_hud(mut commands: Commands, assets: Res<AssetServer>) {
    commands.insert_resource(theme::Fonts::load(&assets));
    commands.spawn((
        HudRoot,
        Node {
            width: percent(100.0),
            height: percent(100.0),
            ..default()
        },
        // The board still gets taps wherever no widget sits.
        Pickable::IGNORE,
    ));
}

/// Sets `CurrentLayout` from the window on startup and whenever the window changes.
fn update_layout(
    window: Single<&Window, (With<PrimaryWindow>, Changed<Window>)>,
    mut current: ResMut<CurrentLayout>,
    mut logged: Local<bool>,
) {
    let (w, h) = (window.resolution.width(), window.resolution.height());
    let layout = layout_for(w, h);
    if !*logged || current.0 != layout {
        *logged = true;
        info!("hud: layout {} {}x{}", layout.name(), w as u32, h as u32);
    }
    if current.0 != layout {
        current.0 = layout;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_for_cases() {
        assert_eq!(layout_for(390.0, 844.0), Layout::PhonePortrait);
        assert_eq!(layout_for(844.0, 390.0), Layout::PhoneLandscape);
        assert_eq!(layout_for(1440.0, 900.0), Layout::Desktop);
        assert_eq!(layout_for(700.0, 500.0), Layout::Desktop);
        assert_eq!(layout_for(700.0, 480.0), Layout::PhoneLandscape);
    }
}
