//! The in-game menu panel (M4's, moved here from `status` for M6): under the menu
//! button, shown while `menu_open`, with `RESUME` (closes it), `RESTART` and `QUIT TO
//! LEVELS` (the save is kept; the title's CONTINUE resumes it). RESTART asks for a
//! second tap (docs/decisions.md I8, decided by Cam 2026-10-31): the first turns its label
//! into `TAP AGAIN TO RESTART` in the accent for `RESTART_CONFIRM_SECS`, a second tap in
//! that window sends `Restart`; the window running out, the menu closing or another item
//! reverts it. The armed state is the HUD's own, like the sheet's tab: until the second
//! tap nothing reaches the game.

use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::ui_widgets::{Activate, observe};
use bevy::window::RequestRedraw;

use super::status::metrics_in;
use super::theme::{self, ACCENT, TEXT};
use super::widgets::{ButtonLook, Ctx, Face, ProbeName, button_base, label, set_shown};
use super::{CurrentLayout, HudRoot, Layout};
use crate::board::{HudSnapshot, UiCommand};
use crate::screens::Screen;

/// How long the first RESTART tap waits for the second.
pub const RESTART_CONFIRM_SECS: f32 = 3.0;
/// Items: 48 high, Michroma 11 at +0.2em, 22 px side padding (the M6 mockup).
const ITEM_H: f32 = 48.0;
const ITEM_FONT: f32 = 11.0;
const ITEM_TRACK: f32 = 0.2;
const ITEM_PAD: f32 = 22.0;
/// The mockup's panel is 260 wide; the armed label needs more, so it grows (to the left).
const PANEL_MIN_W: f32 = 260.0;
/// Above the rest of the HUD, under the game-over overlay.
pub const Z: i32 = 10;

pub const RESTART: &str = "RESTART";
pub const RESTART_ARMED: &str = "TAP AGAIN TO RESTART";

/// The panel (the menu's only top-level node; despawned on rebuild).
#[derive(Component)]
pub struct MenuPanel;

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuItem {
    Resume,
    Restart,
    Quit,
}

/// RESTART's label (its text and colour follow the armed state).
#[derive(Component)]
pub struct RestartLabel;

/// When RESTART was first tapped (`Time::elapsed_secs`), while it waits for the second.
#[derive(Resource, Default, Debug)]
pub struct RestartConfirm {
    armed_at: Option<f32>,
}

impl RestartConfirm {
    pub fn armed(&self, now: f32) -> bool {
        self.armed_at
            .is_some_and(|t| now - t < RESTART_CONFIRM_SECS)
    }

    /// A RESTART tap at `now`: true when it is the confirming second tap.
    pub fn tap(&mut self, now: f32) -> bool {
        if self.armed(now) {
            self.armed_at = None;
            true
        } else {
            self.armed_at = Some(now);
            false
        }
    }
}

/// RESTART's label and colour.
pub fn restart_label(armed: bool) -> (&'static str, Color) {
    if armed {
        (RESTART_ARMED, ACCENT)
    } else {
        (RESTART, TEXT)
    }
}

fn item_observer(item: MenuItem) -> impl Bundle {
    observe(
        move |_: On<Activate>,
              time: Res<Time>,
              mut confirm: ResMut<RestartConfirm>,
              mut out: MessageWriter<UiCommand>| {
            let cmd = match item {
                MenuItem::Resume => Some(UiCommand::Menu(false)),
                MenuItem::Restart => confirm
                    .tap(time.elapsed_secs())
                    .then_some(UiCommand::Restart),
                MenuItem::Quit => Some(UiCommand::QuitToLevels),
            };
            if item != MenuItem::Restart {
                confirm.armed_at = None;
            }
            info!("ui: button {} ({:?})", probe_name(item), cmd);
            if let Some(cmd) = cmd {
                out.write(cmd);
            }
        },
    )
}

fn probe_name(item: MenuItem) -> &'static str {
    match item {
        MenuItem::Resume => "RESUME",
        MenuItem::Restart => RESTART,
        MenuItem::Quit => "QUIT TO LEVELS",
    }
}

