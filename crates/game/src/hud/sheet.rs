//! The phone RECRUIT / BUILD bottom sheet (sheet 10): a grab handle, the two tabs,
//! 2×2 option cards and CANCEL. It shows while `HudSnapshot.sheet` is set (phone
//! layouts only); the phone tray's UNIT opens it with `UiCommand::Sheet(Some(height))`,
//! a card places and closes it, CANCEL sends `Cancel` (which closes it board-side).
//! Reads `HudSnapshot`, writes `UiCommand` only (docs/decisions.md H8–H10).

use bevy::picking::Pickable;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::ui::InteractionDisabled;
use bevy::ui_widgets::{Activate, observe};

use super::theme::{self, ACCENT, GROWTH, TEXT, TEXT_DIM, TEXT_ICON, TEXT_MUTED};
use super::tray::{
    LookParts, Surface, TrayLook, apply_look, look_colors, strength_look, tray_look,
};
use super::widgets::{
    ButtonLook, Ctx, Face, Tint, button_base, container, icon, label, set_look, set_shown,
};
use super::{CurrentLayout, HudRoot, Layout, SafeArea};
use crate::board::{HudSnapshot, UiCommand};
use crate::intent::TrayItem;
use crate::screens::Screen;

// ------------------------------------------------------------------ model

/// The open tab. HUD-local: it never reaches the game.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SheetTab {
    #[default]
    Recruit,
    Build,
}

/// One option card.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum SheetCard {
    /// A unit of this strength (1–4).
    Unit(u8),
    /// A building or a tree.
    Build(TrayItem),
}

impl SheetCard {
    pub const RECRUIT: [SheetCard; 4] = [
        SheetCard::Unit(1),
        SheetCard::Unit(2),
        SheetCard::Unit(3),
        SheetCard::Unit(4),
    ];
    pub const BUILD: [SheetCard; 4] = [
        SheetCard::Build(TrayItem::Tower),
        SheetCard::Build(TrayItem::Fortress),
        SheetCard::Build(TrayItem::Farm),
        SheetCard::Build(TrayItem::Tree),
    ];

    pub fn name(self) -> &'static str {
        match self {
            SheetCard::Unit(1) => "PEASANT",
            SheetCard::Unit(2) => "SPEARMAN",
            SheetCard::Unit(3) => "BARON",
            SheetCard::Unit(_) => "KNIGHT",
            SheetCard::Build(item) => item.label(),
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            SheetCard::Unit(s) => TrayItem::Unit.icon(s),
            SheetCard::Build(item) => item.icon(1),
        }
    }

    /// What a tap sends: the same commands as the keys (strength, then the item), then
    /// the sheet closes with the placement active.
    pub fn commands(self) -> Vec<UiCommand> {
        match self {
            SheetCard::Unit(s) => vec![
                UiCommand::Strength(s),
                UiCommand::Tray(TrayItem::Unit),
                UiCommand::Sheet(None),
            ],
            SheetCard::Build(item) => vec![UiCommand::Tray(item), UiCommand::Sheet(None)],
        }
    }
}

/// What a card shows: the cost (accent) and the rest of its second line, and its look.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardInfo {
    pub cost: String,
    pub detail: String,
    pub look: TrayLook,
}

/// A card's contents from the snapshot. RECRUIT: the unit's price and upkeep
/// (sheet 10: `10 · −2/turn`); BUILD: the tray price (a farm's escalates). Short of
/// money: `need N more`; affordable with nowhere to go: `no free hex`.
pub fn card_info(hud: &HudSnapshot, card: SheetCard) -> CardInfo {
    let (cost, affordable, targets, upkeep, look) = match card {
        SheetCard::Unit(s) => {
            let u = hud.units[(s.clamp(1, 4) - 1) as usize];
            (
                Some(u.cost),
                u.affordable,
                u.targets,
                Some(u.upkeep),
                strength_look(hud, s),
            )
        }
        SheetCard::Build(item) => {
            let t = hud.tray[super::tray::tray_index(item)];
            (t.cost, t.affordable, t.targets, None, tray_look(hud, item))
        }
    };
    let money = hud.province.map(|p| p.money);
    let detail = match (cost, money) {
        (Some(c), Some(m)) if m < c => format!("· need {} more", c - m),
        _ if affordable && targets == 0 => "· no free hex".to_string(),
        _ => upkeep.map_or_else(String::new, |u| format!("· \u{2212}{u}/turn")),
    };
    CardInfo {
        cost: super::tray::cost_text(cost),
        detail,
        look,
    }
}

