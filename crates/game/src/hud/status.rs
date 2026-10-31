//! The status row: funds chip, turn chip, menu button and panel, hint chip, undo and
//! END TURN with the shared pulse. Reads `HudSnapshot`, writes `UiCommand` only.
//! Sizes and offsets per layout come from the canvas sheets 08 (desktop), 09 (phone
//! portrait) and 11 (phone landscape); see docs/decisions.md H1–H7.

use antiyoy_core::{Command, GameStatus};
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::ui::InteractionDisabled;

use super::theme::{self, ACCENT, END_TURN_TEXT, TEXT, TEXT_ICON, TEXT_MUTED, TEXT_NUMBER};
use super::widgets::{
    ButtonLook, Ctx, Face, button_base, container, icon, label, sends, set_disabled, set_shown,
};
use super::{CurrentLayout, HudRoot, Layout, SafeArea, safe_shift};
use crate::board::{HudSnapshot, UiCommand};
use crate::palette::fraction_color;

// ------------------------------------------------------------------ metrics

/// Where the hint chip sits: centred, this far above the bottom or below the top.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HintAt {
    Bottom(f32),
    Top(f32),
}

/// Every size and offset of the status row for one layout (CSS px, from the sheets).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metrics {
    /// Screen margins: left, right, top, bottom.
    pub left: f32,
    pub right: f32,
    pub top: f32,
    pub bottom: f32,
    /// Turn chip and menu button height (the menu is square).
    pub chip: f32,
    pub corner_gap: f32,
    /// Funds chip: padding top, right, bottom, left; radius; icon/text gap; icon;
    /// number size; profit size and tracking (em); gap between number and profit.
    pub funds_pad: [f32; 4],
    pub funds_radius: f32,
    pub funds_gap: f32,
    pub funds_icon: f32,
    pub funds_num: f32,
    pub funds_profit: f32,
    pub funds_track: f32,
    pub funds_line_gap: f32,
    /// Turn chip: horizontal padding, Michroma size and tracking (em).
    pub turn_pad: f32,
    pub turn_font: f32,
    pub turn_track: f32,
    pub menu_icon: f32,
    /// Hint chip: height, horizontal padding, Saira 400 size, position.
    pub hint_h: f32,
    pub hint_pad: f32,
    pub hint_font: f32,
    pub hint_at: HintAt,
    /// Undo and END TURN: height, radius, undo icon.
    pub button: f32,
    pub button_radius: f32,
    pub undo_icon: f32,
    /// END TURN: Michroma size, padding left/right, label/icon gap, icon, glow blur.
    pub end_font: f32,
    pub end_pad_l: f32,
    pub end_pad_r: f32,
    pub end_gap: f32,
    pub end_icon: f32,
    pub end_glow: f32,
    /// Gap between undo and END TURN, and the row's offset from the bottom.
    pub row_gap: f32,
    pub row_bottom: f32,
    /// Phone portrait: undo at the left edge, END TURN at the right (full-width row).
    pub row_full_width: bool,
}

/// END TURN label: Michroma 12 (the brief) with +0.2em tracking (every sheet).
const END_FONT: f32 = 12.0;
const END_TRACK: f32 = 0.2;
/// Phone portrait: the build tray (Task 5) is 72 px tall and the row sits 12 px above it.
pub const PHONE_TRAY: f32 = 72.0;
const STACK_GAP: f32 = 12.0;

