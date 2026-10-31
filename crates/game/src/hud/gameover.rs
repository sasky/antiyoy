//! The win / lose overlay: a full-window dim (`#07090D` at 70 %), `VICTORY` or `DEFEAT`
//! (Michroma 30), `RETRY` (sends `Restart`) and `NEXT` (disabled until level select,
//! M6). Shown while the status is Won or Lost; the board keeps rendering under it.
//! It sits above every other HUD layer and its dim carries `Hovered` and blocks lower
//! picks, so no other HUD button and no board tap, pan, zoom or hover gets through
//! while it shows (docs/decisions.md H12; keys are refused game-side, I9).

use antiyoy_core::GameStatus;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::ui::InteractionDisabled;

use super::theme::{self, ACCENT, END_TURN_TEXT, TEXT, TEXT_NUMBER};
use super::widgets::{ButtonLook, Ctx, Face, button_base, container, label, sends, set_shown};
use super::{CurrentLayout, HudRoot, Layout};
use crate::board::{HudSnapshot, UiCommand};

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
    // NEXT: glass at 40 % (the disabled tray state) until level select exists.
    let (glass_fill, glass_edge) = theme::glass(ctx.layout);
    let faded = |c: Color| c.with_alpha(c.alpha() * theme::FADED);
    let next_fill = faded(glass_fill.0);
    let next_look = ButtonLook {
        normal: next_fill,
        hover: next_fill,
        pressed: next_fill,
        disabled: next_fill,
    };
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
                    BorderColor::all(faded(glass_edge.top)),
                    // Level select is M6.
                    InteractionDisabled,
                ))
                .with_children(|c| {
                    c.spawn(label(
                        ctx,
                        Face::Michroma,
                        BUTTON_FONT,
                        BUTTON_TRACK,
                        // 40 % as CSS draws it (linear blending would show more).
                        theme::css_tint(TEXT, theme::FADED),
                        "NEXT",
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
    let ctx = Ctx {
        layout: layout.0,
        fonts: &fonts,
        assets: &assets,
        dpr: hud.dpr,
        safe: hud.safe_area,
    };
    spawn_gameover(&mut commands, &ctx, *root);
}

/// Shows the overlay while the game is won or lost, with its title.
pub fn sync_gameover(
    hud: Res<HudSnapshot>,
    mut overlay: Query<&mut Node, With<GameOverOverlay>>,
    mut titles: Query<&mut Text, With<GameOverTitle>>,
) {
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
    fn the_dim_is_the_void_at_css_70_percent() {
        // The dim: #07090D at CSS 70 % over white, a far denser linear alpha.
        let dim = theme::overlay_dim();
        assert!(dim.alpha() > 0.85 && dim.alpha() < 0.95, "{}", dim.alpha());
        let c = dim.to_srgba();
        let v = crate::palette::srgb(crate::palette::VOID).to_srgba();
        assert!((c.red - v.red).abs() < 1e-3 && (c.blue - v.blue).abs() < 1e-3);
    }
}