/// The line beside CANCEL.
pub fn sheet_hint(tab: SheetTab) -> &'static str {
    match tab {
        SheetTab::Recruit => "Pick a unit, then tap a lit hex",
        SheetTab::Build => "Pick a building, then tap a lit hex",
    }
}

// ------------------------------------------------------------------ metrics

/// Sheet sizes per phone layout (CSS px, sheet 10; landscape compacted to fit 390).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SheetMetrics {
    /// `None`: full width; else this wide, centred.
    pub width: Option<f32>,
    pub pad_top: f32,
    pub pad_side: f32,
    pub pad_bottom: f32,
    pub gap: f32,
    pub tab_h: f32,
    pub card_h: f32,
    pub card_gap: f32,
    pub card_icon: f32,
    pub footer_h: f32,
}

const HANDLE_H: f32 = 4.0;
/// Tabs sit in a 4 px padded, 1 px bordered track.
const TAB_TRACK: f32 = 2.0 * 4.0 + 2.0;

pub fn sheet_metrics(layout: Layout) -> SheetMetrics {
    match layout {
        Layout::PhoneLandscape => SheetMetrics {
            width: Some(520.0),
            pad_top: 10.0,
            pad_side: 20.0,
            pad_bottom: 14.0,
            gap: 10.0,
            tab_h: theme::TOUCH_MIN,
            card_h: 56.0,
            card_gap: 8.0,
            card_icon: 28.0,
            footer_h: theme::TOUCH_MIN,
        },
        // Sheet 10 (its 34 px bottom padding is the home-indicator inset; without an
        // inset 20, see `sheet_metrics_in`).
        _ => SheetMetrics {
            width: None,
            pad_top: 12.0,
            pad_side: 20.0,
            pad_bottom: 20.0,
            gap: 16.0,
            tab_h: theme::TOUCH_MIN,
            card_h: 88.0,
            card_gap: 10.0,
            card_icon: 36.0,
            footer_h: theme::TOUCH_MIN,
        },
    }
}

/// The layout's sheet metrics with the bottom padding at least the bottom safe-area
/// inset: sheet 10 draws 34 px, the iPhone home-indicator inset, under the CANCEL row,
/// so the inset replaces the padding rather than adding to it (docs/decisions.md V15).
pub fn sheet_metrics_in(layout: Layout, safe: SafeArea) -> SheetMetrics {
    let mut m = sheet_metrics(layout);
    m.pad_bottom = m.pad_bottom.max(safe[2]);
    m
}

/// The sheet's full height (css px) in `layout`, top border included: what
/// `UiCommand::Sheet` reports and the node's fixed height.
pub fn sheet_height(layout: Layout, safe: SafeArea) -> f32 {
    let m = sheet_metrics_in(layout, safe);
    1.0 + m.pad_top
        + HANDLE_H
        + m.gap
        + (m.tab_h + TAB_TRACK)
        + m.gap
        + (2.0 * m.card_h + m.card_gap)
        + m.gap
        + m.footer_h
        + m.pad_bottom
}

// ------------------------------------------------------------------ components

/// Everything the sheet spawns at the top level (despawned on rebuild).
#[derive(Component)]
pub struct SheetWidget;

