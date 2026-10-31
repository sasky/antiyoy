//! The HUD: a Bevy UI plugin that only reads `HudSnapshot` and writes `UiCommand`
//! (so an HTML pivot would replace this directory): the root node, layout
//! detection, theme tokens and fonts, and the widgets on top. In the game (`status`:
//! funds, turn, menu button, hint, undo, END TURN; `menu`: the menu panel; `tray`: the
//! build tray and strength picker; `sheet`: the phone RECRUIT / BUILD bottom sheet;
//! `info`: hex info on hover / long-press; `gameover`: the win / lose overlay), and the
//! other screens (`title`; `levels`: the level select and the abandon panel). Each
//! group builds only on its screen (`HudSnapshot.screen`).

pub mod gameover;
pub mod info;
pub mod levels;
pub mod menu;
pub mod sheet;
pub mod status;
pub mod theme;
pub mod title;
pub mod tray;
pub mod widgets;

use bevy::picking::Pickable;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use crate::board::HudSnapshot;
use crate::screens::Screen;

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

/// The layout currently in use. Marked changed (so every widget group despawns and
/// rebuilds) when the layout, the safe area or the screen changes; `Selection`, the
/// open sheet and `menu_open` live game-side and come back through the snapshot.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct CurrentLayout(pub Layout);

/// Safe-area insets in css px: top, right, bottom, left (`HudSnapshot.safe_area`).
pub type SafeArea = [f32; 4];

/// How far an edge's widgets move in so they clear a safe-area inset. asset-spec: the
/// phone margin is 16 + inset. A sheet margin wider than 16 already has room for part
/// of an inset (sheet 11's 56 px sides "clear the notch"), so only the rest moves:
/// the edge ends at `max(margin, 16 + inset)`; a margin under 16 (landscape top 14)
/// moves by the whole inset; no inset, no move (docs/decisions.md V15).
pub fn safe_shift(margin: f32, inset: f32) -> f32 {
    (inset - (margin - theme::MARGIN_PHONE).max(0.0)).max(0.0)
}

/// Every HUD system. The app orders the set after the snapshot is final for the frame
/// (`main.rs`), so the HUD names no game system.
#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub struct HudSystems;

/// The single full-window root node of the HUD.
#[derive(Component)]
pub struct HudRoot;

pub struct HudPlugin;

