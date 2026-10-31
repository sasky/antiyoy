//! The win / lose overlay: a full-window dim (`#07090D` at 70 %), `VICTORY` or `DEFEAT`
//! (Michroma 30), `RETRY` (sends `Restart`) and `NEXT` (sends `NextLevel`; enabled after
//! a win when the campaign has a next level). Shown while the status is Won or Lost; the
//! board keeps rendering under it.
//! It sits above every other HUD layer and its dim carries `Hovered` and blocks lower
//! picks, so no other HUD button and no board tap, pan, zoom or hover gets through
//! while it shows (docs/decisions.md H12; keys are refused game-side, I9).

use antiyoy_core::GameStatus;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::ui::InteractionDisabled;

use super::theme::{self, ACCENT, END_TURN_TEXT, TEXT, TEXT_NUMBER};
use super::widgets::{
    ButtonLook, Ctx, Face, button_base, container, label, sends, set_disabled, set_look, set_shown,
};
use super::{CurrentLayout, HudRoot, Layout};
use crate::board::{HudSnapshot, UiCommand};
use crate::screens::Screen;

/// The overlay's title for a status, `None` while the game runs.
pub fn title(status: Option<GameStatus>) -> Option<&'static str> {
    match status? {
        GameStatus::Won => Some("VICTORY"),
        GameStatus::Lost => Some("DEFEAT"),
        GameStatus::Playing => None,
    }
}

/// Above the sheet (5), the hex info (6) and the menu panel (10).
pub const Z: i32 = 20;
const _: () = assert!(Z > 5 && Z > super::info::Z && Z > 10);
/// Title tracking: the canvas sheet titles (Michroma 30, +0.14em).
const TITLE_TRACK: f32 = 0.14;
/// Button labels: Michroma 12, +0.2em, as END TURN.
const BUTTON_FONT: f32 = 12.0;
const BUTTON_TRACK: f32 = 0.2;
const BUTTON_MIN_W: f32 = 148.0;
const BUTTON_PAD: f32 = 32.0;

/// The full-window dim (the overlay's root; despawned on rebuild).
#[derive(Component)]
pub struct GameOverOverlay;

#[derive(Component)]
pub struct GameOverTitle;

#[derive(Component)]
pub struct RetryButton;

#[derive(Component)]
pub struct NextButton;

/// NEXT's label (faded with the button).
#[derive(Component)]
pub struct NextLabel;

/// NEXT is offered after a win when there is a next campaign level. After a defeat it
/// stays faded: RETRY is the way on, and NEXT would skip the level (Task 4 locks).
pub fn next_enabled(status: Option<GameStatus>, next_level: Option<u32>) -> bool {
    status == Some(GameStatus::Won) && next_level.is_some()
}

/// NEXT's look, border and label colour: glass, or glass at 40 % (the disabled tray
/// state) while disabled.
fn next_look(layout: Layout, enabled: bool) -> (ButtonLook, Color, Color) {
    let (fill, edge) = theme::glass(layout);
    if enabled {
        (ButtonLook::glass(layout), edge.top, TEXT)
    } else {
        let faded = |c: Color| c.with_alpha(c.alpha() * theme::FADED);
        let f = faded(fill.0);
        (
            ButtonLook {
                normal: f,
                hover: f,
                pressed: f,
                disabled: f,
            },
            faded(edge.top),
            // 40 % as CSS draws it (linear blending would show more).
            theme::css_tint(TEXT, theme::FADED),
        )
    }
}