#[derive(Component)]
pub struct BottomSheet;

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct SheetTabButton(pub SheetTab);

/// The grid of a tab's four cards.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct SheetGrid(pub SheetTab);

/// A card's cost or detail text.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardText {
    Cost(SheetCard),
    Detail(SheetCard),
}

#[derive(Component)]
pub struct SheetHint;

// ------------------------------------------------------------------ builders

fn spawn_card(c: &mut ChildSpawnerCommands, ctx: &Ctx, card: SheetCard) {
    let m = sheet_metrics_in(ctx.layout, ctx.safe);
    let surface = Surface {
        fill: theme::css_white(0.04),
        edge: theme::css_white(0.10),
        tint: theme::SELECTED_FILL_PHONE,
    };
    let (look, edge) = look_colors(TrayLook::Disabled, surface.fill, surface.edge, surface.tint);
    let colour = if card == SheetCard::Build(TrayItem::Tree) {
        GROWTH
    } else {
        ACCENT
    };
    let name = card.name();
    c.spawn((
        card,
        button_base(
            Node {
                flex_grow: 1.0,
                flex_basis: px(0),
                // Equal halves (CSS `minmax(0, 1fr)`): long names never widen a card.
                min_width: px(0),
                height: px(m.card_h),
                align_items: AlignItems::Center,
                column_gap: px(10),
                padding: UiRect::horizontal(px(12)),
                border: UiRect::all(px(1)),
                border_radius: BorderRadius::all(px(theme::R_BUTTON)),
                ..default()
            },
            look,
        ),
        BorderColor::all(edge),
        surface,
        InteractionDisabled,
        observe(move |_: On<Activate>, mut out: MessageWriter<UiCommand>| {
            info!("ui: button {name}");
            for cmd in card.commands() {
                out.write(cmd);
            }
        }),
    ))
    .with_children(|c| {
        c.spawn((icon(ctx, card.icon(), m.card_icon, colour), Tint(colour)));
        c.spawn(container(Node {
            flex_direction: FlexDirection::Column,
            row_gap: px(6),
            ..default()
        }))
        .with_children(|c| {
            c.spawn((
                Tint(TEXT),
                label(ctx, Face::Michroma, 11.0, 0.1, TEXT, name),
            ));
            c.spawn(container(Node {
                column_gap: px(4),
                ..default()
            }))
            .with_children(|c| {
                c.spawn((
                    CardText::Cost(card),
                    Tint(ACCENT),
                    label(ctx, Face::SairaSemibold, 13.0, 0.0, ACCENT, ""),
                ));
                c.spawn((
                    CardText::Detail(card),
                    Tint(TEXT_DIM),
                    label(ctx, Face::Saira, 13.0, 0.0, TEXT_DIM, ""),
                ));
            });
        });
    });
}

fn spawn_grid(c: &mut ChildSpawnerCommands, ctx: &Ctx, tab: SheetTab, cards: [SheetCard; 4]) {
    let m = sheet_metrics_in(ctx.layout, ctx.safe);
    c.spawn((
        SheetGrid(tab),
        container(Node {
            display: if tab == SheetTab::Recruit {
                Display::Flex
            } else {
                Display::None
            },
            flex_direction: FlexDirection::Column,
            row_gap: px(m.card_gap),
            ..default()
        }),
    ))
    .with_children(|c| {
        for row in cards.chunks(2) {
            c.spawn(container(Node {
                column_gap: px(m.card_gap),
                ..default()
            }))
            .with_children(|c| {
                for &card in row {
                    spawn_card(c, ctx, card);
                }
            });
        }
    });
}

