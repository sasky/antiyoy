//! The level select (M6 mockup, section 2) and the abandon panel (section 3, right).
//! A header row (`BACK`, the `CAMPAIGN` title, the `completed / total` counter) over a
//! scrolling column of the four tier sections, each a header (`EASY`, the Java index
//! range on desktop, a rule) and a wrapping grid of level cells: the number, a dot in
//! the level's header difficulty colour, and the cell's state (completed, in progress,
//! unlocked, locked at 40 %). The column scrolls by wheel and by drag (a drag never
//! starts a level); a fade to the void covers its bottom. Tapping a cell that is not
//! locked sends `StartLevel(n)`.
//!
//! The abandon panel shows over it under the game-over dim while
//! `HudSnapshot.confirm_abandon` names a level (a tap on another level while a game is
//! saved; docs/decisions.md I12): `ABANDON` sends `Abandon(n)`, `KEEP PLAYING` sends
//! `KeepPlaying`.

use antiyoy_levels::{Difficulty, Tier};
use bevy::input::mouse::MouseScrollUnit;
use bevy::picking::events::{PointerDrag, PointerScroll};
use bevy::picking::hover::Hovered;
use bevy::picking::pointer::{PointerAction, PointerButton, PointerInput};
use bevy::prelude::*;
use bevy::ui::InteractionDisabled;
use bevy::ui_widgets::{Activate, observe};

use super::theme::{self, ACCENT, END_TURN_TEXT, TEXT, TEXT_DIM, TEXT_MUTED, TEXT_NUMBER};
use super::widgets::{
    ButtonLook, Ctx, Face, ProbeName, button_base, container, label, sends, set_shown,
};
use super::{CurrentLayout, HudRoot, Layout, safe_shift};
use crate::board::{HudSnapshot, UiCommand};
use crate::palette::{self, SLOTS};
use crate::screens::{CellState, LevelCell, Screen, TierRange};

/// Every size of the level select for one layout (CSS px, from the mockup; phone
/// landscape is not in it: the phone sizes, ten cells across).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metrics {
    /// Header row: side and top margin, BACK chip height, title size, gap.
    pub side: f32,
    pub top: f32,
    pub chip: f32,
    pub title_font: f32,
    pub header_gap: f32,
    /// The counter sits at the right margin (else beside the title).
    pub counter_right: bool,
    /// Where the scrolling column starts, and its width (`None`: the margins').
    pub column_top: f32,
    pub column_width: Option<f32>,
    /// Cells: size, gap, radius, number size, dot size and inset.
    pub cell: f32,
    pub gap: f32,
    pub radius: f32,
    pub number: f32,
    pub dot: f32,
    pub dot_inset: f32,
    /// The tier headers show the Java index range.
    pub java_range: bool,
    /// Height of the fade to the void at the bottom.
    pub fade: f32,
}

/// Cells across: 12 on desktop, 10 in phone landscape.
const fn column(cells: f32, cell: f32, gap: f32) -> f32 {
    cells * cell + (cells - 1.0) * gap
}

pub fn metrics(layout: Layout) -> Metrics {
    match layout {
        Layout::Desktop => Metrics {
            side: theme::MARGIN,
            top: theme::MARGIN,
            chip: theme::CHIP,
            title_font: 18.0,
            header_gap: 16.0,
            counter_right: false,
            column_top: 110.0,
            column_width: Some(column(12.0, 64.0, 16.0)),
            cell: 64.0,
            gap: 16.0,
            radius: theme::R_BUTTON,
            number: 18.0,
            dot: 8.0,
            dot_inset: 8.0,
            java_range: true,
            fade: 140.0,
        },
        Layout::PhonePortrait => Metrics {
            side: theme::MARGIN_PHONE,
            top: theme::MARGIN_PHONE,
            chip: theme::CHIP_PHONE,
            title_font: 16.0,
            header_gap: 12.0,
            counter_right: true,
            column_top: 80.0,
            column_width: None,
            cell: 56.0,
            gap: 18.0,
            radius: theme::R_PICKER,
            number: 16.0,
            dot: 7.0,
            dot_inset: 6.0,
            java_range: false,
            fade: 120.0,
        },
        // The status row's landscape margins (sheet 11).
        Layout::PhoneLandscape => Metrics {
            side: 56.0,
            top: 14.0,
            chip: theme::CHIP_PHONE,
            title_font: 16.0,
            header_gap: 12.0,
            counter_right: false,
            column_top: 14.0 + theme::CHIP_PHONE + 8.0,
            column_width: Some(column(10.0, 56.0, 18.0)),
            cell: 56.0,
            gap: 18.0,
            radius: theme::R_PICKER,
            number: 16.0,
            dot: 7.0,
            dot_inset: 6.0,
            java_range: true,
            fade: 80.0,
        },
    }
}