pub fn metrics(layout: Layout) -> Metrics {
    match layout {
        // Sheet 08.
        Layout::Desktop => {
            let (margin, button) = (theme::MARGIN, theme::BUTTON);
            Metrics {
                left: margin,
                right: margin,
                top: margin,
                bottom: margin,
                chip: theme::CHIP,
                corner_gap: 12.0,
                funds_pad: [14.0, 24.0, 14.0, 18.0],
                funds_radius: theme::R_CHIP,
                funds_gap: 14.0,
                funds_icon: 28.0,
                funds_num: theme::NUM,
                funds_profit: 13.0,
                funds_track: 0.12,
                funds_line_gap: 6.0,
                turn_pad: 20.0,
                turn_font: 11.0,
                turn_track: 0.22,
                menu_icon: 20.0,
                hint_h: 36.0,
                hint_pad: 16.0,
                hint_font: theme::BODY,
                // Above the bottom row (tray and END TURN), 16 px clear of it.
                hint_at: HintAt::Bottom(margin + button + 16.0),
                button,
                button_radius: theme::R_BUTTON,
                undo_icon: 24.0,
                end_font: END_FONT,
                end_pad_l: 32.0,
                end_pad_r: 28.0,
                end_gap: 14.0,
                end_icon: 18.0,
                end_glow: 30.0,
                row_gap: 10.0,
                row_bottom: margin,
                row_full_width: false,
            }
        }
        // Sheet 09 (its 56 px top and 34 px tray bottom include the safe area), sizes
        // from the asset-spec phone tokens (decisions H2).
        Layout::PhonePortrait => {
            let (margin, button) = (theme::MARGIN_PHONE, theme::BUTTON_PHONE);
            let row_bottom = margin + PHONE_TRAY + STACK_GAP;
            Metrics {
                left: margin,
                right: margin,
                top: margin,
                bottom: margin,
                chip: theme::CHIP_PHONE,
                corner_gap: 8.0,
                funds_pad: [10.0, 16.0, 10.0, 12.0],
                funds_radius: theme::R_CHIP,
                funds_gap: 10.0,
                funds_icon: 22.0,
                funds_num: theme::NUM_PHONE,
                funds_profit: 12.0,
                funds_track: 0.1,
                funds_line_gap: 4.0,
                turn_pad: 14.0,
                turn_font: 10.0,
                turn_track: 0.2,
                menu_icon: 20.0,
                hint_h: 36.0,
                hint_pad: 16.0,
                hint_font: theme::BODY,
                hint_at: HintAt::Bottom(row_bottom + button + STACK_GAP),
                button,
                button_radius: theme::R_BUTTON,
                undo_icon: 22.0,
                end_font: END_FONT,
                end_pad_l: 26.0,
                end_pad_r: 22.0,
                end_gap: 12.0,
                end_icon: 16.0,
                end_glow: 26.0,
                row_gap: 10.0,
                row_bottom,
                row_full_width: true,
            }
        }
        // Sheet 11 positions (compact corners, 56 px side margins clear the notch) with
        // the asset-spec phone tokens for sizes (decisions H2).
        Layout::PhoneLandscape => Metrics {
            left: 56.0,
            right: 56.0,
            top: 14.0,
            bottom: 20.0,
            chip: theme::CHIP_PHONE,
            corner_gap: 8.0,
            funds_pad: [8.0, 14.0, 8.0, 10.0],
            funds_radius: theme::R_CHIP,
            funds_gap: 10.0,
            funds_icon: 20.0,
            funds_num: theme::NUM_PHONE,
            funds_profit: 11.0,
            funds_track: 0.1,
            funds_line_gap: 4.0,
            turn_pad: 14.0,
            turn_font: 10.0,
            turn_track: 0.2,
            menu_icon: 18.0,
            hint_h: 36.0,
            hint_pad: 14.0,
            hint_font: 13.0,
            hint_at: HintAt::Top(18.0),
            button: theme::BUTTON_PHONE,
            button_radius: theme::R_BUTTON,
            undo_icon: 20.0,
            end_font: END_FONT,
            end_pad_l: 22.0,
            end_pad_r: 20.0,
            end_gap: 10.0,
            end_icon: 14.0,
            end_glow: 24.0,
            row_gap: 8.0,
            row_bottom: 20.0,
            row_full_width: false,
        },
    }
}