fn spawn_tab(c: &mut ChildSpawnerCommands, ctx: &Ctx, tab: SheetTab) {
    let m = sheet_metrics_in(ctx.layout, ctx.safe);
    let text = match tab {
        SheetTab::Recruit => "RECRUIT",
        SheetTab::Build => "BUILD",
    };
    let surface = Surface {
        fill: Color::NONE,
        edge: Color::NONE,
        tint: theme::SELECTED_FILL_PHONE,
    };
    let (look, edge) = look_colors(TrayLook::Default, surface.fill, surface.edge, surface.tint);
    c.spawn((
        SheetTabButton(tab),
        button_base(
            Node {
                flex_grow: 1.0,
                flex_basis: px(0),
                height: px(m.tab_h),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                border: UiRect::all(px(1)),
                // Sheet 10 draws 12; the nearest token is the picker's 14 (raised, H9).
                border_radius: BorderRadius::all(px(theme::R_PICKER)),
                ..default()
            },
            look,
        ),
        BorderColor::all(edge),
        surface,
        observe(move |_: On<Activate>, mut current: ResMut<SheetTab>| {
            info!("ui: button {text}");
            *current = tab;
        }),
    ))
    .with_children(|c| {
        c.spawn((
            Tint(TEXT_MUTED),
            label(ctx, Face::Michroma, 11.0, 0.16, TEXT_MUTED, text),
        ));
    });
}

/// The sheet, hidden until `HudSnapshot.sheet` is set. Phone layouts only.
pub fn spawn_sheet(commands: &mut Commands, ctx: &Ctx, root: Entity) {
    let m = sheet_metrics_in(ctx.layout, ctx.safe);
    let mut node = Node {
        display: Display::None,
        position_type: PositionType::Absolute,
        bottom: px(0),
        height: px(sheet_height(ctx.layout, ctx.safe)),
        flex_direction: FlexDirection::Column,
        row_gap: px(m.gap),
        padding: UiRect::new(
            px(m.pad_side),
            px(m.pad_side),
            px(m.pad_top),
            px(m.pad_bottom),
        ),
        border: UiRect::top(px(1)),
        border_radius: BorderRadius::top(px(theme::R_SHEET)),
        ..default()
    };
    match m.width {
        None => {
            node.left = px(0);
            node.right = px(0);
        }
        Some(w) => {
            node.width = px(w);
            node.left = percent(50.0);
            node.margin.left = px(-w / 2.0);
        }
    }
    let sheet = commands
        .spawn((
            BottomSheet,
            SheetWidget,
            // Taps between the cards stay on the sheet (H1 gate).
            Hovered::default(),
            node,
            BackgroundColor(theme::sheet_fill()),
            BorderColor::all(theme::css_white(0.14)),
            BoxShadow::new(Color::BLACK.with_alpha(0.5), px(0), px(-20), px(0), px(40)),
            // Above the tray and the status row; the menu panel (10) stays on top.
            GlobalZIndex(5),
        ))
        .with_children(|c| {
            // Grab handle.
            c.spawn((
                Node {
                    align_self: AlignSelf::Center,
                    width: px(40),
                    height: px(HANDLE_H),
                    flex_shrink: 0.0,
                    border_radius: BorderRadius::all(px(2)),
                    ..default()
                },
                BackgroundColor(theme::css_white(0.25)),
                Pickable::IGNORE,
            ));
            // Tabs.
            c.spawn((
                Node {
                    column_gap: px(4),
                    padding: UiRect::all(px(4)),
                    border: UiRect::all(px(1)),
                    border_radius: BorderRadius::all(px(theme::R_BUTTON)),
                    flex_shrink: 0.0,
                    ..default()
                },
                BackgroundColor(theme::css_white(0.04)),
                BorderColor::all(theme::css_white(0.10)),
                Pickable::IGNORE,
            ))
            .with_children(|c| {
                spawn_tab(c, ctx, SheetTab::Recruit);
                spawn_tab(c, ctx, SheetTab::Build);
            });
            spawn_grid(c, ctx, SheetTab::Recruit, SheetCard::RECRUIT);
            spawn_grid(c, ctx, SheetTab::Build, SheetCard::BUILD);
            // Hint and CANCEL.
            c.spawn(container(Node {
                height: px(m.footer_h),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::SpaceBetween,
                column_gap: px(12),
                flex_shrink: 0.0,
                ..default()
            }))
            .with_children(|c| {
                c.spawn((
                    SheetHint,
                    label(ctx, Face::Saira, theme::BODY, 0.0, TEXT_MUTED, ""),
                ));
                c.spawn((
                    button_base(
                        Node {
                            height: px(m.footer_h),
                            align_items: AlignItems::Center,
                            padding: UiRect::horizontal(px(18)),
                            border: UiRect::all(px(1)),
                            border_radius: BorderRadius::all(px(theme::R_BUTTON)),
                            ..default()
                        },
                        ButtonLook {
                            normal: theme::css_white(0.05),
                            hover: theme::css_white(0.08),
                            pressed: theme::css_white(0.14),
                            disabled: theme::css_white(0.05),
                        },
                    ),
                    BorderColor::all(theme::css_white(0.14)),
                    super::widgets::sends("CANCEL", UiCommand::Cancel),
                ))
                .with_children(|c| {
                    c.spawn(label(ctx, Face::Michroma, 10.0, 0.16, TEXT_ICON, "CANCEL"));
                });
            });
        })
        .id();
    commands.entity(root).add_child(sheet);
}