/// The panel under the menu button: the dark phone fill on every layout (without
/// backdrop blur the 4.5 % desktop glass leaves the board's towers legible through the
/// labels), items separated by edge rules.
pub fn spawn_menu(commands: &mut Commands, ctx: &Ctx, root: Entity) {
    let m = metrics_in(ctx.layout, ctx.safe);
    let (fill, edge) = theme::glass(Layout::PhonePortrait);
    let rule = edge.top;
    let look = ButtonLook {
        normal: Color::NONE,
        hover: theme::css_white(0.08),
        pressed: theme::css_white(0.14),
        disabled: Color::NONE,
    };
    let panel = commands
        .spawn((
            MenuPanel,
            Hovered::default(),
            Node {
                display: Display::None,
                position_type: PositionType::Absolute,
                top: px(m.top + m.chip + 8.0),
                right: px(m.right),
                min_width: px(PANEL_MIN_W),
                flex_direction: FlexDirection::Column,
                border: UiRect::all(px(1)),
                border_radius: BorderRadius::all(px(theme::R_CHIP)),
                overflow: Overflow::clip(),
                ..default()
            },
            fill,
            edge,
            GlobalZIndex(Z),
        ))
        .with_children(|c| {
            for (i, item) in [MenuItem::Resume, MenuItem::Restart, MenuItem::Quit]
                .into_iter()
                .enumerate()
            {
                let name = probe_name(item);
                let mut b = c.spawn((
                    item,
                    ProbeName(name.to_string()),
                    button_base(
                        Node {
                            height: px(ITEM_H),
                            align_items: AlignItems::Center,
                            padding: UiRect::horizontal(px(ITEM_PAD)),
                            border: UiRect::top(px(if i == 0 { 0 } else { 1 })),
                            ..default()
                        },
                        look,
                    ),
                    BorderColor::all(rule),
                    item_observer(item),
                ));
                b.with_children(|c| {
                    let mut l = c.spawn(label(
                        ctx,
                        Face::Michroma,
                        ITEM_FONT,
                        ITEM_TRACK,
                        TEXT,
                        name,
                    ));
                    if item == MenuItem::Restart {
                        l.insert(RestartLabel);
                    }
                });
            }
        })
        .id();
    commands.entity(root).add_child(panel);
}

/// (Re)builds the panel on the first frame and whenever the layout (or the screen)
/// changes; only the game has it.
pub fn build_menu(
    mut commands: Commands,
    layout: Res<CurrentLayout>,
    fonts: Res<theme::Fonts>,
    assets: Res<AssetServer>,
    hud: Res<HudSnapshot>,
    root: Single<Entity, With<HudRoot>>,
    old: Query<Entity, With<MenuPanel>>,
) {
    if !layout.is_changed() {
        return;
    }
    for e in &old {
        commands.entity(e).despawn();
    }
    if hud.screen != Screen::Playing {
        return;
    }
    let ctx = Ctx {
        layout: layout.0,
        fonts: &fonts,
        assets: &assets,
        dpr: hud.dpr,
        safe: hud.safe_area,
    };
    spawn_menu(&mut commands, &ctx, *root);
}