impl Metrics {
    /// The same metrics with every edge-anchored offset moved in by the safe area
    /// (`super::safe_shift`): the corners, the bottom row and the hint chip.
    pub fn inset(mut self, safe: SafeArea) -> Self {
        let [t, r, b, l] = safe;
        let (dt, dr, db, dl) = (
            safe_shift(self.top, t),
            safe_shift(self.right, r),
            safe_shift(self.bottom, b),
            safe_shift(self.left, l),
        );
        self.top += dt;
        self.right += dr;
        self.bottom += db;
        self.left += dl;
        self.row_bottom += db;
        self.hint_at = match self.hint_at {
            HintAt::Top(y) => HintAt::Top(y + dt),
            HintAt::Bottom(y) => HintAt::Bottom(y + db),
        };
        self
    }
}

/// What the builders use: the layout's metrics, cleared of the safe area.
pub fn metrics_in(layout: Layout, safe: SafeArea) -> Metrics {
    metrics(layout).inset(safe)
}

// ------------------------------------------------------------------ pure text + pulse

/// The funds number (U+2212 minus for a debt).
pub fn funds_text(money: i32) -> String {
    if money < 0 {
        format!("\u{2212}{}", money.unsigned_abs())
    } else {
        money.to_string()
    }
}

/// Profit per turn as the sheets write it: `+8 / TURN`, `−3 / TURN` (U+2212).
pub fn profit_text(profit: i32) -> String {
    let sign = if profit < 0 { '\u{2212}' } else { '+' };
    format!("{sign}{} / TURN", profit.unsigned_abs())
}

/// `TURN 07`: the round, counted from 1, two digits as on the sheets.
pub fn turn_text(round: u32) -> String {
    format!("TURN {:02}", round + 1)
}

/// The hint chip shows while there is a hint and the game is not over (the snapshot
/// says "Rivals are moving" after a win or loss because `human_turn` is false).
pub fn hint_shown(hint: &str, status: Option<GameStatus>) -> bool {
    !hint.is_empty() && !matches!(status, Some(GameStatus::Won | GameStatus::Lost))
}

/// The END TURN outline as (width px, alpha): on the shared clock, alpha
/// `0.8 × (1 − phase)` and width `2 + 6 × phase`; with reduced motion a static
/// alpha 0.5, width 4; `None` when the button does not pulse.
pub fn pulse_outline(pulsing: bool, reduced_motion: bool, phase: f32) -> Option<(f32, f32)> {
    if !pulsing {
        None
    } else if reduced_motion {
        Some((4.0, 0.5))
    } else {
        let p = phase.clamp(0.0, 1.0);
        Some((2.0 + 6.0 * p, 0.8 * (1.0 - p)))
    }
}

// ------------------------------------------------------------------ components

/// Everything the status row spawns at the top level (despawned on rebuild).
#[derive(Component)]
pub struct StatusWidget;

#[derive(Component)]
pub struct FundsChip;
#[derive(Component)]
pub struct TurnChip;
#[derive(Component)]
pub struct TurnDot;
#[derive(Component)]
pub struct MenuButton;
#[derive(Component)]
pub struct MenuPanel;
#[derive(Component)]
pub struct HintChip;
#[derive(Component)]
pub struct UndoButton;
#[derive(Component)]
pub struct EndTurnButton;
/// The undo + END TURN row: hidden while the bottom sheet is open (decisions H9).
#[derive(Component)]
pub struct BottomRow;

/// Text nodes the snapshot drives.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatusText {
    FundsNumber,
    FundsProfit,
    Turn,
    Hint,
}

/// A label or icon dimmed while its button is disabled; `base` is its enabled colour.
#[derive(Component, Clone, Copy, Debug)]
pub struct DimWhenDisabled {
    pub undo: bool,
    pub base: Color,
}

/// Opacity of a disabled button's label and icon.
const DISABLED_ALPHA: f32 = 0.35;

// ------------------------------------------------------------------ builders

fn glass_surface(layout: Layout) -> (BackgroundColor, BorderColor) {
    theme::glass(layout)
}