// ------------------------------------------------------------------ systems

/// (Re)builds the sheet on a layout change (phone layouts only). An open sheet stays
/// open in the new layout and reports its new height; on desktop it closes.
#[allow(clippy::too_many_arguments)]
pub fn build_sheet(
    mut commands: Commands,
    layout: Res<CurrentLayout>,
    fonts: Res<theme::Fonts>,
    assets: Res<AssetServer>,
    hud: Res<HudSnapshot>,
    root: Single<Entity, With<HudRoot>>,
    old: Query<Entity, With<SheetWidget>>,
    mut out: MessageWriter<UiCommand>,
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
    if let Some(cmd) = reopen(hud.sheet, layout.0, hud.safe_area) {
        out.write(cmd);
    }
    if layout.0 == Layout::Desktop {
        return;
    }
    let ctx = Ctx {
        layout: layout.0,
        fonts: &fonts,
        assets: &assets,
        dpr: hud.dpr,
        safe: hud.safe_area,
    };
    spawn_sheet(&mut commands, &ctx, *root);
}

/// After a layout (or safe-area) change with the sheet open: the new height, or
/// closed on desktop.
pub fn reopen(open: Option<f32>, layout: Layout, safe: SafeArea) -> Option<UiCommand> {
    let open = open?;
    match layout {
        Layout::Desktop => Some(UiCommand::Sheet(None)),
        _ => {
            let h = sheet_height(layout, safe);
            (h != open).then_some(UiCommand::Sheet(Some(h)))
        }
    }
}