/// Shows the panel while `menu_open`; drives RESTART's label from the armed state, which
/// ends when the window runs out or the menu closes. Frames keep coming while armed, so
/// the label reverts on time even when nothing else draws.
pub fn sync_menu(
    hud: Res<HudSnapshot>,
    time: Res<Time>,
    mut confirm: ResMut<RestartConfirm>,
    mut panel: Query<&mut Node, With<MenuPanel>>,
    mut labels: Query<(&mut Text, &mut TextColor), With<RestartLabel>>,
    mut redraw: MessageWriter<RequestRedraw>,
) {
    for mut node in &mut panel {
        set_shown(&mut node, hud.menu_open);
    }
    let now = time.elapsed_secs();
    let armed = hud.menu_open && confirm.armed(now);
    if !armed && confirm.armed_at.is_some() {
        confirm.armed_at = None;
    }
    let (text, color) = restart_label(armed);
    for (mut t, mut c) in &mut labels {
        if t.0 != text {
            t.0 = text.to_string();
        }
        c.set_if_neq(TextColor(color));
    }
    if armed {
        redraw.write(RequestRedraw);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::time::TimeUpdateStrategy;
    use bevy::window::PrimaryWindow;
    use std::time::Duration;

    fn menu_app() -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()))
            .init_asset::<Image>()
            .init_asset::<Font>()
            .add_message::<UiCommand>()
            .add_message::<RequestRedraw>()
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
                100,
            )))
            .insert_resource(HudSnapshot {
                screen: Screen::Playing,
                menu_open: true,
                ..default()
            })
            .insert_resource(CurrentLayout(Layout::Desktop))
            .init_resource::<RestartConfirm>()
            .insert_resource(theme::Fonts {
                michroma: Handle::default(),
                saira: Handle::default(),
            })
            .add_systems(Update, (build_menu, sync_menu).chain());
        app.world_mut().spawn((Window::default(), PrimaryWindow));
        app.world_mut().spawn((HudRoot, Node::default()));
        app.update();
        app
    }

    fn item(app: &mut App, which: MenuItem) -> Entity {
        let mut q = app.world_mut().query::<(Entity, &MenuItem)>();
        q.iter(app.world())
            .find(|(_, i)| **i == which)
            .map(|(e, _)| e)
            .expect("menu item")
    }

    /// Taps `which` and returns what it sent; then one frame for the label.
    fn tap(app: &mut App, which: MenuItem) -> Vec<UiCommand> {
        let entity = item(app, which);
        app.world_mut().trigger(Activate { entity });
        let sent = app
            .world_mut()
            .resource_mut::<Messages<UiCommand>>()
            .drain()
            .collect();
        app.update();
        sent
    }

    fn restart_text(app: &mut App) -> String {
        let mut q = app
            .world_mut()
            .query_filtered::<&Text, With<RestartLabel>>();
        q.single(app.world()).unwrap().0.clone()
    }

    fn wait(app: &mut App, secs: f32) {
        let t0 = app.world().resource::<Time>().elapsed_secs();
        while app.world().resource::<Time>().elapsed_secs() - t0 < secs {
            app.update();
        }
    }

    /// docs/decisions.md I8 (decided by Cam 2026-10-31).
    #[test]
    fn restart_needs_a_second_tap_within_three_seconds() {
        let mut app = menu_app();
        assert_eq!(restart_text(&mut app), RESTART);
        // One tap: nothing goes out, the label asks for the second.
        assert_eq!(tap(&mut app, MenuItem::Restart), vec![]);
        assert_eq!(restart_text(&mut app), RESTART_ARMED);
        // 3.5 s later the label has reverted, and a tap only arms again.
        wait(&mut app, 3.5);
        assert_eq!(restart_text(&mut app), RESTART);
        assert_eq!(tap(&mut app, MenuItem::Restart), vec![]);
        assert_eq!(restart_text(&mut app), RESTART_ARMED);
        // A second tap 1 s after the first restarts.
        wait(&mut app, 1.0);
        assert_eq!(tap(&mut app, MenuItem::Restart), vec![UiCommand::Restart]);
        assert_eq!(restart_text(&mut app), RESTART);
    }

    #[test]
    fn another_item_or_closing_the_menu_disarms_restart() {
        let mut app = menu_app();
        tap(&mut app, MenuItem::Restart);
        assert_eq!(tap(&mut app, MenuItem::Quit), vec![UiCommand::QuitToLevels]);
        assert_eq!(restart_text(&mut app), RESTART);
        assert_eq!(tap(&mut app, MenuItem::Restart), vec![], "armed afresh");
        // The menu closes (RESUME, Esc, the menu button): the next opening starts over.
        app.world_mut().resource_mut::<HudSnapshot>().menu_open = false;
        app.update();
        app.world_mut().resource_mut::<HudSnapshot>().menu_open = true;
        app.update();
        assert_eq!(restart_text(&mut app), RESTART);
        assert_eq!(tap(&mut app, MenuItem::Restart), vec![]);
        assert_eq!(
            tap(&mut app, MenuItem::Resume),
            vec![UiCommand::Menu(false)]
        );
    }
}
