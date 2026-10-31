//! The title screen (M6 mockup, section 1): the `ANTIYOY` / `GRID` wordmark and its
//! subtitle, `CONTINUE` (only while a save exists; sends `Continue`) with the save's
//! `LEVEL · TURN · DIFFICULTY` line, `CAMPAIGN` (sends `ShowLevels`) and the build id.
//! Desktop (and phone landscape): one centred column, the buttons side by side. Phone
//! portrait: the wordmark centred above the buttons, stacked at the bottom.

use bevy::prelude::*;

use super::theme::{self, ACCENT, END_TURN_TEXT, TEXT, TEXT_DIM, TEXT_MUTED};
use super::widgets::{ButtonLook, Ctx, Face, ProbeName, button_base, container, label, sends};
use super::{CurrentLayout, HudRoot, Layout, safe_shift};
use crate::board::{HudSnapshot, UiCommand};
use crate::screens::{SaveInfo, Screen};

/// Wordmark: Michroma 30 at +0.22em; the subtitle Saira 600 12 at +0.3em.
const WORD_TRACK: f32 = 0.22;
const SUB_TRACK: f32 = 0.3;
/// Button labels: Michroma 12 at +0.2em, as END TURN.
const BUTTON_FONT: f32 = 12.0;
const BUTTON_TRACK: f32 = 0.2;
/// Desktop buttons are 220 wide.
const BUTTON_W: f32 = 220.0;
/// The save line (Saira 600 12 caps, +0.2em) and the build line (+0.12em).
const LINE_TRACK: f32 = 0.2;
const BUILD_TRACK: f32 = 0.12;
/// Phone portrait: the button stack's bottom margin and the build line's.
const PHONE_STACK_BOTTOM: f32 = 48.0;
const PHONE_BUILD_BOTTOM: f32 = 18.0;
/// Desktop: the build line's bottom margin.
const BUILD_BOTTOM: f32 = 28.0;

/// Everything the title spawns at the top level (despawned on rebuild).
#[derive(Component)]
pub struct TitleWidget;

#[derive(Component)]
pub struct ContinueButton;

#[derive(Component)]
pub struct CampaignButton;

/// `LEVEL 4 · TURN 12 · HARD`: the save's level, its turn counted from 1 (as the turn
/// chip), and the level's header difficulty.
pub fn save_line(save: &SaveInfo) -> String {
    format!(
        "LEVEL {} \u{b7} TURN {} \u{b7} {}",
        save.level,
        save.round + 1,
        format!("{:?}", save.difficulty).to_uppercase()
    )
}

/// `BUILD <id>`: the id `pwa/build.sh` bakes in, `dev` otherwise.
pub fn build_line() -> String {
    format!("BUILD {}", option_env!("ANTIYOY_BUILD").unwrap_or("dev"))
}

fn button_height(layout: Layout) -> f32 {
    match layout {
        Layout::Desktop => theme::BUTTON,
        Layout::PhonePortrait | Layout::PhoneLandscape => theme::BUTTON_PHONE,
    }
}

/// CONTINUE: the filled accent of END TURN with its glow and dark label.
fn continue_button(ctx: &Ctx, node: Node) -> impl Bundle {
    let look = ButtonLook {
        normal: ACCENT,
        hover: ACCENT.mix(&Color::WHITE, 0.2),
        pressed: ACCENT.mix(&Color::BLACK, 0.15),
        disabled: ACCENT,
    };
    let glow = match ctx.layout {
        Layout::Desktop => 30.0,
        _ => 26.0,
    };
    (
        ContinueButton,
        ProbeName("CONTINUE".into()),
        button_base(node, look),
        BoxShadow::new(ACCENT.with_alpha(0.5), px(0), px(0), px(0), px(glow)),
        sends("CONTINUE", UiCommand::Continue),
    )
}

/// CAMPAIGN: glass.
fn campaign_button(ctx: &Ctx, node: Node) -> impl Bundle {
    let (_, edge) = theme::glass(ctx.layout);
    (
        CampaignButton,
        ProbeName("CAMPAIGN".into()),
        button_base(node, ButtonLook::glass(ctx.layout)),
        edge,
        sends("CAMPAIGN", UiCommand::ShowLevels),
    )
}

fn button_node(ctx: &Ctx) -> Node {
    let mut node = Node {
        height: px(button_height(ctx.layout)),
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        border: UiRect::all(px(1)),
        border_radius: BorderRadius::all(px(theme::R_BUTTON)),
        ..default()
    };
    if ctx.layout == Layout::PhonePortrait {
        node.width = percent(100.0);
    } else {
        node.width = px(BUTTON_W);
    }
    node
}

fn button_label(ctx: &Ctx, color: Color, text: &str) -> impl Bundle {
    label(
        ctx,
        Face::Michroma,
        BUTTON_FONT,
        BUTTON_TRACK,
        color,
        text.to_string(),
    )
}

fn spawn_wordmark(c: &mut ChildSpawnerCommands, ctx: &Ctx) {
    c.spawn(container(Node {
        flex_direction: FlexDirection::Column,
        align_items: AlignItems::Center,
        // The mockup's 1.35 line height between the two lines.
        row_gap: px(10),
        ..default()
    }))
    .with_children(|c| {
        for word in ["ANTIYOY", "GRID"] {
            c.spawn(label(
                ctx,
                Face::Michroma,
                theme::TITLE,
                WORD_TRACK,
                TEXT,
                word,
            ));
        }
        c.spawn((
            label(
                ctx,
                Face::SairaSemibold,
                theme::LABEL,
                SUB_TRACK,
                TEXT_MUTED,
                "A REMAKE IN RUST AND BEVY",
            ),
            Node {
                margin: UiRect::top(px(4)),
                ..default()
            },
        ));
    });
}