/// Funds icon, Michroma number, `+N / TURN` in Saira 600. Hidden until a province
/// is selected.
pub fn spawn_funds_chip(commands: &mut Commands, ctx: &Ctx) -> Entity {
    let m = metrics_in(ctx.layout, ctx.safe);
    let [t, r, b, l] = m.funds_pad;
    commands
        .spawn((
            FundsChip,
            Hovered::default(),
            Node {
                display: Display::None,
                align_items: AlignItems::Center,
                column_gap: px(m.funds_gap),
                padding: UiRect::new(px(l), px(r), px(t), px(b)),
                border: UiRect::all(px(1)),
                border_radius: BorderRadius::all(px(m.funds_radius)),
                ..default()
            },
            glass_surface(ctx.layout),
        ))
        .with_children(|c| {
            c.spawn(icon(ctx, "funds", m.funds_icon, ACCENT));
            c.spawn(container(Node {
                flex_direction: FlexDirection::Column,
                row_gap: px(m.funds_line_gap),
                ..default()
            }))
            .with_children(|c| {
                c.spawn((
                    StatusText::FundsNumber,
                    label(ctx, Face::Michroma, m.funds_num, 0.0, TEXT_NUMBER, ""),
                ));
                c.spawn((
                    StatusText::FundsProfit,
                    label(
                        ctx,
                        Face::SairaSemibold,
                        m.funds_profit,
                        m.funds_track,
                        ACCENT,
                        "",
                    ),
                ));
            });
        })
        .id()
}

/// `TURN n` with a dot in the colour of the fraction whose turn it is.
pub fn spawn_turn_chip(commands: &mut Commands, ctx: &Ctx) -> Entity {
    let m = metrics_in(ctx.layout, ctx.safe);
    commands
        .spawn((
            TurnChip,
            Hovered::default(),
            Node {
                height: px(m.chip),
                align_items: AlignItems::Center,
                column_gap: px(8),
                padding: UiRect::horizontal(px(m.turn_pad)),
                border: UiRect::all(px(1)),
                border_radius: BorderRadius::all(px(m.chip / 2.0)),
                ..default()
            },
            glass_surface(ctx.layout),
        ))
        .with_children(|c| {
            c.spawn((
                TurnDot,
                Node {
                    width: px(8),
                    height: px(8),
                    border_radius: BorderRadius::MAX,
                    ..default()
                },
                BackgroundColor(ACCENT),
                bevy::picking::Pickable::IGNORE,
            ));
            c.spawn((
                StatusText::Turn,
                label(
                    ctx,
                    Face::Michroma,
                    m.turn_font,
                    m.turn_track,
                    TEXT_MUTED,
                    "",
                ),
            ));
        })
        .id()
}

/// Round menu button; toggles the menu panel.
pub fn spawn_menu_button(commands: &mut Commands, ctx: &Ctx) -> Entity {
    let m = metrics_in(ctx.layout, ctx.safe);
    let (_, border) = glass_surface(ctx.layout);
    commands
        .spawn((
            MenuButton,
            button_base(
                Node {
                    width: px(m.chip),
                    height: px(m.chip),
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    border: UiRect::all(px(1)),
                    border_radius: BorderRadius::all(px(m.chip / 2.0)),
                    ..default()
                },
                ButtonLook::glass(ctx.layout),
            ),
            border,
            bevy::ui_widgets::observe(
                |_: On<bevy::ui_widgets::Activate>,
                 hud: Res<HudSnapshot>,
                 mut out: MessageWriter<UiCommand>| {
                    let open = !hud.menu_open;
                    info!("ui: button MENU ({})", if open { "open" } else { "close" });
                    out.write(UiCommand::Menu(open));
                },
            ),
        ))
        .with_children(|c| {
            c.spawn(icon(ctx, "menu", m.menu_icon, TEXT_ICON));
        })
        .id()
}