/// Title tracking (+0.22em), the BACK label (Michroma 10, +0.2em), tier labels and the
/// counter (Saira 600 12, +0.2em), the Java range (+0.1em).
const TITLE_TRACK: f32 = 0.22;
const BACK_FONT: f32 = 10.0;
const BACK_TRACK: f32 = 0.2;
const BACK_PAD: f32 = 14.0;
const LABEL_TRACK: f32 = 0.2;
const RANGE_TRACK: f32 = 0.1;
/// Tier header spacing: 22 above, 12 below, 12 between its parts.
const TIER_ABOVE: f32 = 22.0;
const TIER_BELOW: f32 = 12.0;
/// Wheel lines in logical px.
const LINE: f32 = 40.0;
/// A press that moves further than this is a scroll, not a tap (`camera`'s threshold).
const DRAG_THRESHOLD: f32 = 6.0;
/// Abandon panel: 420 wide (phone: the margins), radius 18, padding 28.
const PANEL_W: f32 = 420.0;
const PANEL_PAD: f32 = 28.0;

/// Everything the level select spawns at the top level (despawned on rebuild).
#[derive(Component)]
pub struct LevelsWidget;

#[derive(Component)]
pub struct BackButton;

/// The scrolling column.
#[derive(Component)]
pub struct LevelScroll;

/// A level cell, by campaign number.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct LevelCellButton(pub u32);

/// The abandon panel's full-window dim (shown while `confirm_abandon`).
#[derive(Component)]
pub struct AbandonOverlay;

/// `Level 4, turn 12 will be lost.`
#[derive(Component)]
pub struct AbandonBody;

/// The current press has moved past `DRAG_THRESHOLD`: its release is a scroll, not a
/// tap on the cell under it (bevy_picking clicks whatever the press and release share).
/// Cleared by every new press (`reset_drag_on_press`).
#[derive(Resource, Default, Debug)]
pub struct LevelDrag(pub bool);

/// Clears `LevelDrag` when any pointer goes down, before picking turns this frame's
/// input into press, drag and click events (`PreUpdate`, between `PickingSystems::Input`
/// and `Hover`). Read from the raw input because a button stops its `PointerPress` from
/// bubbling to the column (bevy_ui_widgets `button_on_pointer_down`).
pub fn reset_drag_on_press(mut inputs: MessageReader<PointerInput>, mut drag: ResMut<LevelDrag>) {
    let pressed = inputs
        .read()
        .any(|i| matches!(i.action, PointerAction::Press(PointerButton::Primary)));
    if pressed && drag.0 {
        drag.0 = false;
    }
}

pub fn tier_label(tier: Tier) -> &'static str {
    match tier {
        Tier::Easy => "EASY",
        Tier::Normal => "NORMAL",
        Tier::Hard => "HARD",
        Tier::Expert => "EXPERT",
    }
}

/// `JAVA 3–8`: the Java index range of a tier's included levels, from the snapshot.
pub fn java_range(tier: Tier, ranges: &[TierRange]) -> Option<String> {
    let r = ranges.iter().find(|r| r.tier == tier)?;
    Some(format!("JAVA {}\u{2013}{}", r.java_min, r.java_max))
}

/// The dot: the level's header difficulty, easy slot 05, normal 04, hard 02, expert 07,
/// balancer 06, master 08.
pub fn difficulty_color(d: Difficulty) -> Color {
    let slot = match d {
        Difficulty::Easy => 5,
        Difficulty::Normal => 4,
        Difficulty::Hard => 2,
        Difficulty::Expert => 7,
        Difficulty::Balancer => 6,
        Difficulty::Master => 8,
    };
    palette::srgb(SLOTS[slot - 1])
}