fn save_label(ctx: &Ctx, save: &SaveInfo) -> impl Bundle {
    label(
        ctx,
        Face::SairaSemibold,
        theme::LABEL,
        LINE_TRACK,
        TEXT_MUTED,
        save_line(save),
    )
}

/// Spawns the title for `ctx.layout` under `root`; CONTINUE and the save line only with
/// a save.
pub fn spawn_title(commands: &mut Commands, ctx: &Ctx, root: Entity, save: Option<SaveInfo>) {
    let [t, r, b, l] = ctx.safe;
    let portrait = ctx.layout == Layout::PhonePortrait;
    let margin = if ctx.layout == Layout::Desktop {
        theme::MARGIN
    } else {
        theme::MARGIN_PHONE
    };
    let column = if portrait {
        // The wordmark centred in the space above the stacked buttons.
        commands
            .spawn((
                TitleWidget,
                container(Node {
                    position_type: PositionType::Absolute,
                    left: px(margin + safe_shift(margin, l)),
                    right: px(margin + safe_shift(margin, r)),
                    top: px(safe_shift(margin, t)),
                    bottom: px(0),
                    flex_direction: FlexDirection::Column,
                    ..default()
                }),
            ))
            .with_children(|c| {
                c.spawn(container(Node {
                    flex_grow: 1.0,
                    flex_basis: px(0),
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    ..default()
                }))
                .with_children(|c| spawn_wordmark(c, ctx));
                c.spawn(container(Node {
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: px(12),
                    padding: UiRect::bottom(px(PHONE_STACK_BOTTOM + safe_shift(margin, b))),
                    ..default()
                }))
                .with_children(|c| {
                    if let Some(save) = &save {
                        c.spawn(continue_button(ctx, button_node(ctx)))
                            .with_child(button_label(ctx, END_TURN_TEXT, "CONTINUE"));
                        c.spawn(save_label(ctx, save));
                    }
                    c.spawn(campaign_button(ctx, button_node(ctx)))
                        .with_child(button_label(ctx, TEXT, "CAMPAIGN"));
                });
            })
            .id()
    } else {
        let gap = if ctx.layout == Layout::Desktop {
            56.0
        } else {
            28.0
        };
        commands
            .spawn((
                TitleWidget,
                container(Node {
                    position_type: PositionType::Absolute,
                    left: px(0),
                    right: px(0),
                    top: px(0),
                    bottom: px(0),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    row_gap: px(gap),
                    ..default()
                }),
            ))
            .with_children(|c| {
                spawn_wordmark(c, ctx);
                c.spawn(container(Node {
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: px(20),
                    ..default()
                }))
                .with_children(|c| {
                    c.spawn(container(Node {
                        column_gap: px(16),
                        ..default()
                    }))
                    .with_children(|c| {
                        if save.is_some() {
                            c.spawn(continue_button(ctx, button_node(ctx)))
                                .with_child(button_label(ctx, END_TURN_TEXT, "CONTINUE"));
                        }
                        c.spawn(campaign_button(ctx, button_node(ctx)))
                            .with_child(button_label(ctx, TEXT, "CAMPAIGN"));
                    });
                    if let Some(save) = &save {
                        c.spawn(save_label(ctx, save));
                    }
                });
            })
            .id()
    };
    // The build line: bottom right on desktop and landscape, bottom centre on portrait
    // phones (M8 puts INSTALL beside it).
    let mut strip = Node {
        position_type: PositionType::Absolute,
        ..default()
    };
    if portrait {
        strip.left = px(0);
        strip.right = px(0);
        strip.bottom = px(PHONE_BUILD_BOTTOM + safe_shift(margin, b));
        strip.justify_content = JustifyContent::Center;
    } else {
        strip.right = px(margin + safe_shift(margin, r));
        strip.bottom = px(BUILD_BOTTOM.min(margin) + safe_shift(margin, b));
    }
    let build = commands
        .spawn((TitleWidget, container(strip)))
        .with_child(label(
            ctx,
            Face::SairaSemibold,
            theme::LABEL,
            BUILD_TRACK,
            TEXT_DIM,
            build_line(),
        ))
        .id();
    commands.entity(root).add_children(&[column, build]);
}

/// (Re)builds the title whenever the layout or the screen changes; only the title
/// screen has it.
pub fn build_title(
    mut commands: Commands,
    layout: Res<CurrentLayout>,
    fonts: Res<theme::Fonts>,
    assets: Res<AssetServer>,
    hud: Res<HudSnapshot>,
    root: Single<Entity, With<HudRoot>>,
    old: Query<Entity, With<TitleWidget>>,
) {
    if !layout.is_changed() {
        return;
    }
    for e in &old {
        commands.entity(e).despawn();
    }
    if hud.screen != Screen::Title {
        return;
    }
    let ctx = Ctx {
        layout: layout.0,
        fonts: &fonts,
        assets: &assets,
        dpr: hud.dpr,
        safe: hud.safe_area,
    };
    spawn_title(&mut commands, &ctx, *root, hud.save);
}

#[cfg(test)]
mod tests {
    use super::*;
    use antiyoy_levels::Difficulty;

    #[test]
    fn the_save_line_reads_level_turn_and_difficulty() {
        let save = SaveInfo {
            level: 4,
            round: 11,
            difficulty: Difficulty::Hard,
        };
        assert_eq!(save_line(&save), "LEVEL 4 \u{b7} TURN 12 \u{b7} HARD");
        assert!(build_line().starts_with("BUILD "));
    }
}