/// Glass panel under the menu button with `RESTART` and `CLOSE`; shown while
/// `menu_open`.
pub fn spawn_menu_panel(commands: &mut Commands, ctx: &Ctx) -> Entity {
    let m = metrics_in(ctx.layout, ctx.safe);
    let item = |commands: &mut ChildSpawnerCommands, text: &'static str, cmd: UiCommand| {
        let (_, border) = glass_surface(ctx.layout);
        commands
            .spawn((
                button_base(
                    Node {
                        height: px(m.chip),
                        align_items: AlignItems::Center,
                        justify_content: JustifyContent::Center,
                        padding: UiRect::horizontal(px(20)),
                        border: UiRect::all(px(1)),
                        border_radius: BorderRadius::all(px(theme::R_BUTTON)),
                        ..default()
                    },
                    ButtonLook::glass(ctx.layout),
                ),
                border,
                sends(text, cmd),
            ))
            .with_children(|c| {
                c.spawn(label(ctx, Face::Michroma, 11.0, 0.16, TEXT, text));
            });
    };
    commands
        .spawn((
            MenuPanel,
            StatusWidget,
            Hovered::default(),
            Node {
                display: Display::None,
                position_type: PositionType::Absolute,
                top: px(m.top + m.chip + 8.0),
                right: px(m.right),
                width: px(180),
                flex_direction: FlexDirection::Column,
                row_gap: px(6),
                padding: UiRect::all(px(6)),
                border: UiRect::all(px(1)),
                border_radius: BorderRadius::all(px(theme::R_CHIP)),
                ..default()
            },
            // The dark phone fill on every layout: without backdrop blur the 4.5 %
            // desktop glass leaves the board's towers legible through the labels.
            glass_surface(Layout::PhonePortrait),
            // Above the rest of the HUD.
            GlobalZIndex(10),
        ))
        .with_children(|c| {
            item(c, "RESTART", UiCommand::Restart);
            item(c, "CLOSE", UiCommand::Menu(false));
        })
        .id()
}

/// Context hint: Saira 400 body on a glass pill.
pub fn spawn_hint_chip(commands: &mut Commands, ctx: &Ctx) -> Entity {
    let m = metrics_in(ctx.layout, ctx.safe);
    let (top, bottom) = match m.hint_at {
        HintAt::Top(y) => (px(y), Val::Auto),
        HintAt::Bottom(y) => (Val::Auto, px(y)),
    };
    // A full-width, click-through strip centres the chip.
    let strip = commands
        .spawn((
            StatusWidget,
            container(Node {
                position_type: PositionType::Absolute,
                left: px(0),
                right: px(0),
                top,
                bottom,
                justify_content: JustifyContent::Center,
                ..default()
            }),
        ))
        .id();
    let chip = commands
        .spawn((
            HintChip,
            Hovered::default(),
            Node {
                display: Display::None,
                height: px(m.hint_h),
                align_items: AlignItems::Center,
                padding: UiRect::horizontal(px(m.hint_pad)),
                border: UiRect::all(px(1)),
                border_radius: BorderRadius::all(px(m.hint_h / 2.0)),
                ..default()
            },
            glass_surface(ctx.layout),
        ))
        .with_children(|c| {
            c.spawn((
                StatusText::Hint,
                label(ctx, Face::Saira, m.hint_font, 0.0, TEXT_ICON, ""),
            ));
        })
        .id();
    commands.entity(strip).add_child(chip);
    strip
}

/// Square glass undo button; disabled when there is nothing to undo.
pub fn spawn_undo_button(commands: &mut Commands, ctx: &Ctx) -> Entity {
    let m = metrics_in(ctx.layout, ctx.safe);
    let (_, border) = glass_surface(ctx.layout);
    commands
        .spawn((
            UndoButton,
            button_base(
                Node {
                    width: px(m.button),
                    height: px(m.button),
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    border: UiRect::all(px(1)),
                    border_radius: BorderRadius::all(px(m.button_radius)),
                    ..default()
                },
                ButtonLook::glass(ctx.layout),
            ),
            border,
            InteractionDisabled,
            sends("UNDO", UiCommand::Undo),
        ))
        .with_children(|c| {
            c.spawn((
                icon(ctx, "undo", m.undo_icon, TEXT_ICON),
                DimWhenDisabled {
                    undo: true,
                    base: TEXT_ICON,
                },
            ));
        })
        .id()
}