/// A cell's look by state: (button look, border, number colour, dot alpha).
/// Completed: accent border at 60 % and an accent number. In progress: the accent tint
/// with that border. Unlocked: glass. Locked: glass at 40 % (CSS opacity on the cell).
fn cell_look(layout: Layout, state: CellState) -> (ButtonLook, Color, Color, f32) {
    let (fill, edge) = theme::glass(layout);
    let glass = ButtonLook::glass(layout);
    let accent_edge = theme::css_tint(ACCENT, theme::SELECTED_BORDER);
    let tint = |a: f32| theme::css_tint(ACCENT, a);
    match state {
        CellState::Completed => (glass, accent_edge, ACCENT, 1.0),
        CellState::InProgress => (
            ButtonLook {
                normal: tint(theme::SELECTED_FILL),
                hover: tint(theme::SELECTED_FILL + 0.06),
                pressed: tint(theme::SELECTED_FILL + 0.12),
                disabled: tint(theme::SELECTED_FILL),
            },
            accent_edge,
            TEXT_NUMBER,
            1.0,
        ),
        CellState::Unlocked => (glass, edge.top, TEXT_NUMBER, 1.0),
        CellState::Locked => {
            let f = fill.0.with_alpha(fill.0.alpha() * theme::FADED);
            (
                ButtonLook {
                    normal: f,
                    hover: f,
                    pressed: f,
                    disabled: f,
                },
                edge.top.with_alpha(edge.top.alpha() * theme::FADED),
                theme::css_tint(TEXT_NUMBER, theme::FADED),
                theme::FADED,
            )
        }
    }
}

fn spawn_cell(c: &mut ChildSpawnerCommands, ctx: &Ctx, m: &Metrics, cell: &LevelCell) {
    let (look, edge, number, dot_alpha) = cell_look(ctx.layout, cell.state);
    let n = cell.number;
    let mut e = c.spawn((
        LevelCellButton(n),
        ProbeName(format!("LEVEL {n}")),
        button_base(
            Node {
                width: px(m.cell),
                height: px(m.cell),
                flex_shrink: 0.0,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                border: UiRect::all(px(1)),
                border_radius: BorderRadius::all(px(m.radius)),
                ..default()
            },
            look,
        ),
        BorderColor::all(edge),
        observe(
            move |_: On<Activate>, drag: Res<LevelDrag>, mut out: MessageWriter<UiCommand>| {
                if drag.0 {
                    debug!("ui: level {n} not started: the press scrolled");
                    return;
                }
                info!("ui: button LEVEL {n}");
                out.write(UiCommand::StartLevel(n));
            },
        ),
    ));
    if cell.state == CellState::Locked {
        e.insert(InteractionDisabled);
    }
    e.with_children(|c| {
        c.spawn(label(
            ctx,
            Face::Michroma,
            m.number,
            0.0,
            number,
            n.to_string(),
        ));
        let dot = difficulty_color(cell.difficulty);
        c.spawn((
            Node {
                position_type: PositionType::Absolute,
                top: px(m.dot_inset),
                right: px(m.dot_inset),
                width: px(m.dot),
                height: px(m.dot),
                border_radius: BorderRadius::MAX,
                ..default()
            },
            BackgroundColor(if dot_alpha < 1.0 {
                theme::css_tint(dot, dot_alpha)
            } else {
                dot
            }),
            bevy::picking::Pickable::IGNORE,
        ));
    });
}

fn spawn_tier_header(
    c: &mut ChildSpawnerCommands,
    ctx: &Ctx,
    m: &Metrics,
    tier: Tier,
    ranges: &[TierRange],
) {
    c.spawn(container(Node {
        align_items: AlignItems::Center,
        column_gap: px(12),
        margin: UiRect::new(px(0), px(0), px(TIER_ABOVE), px(TIER_BELOW)),
        ..default()
    }))
    .with_children(|c| {
        c.spawn(label(
            ctx,
            Face::SairaSemibold,
            theme::LABEL,
            LABEL_TRACK,
            TEXT,
            tier_label(tier),
        ));
        if m.java_range
            && let Some(range) = java_range(tier, ranges)
        {
            c.spawn(label(
                ctx,
                Face::SairaSemibold,
                theme::LABEL,
                RANGE_TRACK,
                TEXT_DIM,
                range,
            ));
        }
        c.spawn((
            Node {
                flex_grow: 1.0,
                height: px(1),
                ..default()
            },
            BackgroundColor(theme::css_white(theme::GLASS_BORDER_ALPHA)),
            bevy::picking::Pickable::IGNORE,
        ));
    });
}