/// The game's widgets sync only while the game shows (they do not exist elsewhere).
fn playing(hud: Res<HudSnapshot>) -> bool {
    hud.screen == Screen::Playing
}

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(CurrentLayout(Layout::Desktop))
            .init_resource::<sheet::SheetTab>()
            .init_resource::<menu::RestartConfirm>()
            .init_resource::<levels::LevelDrag>()
            .add_systems(Startup, setup_hud)
            // After picking has sent this frame's press, release and click events.
            .add_systems(
                PreUpdate,
                (
                    widgets::finish_fast_taps.after(bevy::picking::PickingSystems::Last),
                    levels::reset_drag_on_press
                        .after(bevy::picking::PickingSystems::Input)
                        .before(bevy::picking::PickingSystems::Hover),
                ),
            )
            .add_systems(
                Update,
                (
                    update_layout,
                    (
                        status::build_status,
                        menu::build_menu,
                        tray::build_tray,
                        sheet::build_sheet,
                        info::build_info,
                        gameover::build_gameover,
                        title::build_title,
                        levels::build_levels,
                    )
                        .chain(),
                    (
                        status::sync_status,
                        menu::sync_menu,
                        tray::sync_tray,
                        tray::sync_unit_icon,
                        sheet::sync_sheet,
                        info::sync_info,
                        gameover::sync_gameover,
                        status::pulse_end_turn,
                    )
                        .chain()
                        .run_if(playing),
                    levels::sync_levels,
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

/// Sets `CurrentLayout` from the window, the snapshot's safe area and its screen on
/// startup and whenever any changes; a new layout, safe area or screen marks it
/// changed, which rebuilds the HUD. Logs `hud: layout <name> <w>x<h>` (plus the insets
/// when there are any) when the layout or the insets change; `pwa/check.mjs` asserts
/// on it.
fn update_layout(
    window: Single<Ref<Window>, With<PrimaryWindow>>,
    hud: Res<HudSnapshot>,
    mut current: ResMut<CurrentLayout>,
    mut seen: Local<Option<(Layout, [u32; 4], Screen)>>,
) {
    if seen.is_some() && !window.is_changed() && !hud.is_changed() {
        return;
    }
    let (w, h) = (window.resolution.width(), window.resolution.height());
    let layout = layout_for(w, h);
    // Compared in whole bits so a NaN-free f32 array can key the change.
    let now = (layout, hud.safe_area.map(f32::to_bits), hud.screen);
    if *seen == Some(now) {
        return;
    }
    let screen_only = seen.is_some_and(|(l, s, _)| (l, s) == (now.0, now.1));
    *seen = Some(now);
    if screen_only {
        current.set_changed();
        return;
    }
    let [t, r, b, l] = hud.safe_area;
    let insets = if hud.safe_area == [0.0; 4] {
        String::new()
    } else {
        format!(" safe-area {t}/{r}/{b}/{l}")
    };
    info!(
        "hud: layout {} {}x{}{insets}",
        layout.name(),
        w as u32,
        h as u32
    );
    // Assigning marks the resource changed even when only the insets moved.
    current.0 = layout;
}

/// Dev probe (M4 Task 8, registered by `main.rs` only with the game's probe on): logs
/// `probe: ui {name: [x, y, w, h], …}` (logical px, top-left) for every shown HUD button
/// whenever one moves, appears or hides, so a scripted play-through taps the HUD where
/// a player would. Names: `END TURN`, `UNDO`, `MENU`, the tray item (`UNIT`, `TOWER`,
/// …), `S1`–`S4` (picker), `CARD UNIT n` / `CARD <item>` (sheet), `TAB RECRUIT` /
/// `TAB BUILD`, `RETRY`, `NEXT`; a `widgets::ProbeName` (M6: `CONTINUE`, `CAMPAIGN`,
/// `BACK`, `LEVEL n`, `ABANDON`, `KEEP PLAYING`, `RESUME`, `RESTART`, `QUIT TO LEVELS`);
/// anything else `BUTTON <n>`. Level cells count only while wholly inside the
/// scrolling column (scroll first to reach the others). Also logs
/// `probe: screen {"screen": "title"|"levels"|"playing", "level": n}` on every screen
/// change.
#[allow(clippy::type_complexity)]
pub fn probe_ui(
    hud: Res<HudSnapshot>,
    mut last_screen: Local<Option<(Screen, u32)>>,
    scroll: Query<(&ComputedNode, &bevy::ui::UiGlobalTransform), With<levels::LevelScroll>>,
    buttons: Query<
        (
            &ComputedNode,
            &bevy::ui::UiGlobalTransform,
            &InheritedVisibility,
            Option<&widgets::ProbeName>,
            Has<levels::LevelCellButton>,
            Option<&status::EndTurnButton>,
            Option<&status::UndoButton>,
            Option<&status::MenuButton>,
            Option<&tray::TrayButton>,
            Option<&tray::StrengthButton>,
            Option<&sheet::SheetCard>,
            Option<&sheet::SheetTabButton>,
            Option<&gameover::RetryButton>,
            Option<&gameover::NextButton>,
        ),
        With<bevy::ui_widgets::Button>,
    >,
    mut last: Local<String>,
) {
    if *last_screen != Some((hud.screen, hud.level)) {
        *last_screen = Some((hud.screen, hud.level));
        info!(
            "probe: screen {{\"screen\":\"{}\",\"level\":{}}}",
            hud.screen.name(),
            hud.level
        );
    }
    // Logical-px rect (x0, y0, x1, y1) of a node.
    let rect = |node: &ComputedNode, tf: &bevy::ui::UiGlobalTransform| {
        let k = node.inverse_scale_factor;
        let (size, centre) = (node.size * k, tf.translation * k);
        Rect::from_center_size(centre, size)
    };
    let viewport = scroll.iter().next().map(|(n, tf)| rect(n, tf));
    let mut rects: Vec<(String, [i32; 4])> = Vec::new();
    for (
        i,
        (node, tf, vis, probe_name, cell, end, undo, menu, tray, strength, card, tab, retry, next),
    ) in buttons.iter().enumerate()
    {
        if !vis.get() || node.size.x <= 0.0 || node.size.y <= 0.0 {
            continue;
        }
        if cell
            && let Some(v) = viewport
            && !rect(node, tf)
                .intersect(v)
                .size()
                .abs_diff_eq(node.size * node.inverse_scale_factor, 0.5)
        {
            continue;
        }
        let name = if let Some(n) = probe_name {
            n.0.clone()
        } else if end.is_some() {
            "END TURN".to_string()
        } else if undo.is_some() {
            "UNDO".to_string()
        } else if menu.is_some() {
            "MENU".to_string()
        } else if let Some(t) = tray {
            t.0.label().to_string()
        } else if let Some(s) = strength {
            format!("S{}", s.0)
        } else if let Some(c) = card {
            match c {
                sheet::SheetCard::Unit(n) => format!("CARD UNIT {n}"),
                sheet::SheetCard::Build(item) => format!("CARD {}", item.label()),
            }
        } else if let Some(t) = tab {
            format!("TAB {:?}", t.0).to_uppercase()
        } else if retry.is_some() {
            "RETRY".to_string()
        } else if next.is_some() {
            "NEXT".to_string()
        } else {
            format!("BUTTON {i}")
        };
        let k = node.inverse_scale_factor;
        let size = node.size * k;
        let centre = tf.translation * k;
        let r = [
            (centre.x - size.x / 2.0).round() as i32,
            (centre.y - size.y / 2.0).round() as i32,
            size.x.round() as i32,
            size.y.round() as i32,
        ];
        rects.push((name, r));
    }
    rects.sort();
    let body: Vec<String> = rects
        .iter()
        .map(|(n, [x, y, w, h])| format!("\"{n}\":[{x},{y},{w},{h}]"))
        .collect();
    let line = format!("{{{}}}", body.join(","));
    if *last != line {
        info!("probe: ui {line}");
        *last = line;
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
    fn safe_shift_clears_the_inset_from_the_margin() {
        // Portrait 16 px margins: 16 + inset.
        assert_eq!(safe_shift(16.0, 47.0), 47.0);
        assert_eq!(safe_shift(16.0, 0.0), 0.0);
        // Landscape 56 px sides already clear 40 px of a notch: max(56, 16 + 47) = 63.
        assert_eq!(safe_shift(56.0, 47.0), 7.0);
        assert_eq!(safe_shift(56.0, 21.0), 0.0);
        // Landscape top 14: the whole inset.
        assert_eq!(safe_shift(14.0, 10.0), 10.0);
        assert_eq!(safe_shift(14.0, 0.0), 0.0);
        // Desktop 32: max(32, 16 + inset).
        assert_eq!(safe_shift(32.0, 20.0), 4.0);
        // Every margin the metrics use: `max(margin, 16 + inset)` when it is 16 or more.
        for m in [16.0, 20.0, 32.0, 56.0] {
            for i in [0.0, 10.0, 34.0, 47.0, 59.0] {
                assert_eq!(m + safe_shift(m, i), f32::max(m, 16.0 + i), "{m} {i}");
            }
        }
    }

    #[test]
    fn insets_move_the_phone_widgets_together() {
        let iphone = [47.0, 0.0, 34.0, 0.0];
        let p = status::metrics(Layout::PhonePortrait);
        let pi = status::metrics_in(Layout::PhonePortrait, iphone);
        assert_eq!((pi.top, pi.left, pi.right), (16.0 + 47.0, 16.0, 16.0));
        assert_eq!(pi.row_bottom, p.row_bottom + 34.0);
        let t = tray::tray_metrics(Layout::PhonePortrait);
        let ti = tray::tray_metrics_in(Layout::PhonePortrait, iphone);
        assert_eq!(ti.bottom, 16.0 + 34.0);
        // The row keeps its 12 px over the tray, the hint its 12 px over the row.
        assert_eq!(pi.row_bottom - ti.bottom, p.row_bottom - t.bottom);
        assert_eq!(
            pi.hint_at,
            status::HintAt::Bottom(pi.row_bottom + pi.button + 12.0)
        );
        // Landscape notch on both sides and the home indicator.
        let notch = [0.0, 47.0, 21.0, 47.0];
        let l = status::metrics_in(Layout::PhoneLandscape, notch);
        assert_eq!(
            (l.left, l.right, l.top, l.row_bottom),
            (63.0, 63.0, 14.0, 37.0)
        );
        let lt = tray::tray_metrics_in(Layout::PhoneLandscape, notch);
        assert_eq!((lt.left, lt.bottom), (63.0, 37.0));
        // No insets: the sheets' numbers exactly.
        assert_eq!(
            status::metrics_in(Layout::Desktop, [0.0; 4]),
            status::metrics(Layout::Desktop)
        );
    }

    /// A minimal app with the HUD's build and sync systems (no renderer): fonts and
    /// icons resolve to handles that never load.
    fn rebuild_app(layout: Layout, hud: HudSnapshot) -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()))
            .init_asset::<Image>()
            .init_asset::<Font>()
            .add_message::<crate::board::UiCommand>()
            .add_message::<bevy::window::RequestRedraw>()
            .init_resource::<Touches>()
            .insert_resource(hud)
            .insert_resource(CurrentLayout(layout))
            .init_resource::<sheet::SheetTab>()
            .init_resource::<menu::RestartConfirm>()
            .insert_resource(theme::Fonts {
                michroma: Handle::default(),
                saira: Handle::default(),
            });
        app.world_mut().spawn((Window::default(), PrimaryWindow));
        app.world_mut().spawn((HudRoot, Node::default()));
        app.add_systems(
            Update,
            (
                status::build_status,
                menu::build_menu,
                tray::build_tray,
                sheet::build_sheet,
                info::build_info,
                gameover::build_gameover,
                status::sync_status,
                menu::sync_menu,
                sheet::sync_sheet,
            )
                .chain(),
        );
        app
    }

    fn count<C: Component>(app: &mut App) -> usize {
        app.world_mut()
            .query_filtered::<(), With<C>>()
            .iter(app.world())
            .count()
    }

    fn shown<C: Component>(app: &mut App) -> bool {
        let mut q = app.world_mut().query_filtered::<&Node, With<C>>();
        let node = q.single(app.world()).unwrap();
        node.display != Display::None
    }

    #[test]
    fn a_layout_change_rebuilds_the_hud_and_keeps_menu_and_sheet() {
        use crate::board::UiCommand;
        let p = sheet::sheet_height(Layout::PhonePortrait, [0.0; 4]);
        let hud = HudSnapshot {
            screen: Screen::Playing,
            human_turn: true,
            menu_open: true,
            sheet: Some(p),
            status: Some(GameStatus::Playing),
            ..default()
        };
        let mut app = rebuild_app(Layout::PhonePortrait, hud);
        app.update();
        let first = count::<status::StatusWidget>(&mut app);
        assert!(first > 0);
        assert_eq!(count::<sheet::BottomSheet>(&mut app), 1);
        assert!(shown::<menu::MenuPanel>(&mut app));
        assert!(shown::<sheet::BottomSheet>(&mut app));
        // Same layout: nothing is rebuilt and no sheet height goes out.
        app.world_mut()
            .resource_mut::<Messages<UiCommand>>()
            .clear();
        app.update();
        assert_eq!(count::<status::StatusWidget>(&mut app), first);
        // Rotate: one of everything again, built for landscape; the menu stays open and
        // the sheet reopens at the landscape height (the game stores it, the next
        // snapshot carries it).
        app.world_mut().resource_mut::<CurrentLayout>().0 = Layout::PhoneLandscape;
        app.update();
        assert_eq!(count::<menu::MenuPanel>(&mut app), 1);
        assert_eq!(count::<status::EndTurnButton>(&mut app), 1);
        assert_eq!(count::<sheet::BottomSheet>(&mut app), 1);
        assert_eq!(count::<gameover::GameOverOverlay>(&mut app), 1);
        assert_eq!(count::<info::InfoAnchor>(&mut app), 1);
        assert!(shown::<menu::MenuPanel>(&mut app));
        assert!(shown::<sheet::BottomSheet>(&mut app));
        let sent: Vec<UiCommand> = app
            .world_mut()
            .resource_mut::<Messages<UiCommand>>()
            .drain()
            .collect();
        let l = sheet::sheet_height(Layout::PhoneLandscape, [0.0; 4]);
        assert_eq!(sent, vec![UiCommand::Sheet(Some(l))]);
        // Desktop: no sheet node, and the open sheet is closed game-side.
        app.world_mut().resource_mut::<CurrentLayout>().0 = Layout::Desktop;
        app.update();
        assert_eq!(count::<sheet::BottomSheet>(&mut app), 0);
        assert_eq!(count::<menu::MenuPanel>(&mut app), 1);
        assert!(shown::<menu::MenuPanel>(&mut app));
        let sent: Vec<UiCommand> = app
            .world_mut()
            .resource_mut::<Messages<UiCommand>>()
            .drain()
            .collect();
        assert_eq!(sent, vec![UiCommand::Sheet(None)]);
    }

    #[test]
    fn a_new_safe_area_or_layout_marks_the_layout_changed() {
        let mut world = World::new();
        world.insert_resource(HudSnapshot::default());
        world.insert_resource(CurrentLayout(Layout::Desktop));
        let mut window = Window::default();
        window.resolution.set(1440.0, 900.0);
        let win = world.spawn((window, PrimaryWindow)).id();
        let update = world.register_system(update_layout);
        let changed = world.register_system(|l: Res<CurrentLayout>| l.is_changed());
        let step = |world: &mut World| {
            world.run_system(update).unwrap();
            world.run_system(changed).unwrap()
        };
        assert!(step(&mut world), "first frame");
        assert!(!step(&mut world));
        // Same window, same insets (the snapshot changes every pulse frame): no rebuild.
        world.resource_mut::<HudSnapshot>().pulse_phase = 0.5;
        assert!(!step(&mut world));
        // Rotation on a notched phone: new insets alone rebuild.
        world.resource_mut::<HudSnapshot>().safe_area = [0.0, 47.0, 21.0, 47.0];
        assert!(step(&mut world));
        assert_eq!(world.resource::<CurrentLayout>().0, Layout::Desktop);
        world
            .get_mut::<Window>(win)
            .unwrap()
            .resolution
            .set(844.0, 390.0);
        assert!(step(&mut world));
        assert_eq!(world.resource::<CurrentLayout>().0, Layout::PhoneLandscape);
        assert!(!step(&mut world));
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