/// Accent-filled END TURN with the dark label and the end-turn icon, a glow, and
/// the pulse outline (`pulse_end_turn`); disabled off the human's turn.
pub fn spawn_end_turn_button(commands: &mut Commands, ctx: &Ctx) -> Entity {
    let m = metrics_in(ctx.layout, ctx.safe);
    let look = ButtonLook {
        normal: ACCENT,
        hover: ACCENT.mix(&Color::WHITE, 0.2),
        pressed: ACCENT.mix(&Color::BLACK, 0.15),
        disabled: ACCENT.with_alpha(DISABLED_ALPHA),
    };
    commands
        .spawn((
            EndTurnButton,
            button_base(
                Node {
                    height: px(m.button),
                    align_items: AlignItems::Center,
                    column_gap: px(m.end_gap),
                    padding: UiRect::new(px(m.end_pad_l), px(m.end_pad_r), px(0), px(0)),
                    border_radius: BorderRadius::all(px(m.button_radius)),
                    ..default()
                },
                look,
            ),
            BoxShadow::new(ACCENT.with_alpha(0.5), px(0), px(0), px(0), px(m.end_glow)),
            Outline::new(px(0), px(0), Color::NONE),
            InteractionDisabled,
            sends("END TURN", UiCommand::Command(Command::EndTurn)),
        ))
        .with_children(|c| {
            c.spawn((
                label(
                    ctx,
                    Face::Michroma,
                    m.end_font,
                    END_TRACK,
                    END_TURN_TEXT,
                    "END TURN",
                ),
                DimWhenDisabled {
                    undo: false,
                    base: END_TURN_TEXT,
                },
            ));
            c.spawn((
                icon(ctx, "end_turn", m.end_icon, END_TURN_TEXT),
                DimWhenDisabled {
                    undo: false,
                    base: END_TURN_TEXT,
                },
            ));
        })
        .id()
}

/// Spawns the whole status row for `ctx.layout` under `root`.
pub fn spawn_status(commands: &mut Commands, ctx: &Ctx, root: Entity) {
    let m = metrics_in(ctx.layout, ctx.safe);

    // Top left: funds.
    let funds = spawn_funds_chip(commands, ctx);
    let top_left = commands
        .spawn((
            StatusWidget,
            container(Node {
                position_type: PositionType::Absolute,
                left: px(m.left),
                top: px(m.top),
                ..default()
            }),
        ))
        .add_child(funds)
        .id();

    // Top right: turn chip and menu.
    let turn = spawn_turn_chip(commands, ctx);
    let menu = spawn_menu_button(commands, ctx);
    let top_right = commands
        .spawn((
            StatusWidget,
            container(Node {
                position_type: PositionType::Absolute,
                right: px(m.right),
                top: px(m.top),
                align_items: AlignItems::Center,
                column_gap: px(m.corner_gap),
                ..default()
            }),
        ))
        .add_children(&[turn, menu])
        .id();

    let hint = spawn_hint_chip(commands, ctx);

    // Bottom right (portrait: full width, undo left and END TURN right).
    let undo = spawn_undo_button(commands, ctx);
    let end = spawn_end_turn_button(commands, ctx);
    let mut row = Node {
        position_type: PositionType::Absolute,
        right: px(m.right),
        bottom: px(m.row_bottom),
        align_items: AlignItems::Center,
        column_gap: px(m.row_gap),
        ..default()
    };
    if m.row_full_width {
        row.left = px(m.left);
        row.justify_content = JustifyContent::SpaceBetween;
    }
    let bottom = commands
        .spawn((StatusWidget, BottomRow, container(row)))
        .add_children(&[undo, end])
        .id();

    let panel = spawn_menu_panel(commands, ctx);
    commands
        .entity(root)
        .add_children(&[top_left, top_right, hint, bottom, panel]);
}

// ------------------------------------------------------------------ systems

