//! The HUD: a Bevy UI plugin that only reads `HudSnapshot` and writes `UiCommand`
//! (so an HTML pivot would replace this directory): the root node, layout
//! detection, theme tokens and fonts, and the widgets on top (`status`: funds, turn,
//! menu, hint, undo, END TURN; `tray`: the build tray and strength picker; `sheet`:
//! the phone RECRUIT / BUILD bottom sheet; `info`: hex info on hover / long-press;
//! `gameover`: the win / lose overlay).

pub mod gameover;
pub mod info;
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
                    info::build_info,
                    gameover::build_gameover,
                    status::sync_status,
                    tray::sync_tray,
                    tray::sync_unit_icon,
                    sheet::sync_sheet,
                    info::sync_info,
                    gameover::sync_gameover,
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
    use crate::board::{HudSnapshot, ProvinceInfo};
    use crate::intent::{HexInfo, TrayItem};
    use antiyoy_core::{Coord, GameStatus, Object};
    use bevy::ecs::system::RunSystemOnce;
    use bevy::input::touch::Touches;
    use widgets::{ButtonLook, Tint};

    /// Entities, systems and the change counter for the "sync writes only on change" test.
    fn hud_world() -> World {
        let mut world = World::new();
        let hud = HudSnapshot {
            human_turn: true,
            province: Some(ProvinceInfo {
                money: 20,
                profit: 3,
            }),
            placing: Some(TrayItem::Unit),
            sheet: Some(369.0),
            status: Some(GameStatus::Playing),
            hex_info: Some((
                Coord::new(16, 5),
                HexInfo {
                    owner: 1,
                    defense: 2,
                    province_money: Some(12),
                    covered_by: Some(Object::Tower),
                },
            )),
            ..default()
        };
        world.insert_resource(hud);
        world.insert_resource(CurrentLayout(Layout::Desktop));
        world.insert_resource(sheet::SheetTab::Recruit);
        world.init_resource::<Touches>();
        let mut window = Window::default();
        // The hovered hex's pointer: the info panel follows it.
        window.set_cursor_position(Some(Vec2::new(300.0, 200.0)));
        world.spawn((window, PrimaryWindow));
        let look = ButtonLook::glass(Layout::Desktop);
        let surface = tray::Surface {
            fill: Color::BLACK,
            edge: Color::WHITE,
            tint: 0.1,
        };
        let button = (Node::default(), look, BorderColor::default(), surface);
        // Tray, picker, label, bar.
        world
            .spawn((tray::TrayButton(TrayItem::Unit), button.clone()))
            .with_child((Tint(Color::WHITE), TextColor::default(), Text::new("10")));
        world.spawn((tray::StrengthButton(2), button.clone()));
        world.spawn((tray::StrengthPicker, Node::default()));
        world.spawn((tray::TrayLabel, Node::default()));
        world.spawn((tray::TrayBar, Node::default()));
        // Sheet, grid, card, tab (with its label).
        world.spawn((sheet::BottomSheet, Node::default()));
        world.spawn((sheet::SheetGrid(sheet::SheetTab::Build), Node::default()));
        world.spawn((sheet::SheetCard::Unit(1), button.clone()));
        world
            .spawn((
                sheet::SheetTabButton(sheet::SheetTab::Recruit),
                button.clone(),
            ))
            .with_child((Tint(Color::WHITE), TextColor::default()));
        // Status: funds chip, bottom row, END TURN with its glow.
        world.spawn((status::FundsChip, Node::default()));
        world.spawn((status::BottomRow, Node::default()));
        world.spawn((
            status::EndTurnButton,
            Node::default(),
            BoxShadow::new(Color::WHITE, px(0), px(0), px(0), px(30)),
        ));
        // Hex info: anchor, rows, labels, dot.
        world.spawn((info::InfoAnchor, Node::default()));
        world.spawn((info::InfoRow::Funds, Node::default()));
        world.spawn((
            info::InfoRow::Cover,
            info::InfoLabel::Cover,
            Text::default(),
        ));
        world.spawn((info::InfoLabel::Owner, Text::default()));
        world.spawn((info::InfoDot, BackgroundColor::default()));
        // Game over: overlay and title.
        world.spawn((gameover::GameOverOverlay, Node::default()));
        world.spawn((gameover::GameOverTitle, Text::default()));
        world
    }

    fn sync(world: &mut World) {
        world.run_system_once(status::sync_status).unwrap();
        world.run_system_once(tray::sync_tray).unwrap();
        world.run_system_once(sheet::sync_sheet).unwrap();
        world.run_system_once(info::sync_info).unwrap();
        world.run_system_once(gameover::sync_gameover).unwrap();
    }

    #[test]
    fn hud_sync_leaves_unchanged_widgets_unchanged() {
        let mut world = hud_world();
        let counter = world.register_system(
            |n: Query<(), Changed<Node>>,
             l: Query<(), Changed<ButtonLook>>,
             b: Query<(), Changed<BorderColor>>,
             s: Query<(), Changed<BoxShadow>>| {
                (
                    n.iter().count(),
                    l.iter().count(),
                    b.iter().count(),
                    s.iter().count(),
                )
            },
        );
        // First sync: states settle (and the counter's first run sees every spawn).
        sync(&mut world);
        let first = world.run_system(counter).unwrap();
        assert!(first.0 > 0 && first.1 > 0);
        // Same snapshot again: nothing may be marked changed, or bevy_ui re-lays out
        // every frame.
        sync(&mut world);
        assert_eq!(world.run_system(counter).unwrap(), (0, 0, 0, 0));
        // A real change marks only what changed.
        world.resource_mut::<HudSnapshot>().sheet = None;
        sync(&mut world);
        let after = world.run_system(counter).unwrap();
        assert!(after.0 > 0, "the sheet, grid, bar and row toggle");
        // The hovered hex and the panel's place hold still: nothing changes.
        sync(&mut world);
        assert_eq!(world.run_system(counter).unwrap(), (0, 0, 0, 0));
        // A win shows the overlay and hides the info panel; then it holds.
        world.resource_mut::<HudSnapshot>().status = Some(GameStatus::Won);
        sync(&mut world);
        assert_eq!(world.run_system(counter).unwrap().0, 2, "overlay and info");
        sync(&mut world);
        assert_eq!(world.run_system(counter).unwrap(), (0, 0, 0, 0));
    }

    #[test]
    fn info_and_overlay_mirror_the_snapshot() {
        let mut world = hud_world();
        sync(&mut world);
        let mut q = world.query::<(&Node, &info::InfoAnchor)>();
        let anchor = q.single(&world).unwrap().0.clone();
        assert_eq!(anchor.display, Display::Flex);
        // Beside the pointer at (300, 200): below and right of it.
        assert_eq!((anchor.left, anchor.top), (px(316), px(216)));
        assert_eq!((anchor.right, anchor.bottom), (Val::Auto, Val::Auto));
        let texts: Vec<String> = world
            .query::<&Text>()
            .iter(&world)
            .map(|t| t.0.clone())
            .collect();
        assert!(texts.contains(&"RIVAL".to_string()));
        assert!(texts.contains(&"COVERED BY TOWER".to_string()));
        let mut q = world.query::<(&Node, &gameover::GameOverOverlay)>();
        assert_eq!(q.single(&world).unwrap().0.display, Display::None);
        world.resource_mut::<HudSnapshot>().status = Some(GameStatus::Lost);
        sync(&mut world);
        assert_eq!(q.single(&world).unwrap().0.display, Display::Flex);
        let mut titles = world.query::<(&Text, &gameover::GameOverTitle)>();
        assert_eq!(titles.single(&world).unwrap().0.0, "DEFEAT");
        let mut q = world.query::<(&Node, &info::InfoAnchor)>();
        assert_eq!(q.single(&world).unwrap().0.display, Display::None);
    }

    #[test]
    fn layout_for_cases() {
        assert_eq!(layout_for(390.0, 844.0), Layout::PhonePortrait);
        assert_eq!(layout_for(844.0, 390.0), Layout::PhoneLandscape);
        assert_eq!(layout_for(1440.0, 900.0), Layout::Desktop);
        assert_eq!(layout_for(700.0, 500.0), Layout::Desktop);
        assert_eq!(layout_for(700.0, 480.0), Layout::PhoneLandscape);
    }
}