pub fn spawn_gameover(commands: &mut Commands, ctx: &Ctx, root: Entity) {
    let h = match ctx.layout {
        Layout::Desktop => theme::BUTTON,
        Layout::PhonePortrait | Layout::PhoneLandscape => theme::BUTTON_PHONE,
    };
    let button_node = || Node {
        height: px(h),
        min_width: px(BUTTON_MIN_W),
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        padding: UiRect::horizontal(px(BUTTON_PAD)),
        border: UiRect::all(px(1)),
        border_radius: BorderRadius::all(px(theme::R_BUTTON)),
        ..default()
    };
    // RETRY: the filled accent of END TURN (the one action there is).
    let retry_look = ButtonLook {
        normal: ACCENT,
        hover: ACCENT.mix(&Color::WHITE, 0.2),
        pressed: ACCENT.mix(&Color::BLACK, 0.15),
        disabled: ACCENT,
    };
    // NEXT: disabled until `sync_gameover` sees a win with a next level.
    let (next_look, next_edge, next_text) = next_look(ctx.layout, false);
    let overlay = commands
        .spawn((
            GameOverOverlay,
            // A full-window HUD node: every pointer over it counts as over the HUD
            // (`camera::pointer_over_ui`), and it blocks the picks of what is under it.
            Hovered::default(),
            Node {
                display: Display::None,
                position_type: PositionType::Absolute,
                left: px(0),
                top: px(0),
                width: percent(100.0),
                height: percent(100.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                row_gap: px(32),
                ..default()
            },
            BackgroundColor(theme::overlay_dim()),
            GlobalZIndex(Z),
        ))
        .with_children(|c| {
            c.spawn((
                GameOverTitle,
                label(
                    ctx,
                    Face::Michroma,
                    theme::TITLE,
                    TITLE_TRACK,
                    TEXT_NUMBER,
                    "",
                ),
            ));
            c.spawn(container(Node {
                column_gap: px(12),
                ..default()
            }))
            .with_children(|c| {
                c.spawn((
                    RetryButton,
                    button_base(button_node(), retry_look),
                    BorderColor::all(ACCENT),
                    sends("RETRY", UiCommand::Restart),
                ))
                .with_children(|c| {
                    c.spawn(label(
                        ctx,
                        Face::Michroma,
                        BUTTON_FONT,
                        BUTTON_TRACK,
                        END_TURN_TEXT,
                        "RETRY",
                    ));
                });
                c.spawn((
                    NextButton,
                    button_base(button_node(), next_look),
                    BorderColor::all(next_edge),
                    InteractionDisabled,
                    sends("NEXT", UiCommand::NextLevel),
                ))
                .with_children(|c| {
                    c.spawn((
                        NextLabel,
                        label(
                            ctx,
                            Face::Michroma,
                            BUTTON_FONT,
                            BUTTON_TRACK,
                            next_text,
                            "NEXT",
                        ),
                    ));
                });
            });
        })
        .id();
    commands.entity(root).add_child(overlay);
}

/// (Re)builds the overlay on the first frame and whenever the layout changes.
pub fn build_gameover(
    mut commands: Commands,
    layout: Res<CurrentLayout>,
    fonts: Res<theme::Fonts>,
    assets: Res<AssetServer>,
    hud: Res<HudSnapshot>,
    root: Single<Entity, With<HudRoot>>,
    old: Query<Entity, With<GameOverOverlay>>,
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
    spawn_gameover(&mut commands, &ctx, *root);
}

/// Shows the overlay while the game is won or lost, with its title, and enables NEXT.
#[allow(clippy::type_complexity)]
pub fn sync_gameover(
    mut commands: Commands,
    hud: Res<HudSnapshot>,
    layout: Res<CurrentLayout>,
    mut overlay: Query<&mut Node, With<GameOverOverlay>>,
    mut titles: Query<&mut Text, With<GameOverTitle>>,
    mut next: Query<
        (
            Entity,
            Has<InteractionDisabled>,
            &mut ButtonLook,
            &mut BorderColor,
        ),
        With<NextButton>,
    >,
    mut next_label: Query<&mut TextColor, With<NextLabel>>,
) {
    let enabled = next_enabled(hud.status, hud.next_level);
    let (look, edge, text) = next_look(layout.0, enabled);
    for (e, has, mut l, mut border) in &mut next {
        set_look(&mut l, &mut border, look, edge);
        set_disabled(&mut commands, e, has, !enabled);
    }
    for mut c in &mut next_label {
        c.set_if_neq(TextColor(text));
    }
    let want = title(hud.status);
    for mut node in &mut overlay {
        set_shown(&mut node, want.is_some());
    }
    if let Some(want) = want {
        for mut t in &mut titles {
            if t.0 != want {
                t.0 = want.to_string();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_follows_the_status() {
        assert_eq!(title(Some(GameStatus::Won)), Some("VICTORY"));
        assert_eq!(title(Some(GameStatus::Lost)), Some("DEFEAT"));
        assert_eq!(title(Some(GameStatus::Playing)), None);
        assert_eq!(title(None), None);
    }

    #[test]
    fn next_needs_a_win_and_a_next_level() {
        assert!(next_enabled(Some(GameStatus::Won), Some(38)));
        assert!(!next_enabled(Some(GameStatus::Won), None));
        assert!(!next_enabled(Some(GameStatus::Lost), Some(38)));
        assert!(!next_enabled(Some(GameStatus::Playing), Some(38)));
    }

    #[test]
    fn the_dim_is_the_void_at_css_70_percent() {
        // The dim: #07090D at CSS 70 % over white, a far denser linear alpha.
        let dim = theme::overlay_dim();
        assert!(dim.alpha() > 0.85 && dim.alpha() < 0.95, "{}", dim.alpha());
        let c = dim.to_srgba();
        let v = crate::palette::srgb(crate::palette::VOID).to_srgba();
        assert!((c.red - v.red).abs() < 1e-3 && (c.blue - v.blue).abs() < 1e-3);
    }
}