/// (Re)builds the status row for the current layout: on the first frame and
/// whenever the layout changes.
pub fn build_status(
    mut commands: Commands,
    layout: Res<CurrentLayout>,
    fonts: Res<theme::Fonts>,
    assets: Res<AssetServer>,
    hud: Res<HudSnapshot>,
    root: Single<Entity, With<HudRoot>>,
    old: Query<Entity, With<StatusWidget>>,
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
    spawn_status(&mut commands, &ctx, *root);
}

/// Mirrors the snapshot into the widgets: texts, what shows, what is disabled.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn sync_status(
    mut commands: Commands,
    hud: Res<HudSnapshot>,
    mut texts: Query<(&mut Text, &StatusText)>,
    mut nodes: Query<
        (&mut Node, Has<FundsChip>, Has<HintChip>, Has<BottomRow>),
        Or<(
            With<FundsChip>,
            With<HintChip>,
            With<MenuPanel>,
            With<BottomRow>,
        )>,
    >,
    mut dot: Query<&mut BackgroundColor, With<TurnDot>>,
    undo: Query<(Entity, Has<InteractionDisabled>), With<UndoButton>>,
    mut end: Query<(Entity, Has<InteractionDisabled>, &mut BoxShadow), With<EndTurnButton>>,
    mut dim_icons: Query<(&mut ImageNode, &DimWhenDisabled)>,
    mut dim_texts: Query<(&mut TextColor, &DimWhenDisabled)>,
) {
    for (mut text, which) in &mut texts {
        let want = match which {
            StatusText::FundsNumber => hud.province.map(|p| funds_text(p.money)),
            StatusText::FundsProfit => hud.province.map(|p| profit_text(p.profit)),
            StatusText::Turn => Some(turn_text(hud.round)),
            StatusText::Hint => Some(hud.hint.to_string()),
        }
        .unwrap_or_default();
        if text.0 != want {
            text.0 = want;
        }
    }
    for (mut node, funds, hint, row) in &mut nodes {
        // The sheet replaces the hint and the bottom row while it is open (sheet 10).
        let shown = if funds {
            hud.province.is_some()
        } else if hint {
            hint_shown(hud.hint, hud.status) && hud.sheet.is_none()
        } else if row {
            hud.sheet.is_none()
        } else {
            hud.menu_open
        };
        set_shown(&mut node, shown);
    }
    let turn_colour = fraction_color(hud.current_turn);
    for mut bg in &mut dot {
        if bg.0 != turn_colour {
            bg.0 = turn_colour;
        }
    }

    let undo_disabled = !hud.can_undo;
    let end_disabled = !hud.human_turn;
    for (e, has) in &undo {
        set_disabled(&mut commands, e, has, undo_disabled);
    }
    for (e, has, mut shadow) in &mut end {
        set_disabled(&mut commands, e, has, end_disabled);
        let glow = if end_disabled { 0.0 } else { 0.5 };
        // Read first: `first_mut` would mark the shadow changed every frame.
        if shadow.0.first().is_some_and(|s| s.color.alpha() != glow)
            && let Some(s) = shadow.0.first_mut()
        {
            s.color = ACCENT.with_alpha(glow);
        }
    }
    let alpha = |undo: bool| {
        let disabled = if undo { undo_disabled } else { end_disabled };
        if disabled { DISABLED_ALPHA } else { 1.0 }
    };
    for (mut img, dim) in &mut dim_icons {
        let c = dim.base.with_alpha(alpha(dim.undo));
        if img.color != c {
            img.color = c;
        }
    }
    for (mut color, dim) in &mut dim_texts {
        let c = dim.base.with_alpha(alpha(dim.undo));
        if color.0 != c {
            color.0 = c;
        }
    }
}