/// The header row: BACK, the title, the counter.
fn spawn_header(commands: &mut Commands, ctx: &Ctx, m: &Metrics, hud: &HudSnapshot) -> Entity {
    let [t, r, _, l] = ctx.safe;
    let mut row = Node {
        position_type: PositionType::Absolute,
        left: px(m.side + safe_shift(m.side, l)),
        top: px(m.top + safe_shift(m.top, t)),
        align_items: AlignItems::Center,
        column_gap: px(m.header_gap),
        ..default()
    };
    if m.counter_right {
        row.right = px(m.side + safe_shift(m.side, r));
    }
    let (_, edge) = theme::glass(ctx.layout);
    commands
        .spawn((LevelsWidget, container(row)))
        .with_children(|c| {
            c.spawn((
                BackButton,
                ProbeName("BACK".into()),
                button_base(
                    Node {
                        height: px(m.chip),
                        min_width: px(m.chip),
                        align_items: AlignItems::Center,
                        justify_content: JustifyContent::Center,
                        padding: UiRect::horizontal(px(BACK_PAD)),
                        border: UiRect::all(px(1)),
                        border_radius: BorderRadius::all(px(m.chip / 2.0)),
                        ..default()
                    },
                    ButtonLook::glass(ctx.layout),
                ),
                edge,
                sends("BACK", UiCommand::ShowTitle),
            ))
            .with_child(label(
                ctx,
                Face::Michroma,
                BACK_FONT,
                BACK_TRACK,
                TEXT,
                "BACK",
            ));
            c.spawn(label(
                ctx,
                Face::Michroma,
                m.title_font,
                TITLE_TRACK,
                TEXT,
                "CAMPAIGN",
            ));
            let mut counter = c.spawn(label(
                ctx,
                Face::SairaSemibold,
                theme::LABEL,
                LABEL_TRACK,
                TEXT_MUTED,
                format!("{} / {}", hud.completed, hud.total),
            ));
            counter.insert(Node {
                margin: if m.counter_right {
                    UiRect::left(Val::Auto)
                } else {
                    UiRect::left(px(8))
                },
                ..default()
            });
        })
        .id()
}