/// Mirrors the snapshot and the tab into the sheet.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn sync_sheet(
    mut commands: Commands,
    hud: Res<HudSnapshot>,
    tab: Res<SheetTab>,
    mut nodes: Query<(&mut Node, Option<&SheetGrid>), Or<(With<BottomSheet>, With<SheetGrid>)>>,
    mut cards: Query<(LookParts, &SheetCard), Without<SheetTabButton>>,
    mut tabs: Query<
        (
            &mut ButtonLook,
            &mut BorderColor,
            &SheetTabButton,
            &Children,
        ),
        Without<SheetCard>,
    >,
    mut texts: Query<(&mut Text, Option<&CardText>, Has<SheetHint>)>,
    children: Query<&Children>,
    mut tinted: Query<(&Tint, Option<&mut TextColor>, Option<&mut ImageNode>)>,
) {
    for (mut node, grid) in &mut nodes {
        let shown = match grid {
            Some(&SheetGrid(t)) => t == *tab,
            None => hud.sheet.is_some(),
        };
        set_shown(&mut node, shown);
    }
    if hud.sheet.is_none() {
        return;
    }
    for (parts, &card) in &mut cards {
        let want = card_info(&hud, card).look;
        apply_look(&mut commands, parts, want, &children, &mut tinted);
    }
    for (mut look, mut border, &SheetTabButton(t), kids) in &mut tabs {
        let on = t == *tab;
        let face = if on {
            TrayLook::Selected
        } else {
            TrayLook::Default
        };
        let (colors, edge) =
            look_colors(face, Color::NONE, Color::NONE, theme::SELECTED_FILL_PHONE);
        set_look(&mut look, &mut border, colors, edge);
        let text = if on { ACCENT } else { TEXT_MUTED };
        for &k in kids {
            if let Ok((_, Some(mut c), _)) = tinted.get_mut(k)
                && c.0 != text
            {
                c.0 = text;
            }
        }
    }
    for (mut text, card, hint) in &mut texts {
        let want = match (card, hint) {
            (Some(&CardText::Cost(c)), _) => card_info(&hud, c).cost,
            (Some(&CardText::Detail(c)), _) => card_info(&hud, c).detail,
            (None, true) => sheet_hint(*tab).to_string(),
            _ => continue,
        };
        if text.0 != want {
            text.0 = want;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::{ProvinceInfo, TrayState, UnitOption};

    fn hud(money: i32) -> HudSnapshot {
        let mut hud = HudSnapshot {
            human_turn: true,
            province: Some(ProvinceInfo { money, profit: 5 }),
            ..default()
        };
        let costs = [10, 15, 35, 16, 10];
        hud.tray = std::array::from_fn(|i| TrayState {
            item: TrayItem::ALL[i],
            cost: Some(costs[i]),
            affordable: money >= costs[i],
            targets: if money >= costs[i] { 4 } else { 0 },
        });
        hud.units = std::array::from_fn(|i| {
            let cost = 10 * (i as i32 + 1);
            UnitOption {
                cost,
                upkeep: [2, 6, 18, 36][i],
                affordable: money >= cost,
                targets: if money >= cost { 4 } else { 0 },
            }
        });
        hud
    }

    #[test]
    fn recruit_cards_show_price_upkeep_or_what_is_missing() {
        let h = hud(34);
        let names: Vec<_> = SheetCard::RECRUIT.iter().map(|c| c.name()).collect();
        assert_eq!(names, ["PEASANT", "SPEARMAN", "BARON", "KNIGHT"]);
        let icons: Vec<_> = SheetCard::RECRUIT.iter().map(|c| c.icon()).collect();
        assert_eq!(icons, ["peasant", "spearman", "baron", "knight"]);
        let costs: Vec<_> = SheetCard::RECRUIT
            .iter()
            .map(|&c| card_info(&h, c).cost)
            .collect();
        assert_eq!(costs, ["10", "20", "30", "40"]);
        // Sheet 10: `10 · −2/turn`, the picked strength selected, knight short by 6.
        let peasant = card_info(&h, SheetCard::Unit(1));
        assert_eq!(peasant.detail, "· \u{2212}2/turn");
        assert_eq!(peasant.look, TrayLook::Selected);
        assert_eq!(
            card_info(&h, SheetCard::Unit(3)).detail,
            "· \u{2212}18/turn"
        );
        let knight = card_info(&h, SheetCard::Unit(4));
        assert_eq!(knight.detail, "· need 6 more");
        assert_eq!(knight.look, TrayLook::Disabled);
    }

    #[test]
    fn build_cards_use_the_tray_prices() {
        let mut h = hud(20);
        let names: Vec<_> = SheetCard::BUILD.iter().map(|c| c.name()).collect();
        assert_eq!(names, ["TOWER", "FORTRESS", "FARM", "TREE"]);
        let costs: Vec<_> = SheetCard::BUILD
            .iter()
            .map(|&c| card_info(&h, c).cost)
            .collect();
        // The farm shows its current (escalated) price.
        assert_eq!(costs, ["15", "35", "16", "10"]);
        assert_eq!(card_info(&h, SheetCard::Build(TrayItem::Tower)).detail, "");
        assert_eq!(
            card_info(&h, SheetCard::Build(TrayItem::Fortress)).detail,
            "· need 15 more"
        );
        // Affordable but nowhere to go.
        h.tray[1].targets = 0;
        let tower = card_info(&h, SheetCard::Build(TrayItem::Tower));
        assert_eq!(
            (tower.detail.as_str(), tower.look),
            ("· no free hex", TrayLook::Disabled)
        );
        h.placing = Some(TrayItem::Farm);
        assert_eq!(
            card_info(&h, SheetCard::Build(TrayItem::Farm)).look,
            TrayLook::Selected
        );
    }

    #[test]
    fn a_broke_province_disables_every_card() {
        let h = hud(0);
        for card in SheetCard::RECRUIT.into_iter().chain(SheetCard::BUILD) {
            let info = card_info(&h, card);
            assert_eq!(info.look, TrayLook::Disabled, "{card:?}");
            assert!(
                info.detail.starts_with("· need"),
                "{card:?}: {}",
                info.detail
            );
        }
    }

    #[test]
    fn cards_send_the_key_commands_then_close() {
        assert_eq!(
            SheetCard::Unit(2).commands(),
            [
                UiCommand::Strength(2),
                UiCommand::Tray(TrayItem::Unit),
                UiCommand::Sheet(None)
            ]
        );
        assert_eq!(
            SheetCard::Build(TrayItem::Farm).commands(),
            [UiCommand::Tray(TrayItem::Farm), UiCommand::Sheet(None)]
        );
    }

    #[test]
    fn sheet_height_adds_up_and_fits_the_layouts() {
        // 1 + 12 + 4 + 16 + 54 + 16 + 186 + 16 + 44 + 20.
        assert_eq!(sheet_height(Layout::PhonePortrait, [0.0; 4]), 369.0);
        // With the iPhone home indicator (34 px) the padding is the inset: 369 − 20 + 34.
        assert_eq!(sheet_height(Layout::PhonePortrait, IPHONE), 383.0);
        // Landscape: under the 390 px height, below the 58 px top chips.
        let l = sheet_height(Layout::PhoneLandscape, [0.0; 4]);
        assert!(l <= 390.0 - 58.0, "{l}");
        for layout in [Layout::PhonePortrait, Layout::PhoneLandscape] {
            let m = sheet_metrics(layout);
            assert!(m.tab_h >= theme::TOUCH_MIN && m.card_h >= theme::TOUCH_MIN);
            assert!(m.footer_h >= theme::TOUCH_MIN);
        }
    }

    #[test]
    fn a_rotation_reopens_the_sheet_at_the_new_height() {
        let none = [0.0; 4];
        let p = sheet_height(Layout::PhonePortrait, none);
        let l = sheet_height(Layout::PhoneLandscape, none);
        assert_eq!(reopen(None, Layout::PhoneLandscape, none), None);
        assert_eq!(
            reopen(Some(p), Layout::PhoneLandscape, none),
            Some(UiCommand::Sheet(Some(l)))
        );
        assert_eq!(reopen(Some(p), Layout::PhonePortrait, none), None);
        assert_eq!(
            reopen(Some(l), Layout::Desktop, none),
            Some(UiCommand::Sheet(None))
        );
        // A new safe area (a rotation on a notched phone) reports the new height.
        assert_eq!(
            reopen(Some(p), Layout::PhonePortrait, IPHONE),
            Some(UiCommand::Sheet(Some(sheet_height(
                Layout::PhonePortrait,
                IPHONE
            ))))
        );
    }

    /// iPhone portrait insets (top 47, bottom 34).
    const IPHONE: SafeArea = [47.0, 0.0, 34.0, 0.0];
}