/// Drives the END TURN outline from the shared pulse clock each frame.
pub fn pulse_end_turn(
    hud: Res<HudSnapshot>,
    mut outline: Query<&mut Outline, With<EndTurnButton>>,
) {
    let (width, color) =
        match pulse_outline(hud.end_turn_pulses(), hud.reduced_motion, hud.pulse_phase) {
            Some((w, a)) => (px(w), ACCENT.with_alpha(a)),
            None => (px(0), Color::NONE),
        };
    for mut o in &mut outline {
        if o.width != width || o.color != color {
            o.width = width;
            o.color = color;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profit_and_funds_formatting() {
        assert_eq!(profit_text(8), "+8 / TURN");
        assert_eq!(profit_text(0), "+0 / TURN");
        assert_eq!(profit_text(-3), "\u{2212}3 / TURN");
        assert_eq!(funds_text(34), "34");
        assert_eq!(funds_text(-5), "\u{2212}5");
    }

    #[test]
    fn turn_counts_rounds_from_one() {
        assert_eq!(turn_text(0), "TURN 01");
        assert_eq!(turn_text(6), "TURN 07");
        assert_eq!(turn_text(99), "TURN 100");
    }

    #[test]
    fn pulse_outline_on_the_shared_clock() {
        assert_eq!(pulse_outline(false, false, 0.3), None);
        assert_eq!(pulse_outline(false, true, 0.3), None);
        assert_eq!(pulse_outline(true, false, 0.0), Some((2.0, 0.8)));
        let (w, a) = pulse_outline(true, false, 0.5).unwrap();
        assert!((w - 5.0).abs() < 1e-6 && (a - 0.4).abs() < 1e-6);
        let (w, a) = pulse_outline(true, false, 1.0).unwrap();
        assert!((w - 8.0).abs() < 1e-6 && a.abs() < 1e-6);
        // Reduced motion: static, whatever the phase.
        assert_eq!(pulse_outline(true, true, 0.0), Some((4.0, 0.5)));
        assert_eq!(pulse_outline(true, true, 0.7), Some((4.0, 0.5)));
    }

    #[test]
    fn end_turn_pulses_only_on_an_idle_human_turn() {
        let mut hud = HudSnapshot {
            human_turn: true,
            any_unit_ready: false,
            ..default()
        };
        assert!(hud.end_turn_pulses());
        hud.any_unit_ready = true;
        assert!(!hud.end_turn_pulses());
        hud.human_turn = false;
        hud.any_unit_ready = false;
        assert!(!hud.end_turn_pulses());
    }

    #[test]
    fn hint_hides_when_the_game_is_over() {
        assert!(hint_shown("Rivals are moving", Some(GameStatus::Playing)));
        assert!(!hint_shown("Rivals are moving", Some(GameStatus::Won)));
        assert!(!hint_shown("Rivals are moving", Some(GameStatus::Lost)));
        assert!(!hint_shown("", Some(GameStatus::Playing)));
    }

    #[test]
    fn metrics_follow_the_sheets_and_tokens() {
        let d = metrics(Layout::Desktop);
        assert_eq!(
            (d.left, d.right, d.button, d.chip),
            (32.0, 32.0, 64.0, 48.0)
        );
        let p = metrics(Layout::PhonePortrait);
        assert_eq!(
            (p.left, p.right, p.button, p.chip),
            (16.0, 16.0, 56.0, 44.0)
        );
        assert!(p.row_full_width);
        // Hint above the undo row, which sits above the tray.
        assert_eq!(p.row_bottom, 16.0 + 72.0 + 12.0);
        assert_eq!(p.hint_at, HintAt::Bottom(p.row_bottom + 56.0 + 12.0));
        let l = metrics(Layout::PhoneLandscape);
        assert_eq!((l.left, l.right), (56.0, 56.0));
        // Asset-spec tokens win over sheet 11's 52 px buttons / 16 px number and the
        // phone sheets' radius-16 funds chip (raised with Cam).
        assert_eq!((l.button, l.button_radius, l.funds_num), (56.0, 16.0, 18.0));
        assert_eq!((p.funds_radius, l.funds_radius), (18.0, 18.0));
        // END TURN label: Michroma 12 everywhere.
        assert!([d, p, l].iter().all(|m| m.end_font == 12.0));
        assert_eq!(l.hint_at, HintAt::Top(18.0));
        for m in [d, p, l] {
            assert!(m.button >= theme::TOUCH_MIN && m.chip >= theme::TOUCH_MIN);
        }
    }
}