/// The scrolling column with the tier sections, and the fade over its bottom.
fn spawn_column(
    commands: &mut Commands,
    ctx: &Ctx,
    m: &Metrics,
    cells: &[LevelCell],
    ranges: &[TierRange],
) -> [Entity; 2] {
    let [t, r, b, l] = ctx.safe;
    let side = if m.column_width.is_some() {
        m.side
    } else {
        m.side + safe_shift(m.side, l).max(safe_shift(m.side, r))
    };
    let scroll = commands
        .spawn((
            LevelsWidget,
            LevelScroll,
            Node {
                position_type: PositionType::Absolute,
                left: px(0),
                right: px(0),
                top: px(m.column_top + safe_shift(m.top, t)),
                bottom: px(0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                padding: UiRect::horizontal(px(side)),
                overflow: Overflow::scroll_y(),
                ..default()
            },
            ScrollPosition::default(),
        ))
        .with_children(|c| {
            let mut content = Node {
                flex_direction: FlexDirection::Column,
                flex_shrink: 0.0,
                max_width: percent(100.0),
                // The last row scrolls clear of the fade.
                padding: UiRect::bottom(px(m.fade + b)),
                ..default()
            };
            content.width = match m.column_width {
                Some(w) => px(w),
                None => percent(100.0),
            };
            c.spawn(container(content)).with_children(|c| {
                for tier in [Tier::Easy, Tier::Normal, Tier::Hard, Tier::Expert] {
                    let in_tier: Vec<&LevelCell> =
                        cells.iter().filter(|c| c.tier == tier).collect();
                    if in_tier.is_empty() {
                        continue;
                    }
                    spawn_tier_header(c, ctx, m, tier, ranges);
                    c.spawn(container(Node {
                        flex_wrap: FlexWrap::Wrap,
                        column_gap: px(m.gap),
                        row_gap: px(m.gap),
                        ..default()
                    }))
                    .with_children(|c| {
                        for cell in in_tier {
                            spawn_cell(c, ctx, m, cell);
                        }
                    });
                }
            });
        })
        .id();
    // Wheel and drag scroll the column (`scroll.rs` in the Bevy examples, plus drag).
    commands
        .entity(scroll)
        .observe(
            move |ev: On<PointerDrag>,
                  mut drag: ResMut<LevelDrag>,
                  mut q: Query<(&mut ScrollPosition, &ComputedNode)>| {
                if ev.distance.length() > DRAG_THRESHOLD {
                    drag.0 = true;
                }
                if drag.0
                    && let Ok((mut pos, node)) = q.get_mut(scroll)
                {
                    scroll_by(&mut pos, node, -ev.delta.y);
                }
            },
        )
        .observe(
            move |ev: On<PointerScroll>, mut q: Query<(&mut ScrollPosition, &ComputedNode)>| {
                let dy = match ev.unit {
                    MouseScrollUnit::Line => ev.y * LINE,
                    MouseScrollUnit::Pixel => ev.y,
                };
                if let Ok((mut pos, node)) = q.get_mut(scroll) {
                    scroll_by(&mut pos, node, -dy);
                }
            },
        );
    let fade = commands
        .spawn((
            LevelsWidget,
            Node {
                position_type: PositionType::Absolute,
                left: px(0),
                right: px(0),
                bottom: px(0),
                height: px(m.fade),
                ..default()
            },
            BackgroundGradient::from(LinearGradient::to_bottom(vec![
                ColorStop::new(palette::srgb(palette::VOID).with_alpha(0.0), percent(0.0)),
                ColorStop::new(
                    palette::srgb(palette::VOID).with_alpha(0.95),
                    percent(100.0),
                ),
            ])),
            bevy::picking::Pickable::IGNORE,
        ))
        .id();
    [scroll, fade]
}

/// Moves the column by `dy` logical px, within its content.
fn scroll_by(pos: &mut Mut<ScrollPosition>, node: &ComputedNode, dy: f32) {
    let max = ((node.content_size().y - node.size().y) * node.inverse_scale_factor()).max(0.0);
    let y = (pos.y + dy).clamp(0.0, max);
    if y != pos.y {
        pos.y = y;
    }
}

/// The abandon panel and its dim (hidden; `sync_levels` shows it).
fn spawn_abandon(commands: &mut Commands, ctx: &Ctx) -> Entity {
    let portrait = ctx.layout == Layout::PhonePortrait;
    let h = theme::BUTTON_PHONE;
    let (fill, edge) = theme::glass(Layout::PhonePortrait);
    let button = || Node {
        height: px(h),
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        padding: UiRect::horizontal(px(24)),
        border: UiRect::all(px(1)),
        border_radius: BorderRadius::all(px(theme::R_BUTTON)),
        ..default()
    };
    let keep_look = ButtonLook {
        normal: ACCENT,
        hover: ACCENT.mix(&Color::WHITE, 0.2),
        pressed: ACCENT.mix(&Color::BLACK, 0.15),
        disabled: ACCENT,
    };
    commands
        .spawn((
            LevelsWidget,
            AbandonOverlay,
            Hovered::default(),
            Node {
                display: Display::None,
                position_type: PositionType::Absolute,
                left: px(0),
                top: px(0),
                width: percent(100.0),
                height: percent(100.0),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                padding: UiRect::horizontal(px(theme::MARGIN_PHONE)),
                ..default()
            },
            BackgroundColor(theme::overlay_dim()),
            GlobalZIndex(super::gameover::Z),
        ))
        .with_children(|c| {
            c.spawn((
                Node {
                    width: if portrait {
                        percent(100.0)
                    } else {
                        px(PANEL_W)
                    },
                    max_width: percent(100.0),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    padding: UiRect::all(px(PANEL_PAD)),
                    border: UiRect::all(px(1)),
                    border_radius: BorderRadius::all(px(theme::R_CHIP)),
                    ..default()
                },
                fill,
                edge,
            ))
            .with_children(|c| {
                c.spawn(label(
                    ctx,
                    Face::Michroma,
                    14.0,
                    0.2,
                    TEXT,
                    "ABANDON CURRENT GAME?",
                ));
                c.spawn((
                    AbandonBody,
                    label(ctx, Face::Saira, theme::BODY, 0.0, TEXT_MUTED, ""),
                    Node {
                        margin: UiRect::new(px(0), px(0), px(12), px(22)),
                        ..default()
                    },
                ));
                c.spawn(container(Node {
                    column_gap: px(12),
                    ..default()
                }))
                .with_children(|c| {
                    c.spawn((
                        ProbeName("ABANDON".into()),
                        button_base(button(), ButtonLook::glass(Layout::PhonePortrait)),
                        edge,
                        observe(
                            |_: On<Activate>,
                             hud: Res<HudSnapshot>,
                             mut out: MessageWriter<UiCommand>| {
                                info!("ui: button ABANDON");
                                if let Some(n) = hud.confirm_abandon {
                                    out.write(UiCommand::Abandon(n));
                                }
                            },
                        ),
                    ))
                    .with_child(label(
                        ctx,
                        Face::Michroma,
                        11.0,
                        0.2,
                        TEXT,
                        "ABANDON",
                    ));
                    c.spawn((
                        ProbeName("KEEP PLAYING".into()),
                        button_base(button(), keep_look),
                        BorderColor::all(ACCENT),
                        BoxShadow::new(ACCENT.with_alpha(0.5), px(0), px(0), px(0), px(26)),
                        sends("KEEP PLAYING", UiCommand::KeepPlaying),
                    ))
                    .with_child(label(
                        ctx,
                        Face::Michroma,
                        11.0,
                        0.2,
                        END_TURN_TEXT,
                        "KEEP PLAYING",
                    ));
                });
            });
        })
        .id()
}

/// `Level 4, turn 12 will be lost.`
pub fn abandon_body(hud: &HudSnapshot) -> String {
    hud.save.map_or_else(String::new, |s| {
        format!("Level {}, turn {} will be lost.", s.level, s.round + 1)
    })
}

/// Spawns the level select for `ctx.layout` under `root`.
pub fn spawn_levels(commands: &mut Commands, ctx: &Ctx, root: Entity, hud: &HudSnapshot) {
    let m = metrics(ctx.layout);
    let [scroll, fade] = spawn_column(commands, ctx, &m, &hud.levels, &hud.tier_ranges);
    let header = spawn_header(commands, ctx, &m, hud);
    let abandon = spawn_abandon(commands, ctx);
    commands
        .entity(root)
        .add_children(&[scroll, fade, header, abandon]);
}

/// (Re)builds the level select whenever the layout or the screen changes (entering it
/// builds the cells from the snapshot's list); only the level select screen has it.
#[allow(clippy::too_many_arguments)]
pub fn build_levels(
    mut commands: Commands,
    layout: Res<CurrentLayout>,
    fonts: Res<theme::Fonts>,
    assets: Res<AssetServer>,
    hud: Res<HudSnapshot>,
    root: Single<Entity, With<HudRoot>>,
    old: Query<Entity, With<LevelsWidget>>,
    mut drag: ResMut<LevelDrag>,
) {
    if !layout.is_changed() {
        return;
    }
    for e in &old {
        commands.entity(e).despawn();
    }
    drag.0 = false;
    if hud.screen != Screen::Levels {
        return;
    }
    let ctx = Ctx {
        layout: layout.0,
        fonts: &fonts,
        assets: &assets,
        dpr: hud.dpr,
        safe: hud.safe_area,
    };
    spawn_levels(&mut commands, &ctx, *root, &hud);
}

/// Shows the abandon panel while the snapshot asks for it, with the save's body text.
pub fn sync_levels(
    hud: Res<HudSnapshot>,
    mut overlay: Query<&mut Node, With<AbandonOverlay>>,
    mut body: Query<&mut Text, With<AbandonBody>>,
) {
    for mut node in &mut overlay {
        set_shown(&mut node, hud.confirm_abandon.is_some());
    }
    if hud.confirm_abandon.is_some() {
        let want = abandon_body(&hud);
        for mut t in &mut body {
            if t.0 != want {
                t.0 = want.clone();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::progress::Progress;
    use crate::screens::{SaveInfo, level_cells, tier_ranges};
    use antiyoy_levels::{campaign, tier_firsts};
    use bevy::window::PrimaryWindow;

    #[test]
    fn metrics_follow_the_mockup() {
        let d = metrics(Layout::Desktop);
        assert_eq!(d.column_width, Some(944.0), "12 cells of 64 with 16 gaps");
        let p = metrics(Layout::PhonePortrait);
        // 5 cells of 56 with 18 gaps fit 390 − 2 × 16.
        assert!(column(5.0, p.cell, p.gap) <= 390.0 - 2.0 * p.side);
        assert!(column(6.0, p.cell, p.gap) > 390.0 - 2.0 * p.side);
        for m in [d, p, metrics(Layout::PhoneLandscape)] {
            assert!(m.chip >= theme::TOUCH_MIN && m.cell >= theme::TOUCH_MIN);
        }
        // Landscape: ten across fit 844 − 2 × 56.
        let l = metrics(Layout::PhoneLandscape);
        assert!(l.column_width.unwrap() <= 844.0 - 2.0 * l.side);
    }

    /// The header reads the range from the snapshot (`screens::tier_ranges` builds it).
    #[test]
    fn java_ranges_come_from_the_snapshot() {
        let ranges = [TierRange {
            tier: Tier::Normal,
            java_min: 11,
            java_max: 22,
        }];
        assert_eq!(
            java_range(Tier::Normal, &ranges).as_deref(),
            Some("JAVA 11\u{2013}22")
        );
        assert_eq!(java_range(Tier::Easy, &ranges), None);
        let all = tier_ranges();
        assert_eq!(
            java_range(Tier::Easy, &all).as_deref(),
            Some("JAVA 3\u{2013}8")
        );
    }

    #[test]
    fn dots_use_the_header_difficulty_slots() {
        assert_eq!(difficulty_color(Difficulty::Easy), palette::srgb(0x3DFF8F));
        assert_eq!(
            difficulty_color(Difficulty::Normal),
            palette::srgb(0x4D8DFF)
        );
        assert_eq!(difficulty_color(Difficulty::Hard), palette::srgb(0xFFB04A));
        assert_eq!(
            difficulty_color(Difficulty::Expert),
            palette::srgb(0xFF4D5E)
        );
        assert_eq!(
            difficulty_color(Difficulty::Balancer),
            palette::srgb(0xA879FF)
        );
        assert_eq!(
            difficulty_color(Difficulty::Master),
            palette::srgb(0xFFE45C)
        );
    }

    /// A tap through bevy_ui_widgets' own button path (press, then click on the cell):
    /// a locked cell's `InteractionDisabled` keeps it from activating, so it sends no
    /// `StartLevel`; an unlocked one does.
    #[test]
    fn a_locked_cell_sends_nothing_when_tapped() {
        use bevy::camera::RenderTarget;
        use bevy::picking::backend::HitData;
        use bevy::picking::events::{Pointer, PointerClick, PointerPress};
        use bevy::picking::pointer::{Location, PointerId};
        use bevy::window::WindowRef;
        let mut app = levels_app(None);
        app.add_plugins(bevy::ui_widgets::ButtonPlugin);
        app.update();
        let window = app.world_mut().spawn_empty().id();
        let camera = app.world_mut().spawn_empty().id();
        let location = Location {
            target: RenderTarget::Window(WindowRef::Entity(window))
                .normalize(None)
                .unwrap(),
            position: Vec2::new(10.0, 10.0),
        };
        let tap = |app: &mut App, entity: Entity| -> Vec<UiCommand> {
            let pointer = Pointer::new(PointerId::Mouse, location.clone());
            let hit = HitData::new(camera, 0.0, None, None);
            app.world_mut().trigger(PointerPress {
                entity,
                pointer: pointer.clone(),
                button: PointerButton::Primary,
                hit: hit.clone(),
                count: 1,
            });
            app.world_mut().flush();
            app.world_mut().trigger(PointerClick {
                entity,
                pointer,
                button: PointerButton::Primary,
                hit,
                duration: std::time::Duration::from_millis(80),
                count: 1,
            });
            app.world_mut().flush();
            app.world_mut()
                .resource_mut::<Messages<UiCommand>>()
                .drain()
                .collect()
        };
        let cells = cell_entities(&mut app);
        let cell = |n: u32| cells.iter().find(|c| c.1 == n).unwrap();
        assert!(cell(2).2, "level 2 is locked");
        assert_eq!(tap(&mut app, cell(2).0), vec![]);
        assert!(!cell(5).2);
        assert_eq!(tap(&mut app, cell(5).0), vec![UiCommand::StartLevel(5)]);
    }

    /// A drag that scrolled swallows its own click only: the next press clears it.
    #[test]
    fn a_new_press_clears_the_drag() {
        use bevy::camera::RenderTarget;
        use bevy::picking::pointer::{Location, PointerId};
        use bevy::window::WindowRef;
        let mut world = World::new();
        world.init_resource::<Messages<PointerInput>>();
        world.insert_resource(LevelDrag(true));
        let window = world.spawn_empty().id();
        let location = Location {
            target: RenderTarget::Window(WindowRef::Entity(window))
                .normalize(None)
                .unwrap(),
            position: Vec2::ZERO,
        };
        let system = world.register_system(reset_drag_on_press);
        world.run_system(system).unwrap();
        assert!(world.resource::<LevelDrag>().0, "no press, no change");
        world
            .resource_mut::<Messages<PointerInput>>()
            .write(PointerInput::new(
                PointerId::Touch(1),
                location,
                PointerAction::Press(PointerButton::Primary),
            ));
        world.run_system(system).unwrap();
        assert!(!world.resource::<LevelDrag>().0);
    }

    /// The level select for `save`, built (one update not yet run).
    fn levels_app(save: Option<SaveInfo>) -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()))
            .init_asset::<Image>()
            .init_asset::<Font>()
            .add_message::<UiCommand>()
            .insert_resource(HudSnapshot {
                screen: Screen::Levels,
                levels: level_cells(save, &Progress::default()),
                tier_ranges: tier_ranges(),
                save,
                total: campaign().len() as u32,
                ..default()
            })
            .insert_resource(CurrentLayout(Layout::Desktop))
            .init_resource::<LevelDrag>()
            .insert_resource(theme::Fonts {
                michroma: Handle::default(),
                saira: Handle::default(),
            })
            .add_systems(Update, (build_levels, sync_levels).chain());
        app.world_mut().spawn((Window::default(), PrimaryWindow));
        app.world_mut().spawn((HudRoot, Node::default()));
        app
    }

    /// (entity, level, locked) of every cell.
    fn cell_entities(app: &mut App) -> Vec<(Entity, u32, bool)> {
        let mut q = app
            .world_mut()
            .query::<(Entity, &LevelCellButton, Has<InteractionDisabled>)>();
        q.iter(app.world()).map(|(e, c, d)| (e, c.0, d)).collect()
    }

    /// Every level gets a cell; locked ones are disabled, the rest send `StartLevel`;
    /// a press that scrolled starts nothing.
    #[test]
    fn cells_start_their_level_unless_locked_or_dragged() {
        let save = SaveInfo::new(3, 5);
        let mut app = levels_app(Some(save));
        app.update();
        let cells = cell_entities(&mut app);
        assert_eq!(cells.len(), campaign().len());
        let open: Vec<u32> = cells.iter().filter(|c| !c.2).map(|c| c.1).collect();
        let mut want: Vec<u32> = tier_firsts().chain([3]).collect();
        want.sort();
        let mut open_sorted = open.clone();
        open_sorted.sort();
        assert_eq!(open_sorted, want);
        let tap = |app: &mut App, entity: Entity| -> Vec<UiCommand> {
            app.world_mut().trigger(Activate { entity });
            app.world_mut()
                .resource_mut::<Messages<UiCommand>>()
                .drain()
                .collect()
        };
        let cell = |n: u32| cells.iter().find(|c| c.1 == n).unwrap().0;
        assert_eq!(tap(&mut app, cell(5)), vec![UiCommand::StartLevel(5)]);
        assert_eq!(tap(&mut app, cell(3)), vec![UiCommand::StartLevel(3)]);
        app.world_mut().resource_mut::<LevelDrag>().0 = true;
        assert_eq!(tap(&mut app, cell(5)), vec![]);
        // The abandon panel stays hidden until the snapshot names a level.
        let mut q = app
            .world_mut()
            .query_filtered::<&Node, With<AbandonOverlay>>();
        assert_eq!(q.single(app.world()).unwrap().display, Display::None);
        app.world_mut()
            .resource_mut::<HudSnapshot>()
            .confirm_abandon = Some(5);
        app.update();
        let mut q = app
            .world_mut()
            .query_filtered::<&Node, With<AbandonOverlay>>();
        assert_eq!(q.single(app.world()).unwrap().display, Display::Flex);
        let mut q = app.world_mut().query_filtered::<&Text, With<AbandonBody>>();
        assert_eq!(
            q.single(app.world()).unwrap().0,
            "Level 3, turn 6 will be lost."
        );
    }
}
