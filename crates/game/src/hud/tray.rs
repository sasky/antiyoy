//! The build tray and the desktop strength picker. Desktop (sheet 08): five labelled
//! glass buttons bottom-left, the cost under the label, and the strength picker above
//! UNIT while a unit is being placed. Phones (sheets 09, 11): an icon-only glass bar;
//! UNIT opens the RECRUIT/BUILD sheet (`sheet.rs`), the other items enter placement
//! directly. Reads `HudSnapshot`, writes `UiCommand` only (docs/decisions.md H8–H10).

use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::ui::InteractionDisabled;
use bevy::ui_widgets::{Activate, observe};
use bevy::window::PrimaryWindow;

use super::sheet::{self, SheetTab};
use super::status::PHONE_TRAY;
use super::theme::{self, ACCENT, GROWTH, TEXT};
use super::widgets::{
    ButtonLook, Ctx, Face, Tint, button_base, container, fade_children, icon, label, sends,
    set_disabled, set_look, set_shown,
};
use super::{CurrentLayout, HudRoot, Layout, SafeArea, safe_shift};
use crate::board::{HudSnapshot, UiCommand};
use crate::intent::TrayItem;
use crate::screens::Screen;

// ------------------------------------------------------------------ states

/// How a tray button, strength button or sheet card looks (asset-spec §HUD "build
/// tray … states").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayLook {
    /// Glass.
    Default,
    /// Accent tint and a 60 % accent border.
    Selected,
    /// 40 % opacity, still tappable (UNIT at a strength the province cannot pay while
    /// a cheaper unit fits).
    CantAfford,
    /// 40 % opacity and `InteractionDisabled`.
    Disabled,
}

impl TrayLook {
    pub fn alpha(self) -> f32 {
        match self {
            TrayLook::Default | TrayLook::Selected => 1.0,
            TrayLook::CantAfford | TrayLook::Disabled => theme::FADED,
        }
    }
}

/// Where `item` sits in `HudSnapshot.tray`.
pub fn tray_index(item: TrayItem) -> usize {
    TrayItem::ALL
        .iter()
        .position(|&i| i == item)
        .expect("tray item")
}

/// Hexes `item` could go to now. UNIT counts every strength: it opens the picker or
/// the RECRUIT sheet, where a cheaper unit may still fit (decisions H8).
pub fn item_targets(hud: &HudSnapshot, item: TrayItem) -> usize {
    match item {
        TrayItem::Unit => hud.units.iter().map(|u| u.targets).sum(),
        _ => hud.tray[tray_index(item)].targets,
    }
}

/// The tray button state: disabled without a province, off-turn or with nowhere to
/// go; selected while it is being placed; else faded when unaffordable.
pub fn tray_look(hud: &HudSnapshot, item: TrayItem) -> TrayLook {
    if hud.province.is_none() || !hud.human_turn || item_targets(hud, item) == 0 {
        TrayLook::Disabled
    } else if hud.placing == Some(item) {
        TrayLook::Selected
    } else if !hud.tray[tray_index(item)].affordable {
        TrayLook::CantAfford
    } else {
        TrayLook::Default
    }
}

/// A strength (1–4) in the desktop picker or on a RECRUIT card: disabled when that
/// unit has nowhere to go, selected when it is the picked strength.
pub fn strength_look(hud: &HudSnapshot, strength: u8) -> TrayLook {
    let unit = hud.units[(strength.clamp(1, 4) - 1) as usize];
    if hud.province.is_none() || !hud.human_turn || unit.targets == 0 {
        TrayLook::Disabled
    } else if hud.strength == strength {
        TrayLook::Selected
    } else if !unit.affordable {
        TrayLook::CantAfford
    } else {
        TrayLook::Default
    }
}

/// Fill, hover/pressed fills and border for a look over a surface whose own fill and
/// border are `fill` and `edge`; `tint` is the selected accent fill (CSS alpha).
pub fn look_colors(look: TrayLook, fill: Color, edge: Color, tint: f32) -> (ButtonLook, Color) {
    let fade = |c: Color| c.with_alpha(c.alpha() * look.alpha());
    match look {
        TrayLook::Selected => (
            ButtonLook {
                normal: theme::css_tint(ACCENT, tint),
                hover: theme::css_tint(ACCENT, tint + 0.05),
                pressed: theme::css_tint(ACCENT, tint + 0.10),
                disabled: theme::css_tint(ACCENT, tint),
            },
            theme::css_tint(ACCENT, theme::SELECTED_BORDER),
        ),
        TrayLook::Default | TrayLook::CantAfford | TrayLook::Disabled => (
            ButtonLook {
                normal: fade(fill),
                hover: fade(theme::css_white(0.08)),
                pressed: fade(theme::css_white(0.14)),
                disabled: fade(fill),
            },
            fade(edge),
        ),
    }
}

/// The cost as the tray prints it (an en dash when there is no price: a farm without
/// a province).
pub fn cost_text(cost: Option<i32>) -> String {
    cost.map_or_else(|| "\u{2013}".to_string(), |c| c.to_string())
}

// ------------------------------------------------------------------ metrics

/// Tray sizes per layout (CSS px; sheets 08, 09, 11 with the asset-spec tokens).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrayMetrics {
    pub left: f32,
    /// Phone portrait: the bar spans the width (right margin); else it hugs its buttons.
    pub right: Option<f32>,
    pub bottom: f32,
    /// Phones: a glass bar of this height around the buttons (radius `R_TRAY`).
    pub bar: Option<f32>,
    pub bar_pad: f32,
    pub gap: f32,
    /// Button width (`None`: share the bar) and height, radius, padding left/right.
    pub button_w: Option<f32>,
    pub button_h: f32,
    pub button_radius: f32,
    pub pad_l: f32,
    pub pad_r: f32,
    pub icon: f32,
    /// Desktop: Michroma label beside the icon, cost under it.
    pub labelled: bool,
    pub label_font: f32,
    pub cost_font: f32,
    pub inner_gap: f32,
}

pub fn tray_metrics(layout: Layout) -> TrayMetrics {
    match layout {
        Layout::Desktop => TrayMetrics {
            left: theme::MARGIN,
            right: None,
            bottom: theme::MARGIN,
            bar: None,
            bar_pad: 0.0,
            gap: 10.0,
            button_w: None,
            button_h: theme::BUTTON,
            button_radius: theme::R_BUTTON,
            pad_l: 14.0,
            pad_r: 20.0,
            icon: 32.0,
            labelled: true,
            label_font: 11.0,
            // Saira 600 labels are 12–13 (sheet 08 draws 15; raised, H8).
            cost_font: 13.0,
            inner_gap: 12.0,
        },
        Layout::PhonePortrait => TrayMetrics {
            left: theme::MARGIN_PHONE,
            right: Some(theme::MARGIN_PHONE),
            bottom: theme::MARGIN_PHONE,
            bar: Some(PHONE_TRAY),
            bar_pad: 4.0,
            gap: 4.0,
            button_w: None,
            button_h: PHONE_TRAY - 2.0 * 4.0 - 2.0,
            button_radius: 18.0,
            pad_l: 0.0,
            pad_r: 0.0,
            icon: 26.0,
            labelled: false,
            label_font: 0.0,
            cost_font: 12.0,
            inner_gap: 4.0,
        },
        Layout::PhoneLandscape => TrayMetrics {
            left: 56.0,
            right: None,
            bottom: 20.0,
            bar: Some(60.0),
            bar_pad: 4.0,
            gap: 4.0,
            button_w: Some(52.0),
            button_h: 60.0 - 2.0 * 4.0 - 2.0,
            button_radius: 14.0,
            pad_l: 0.0,
            pad_r: 0.0,
            icon: 22.0,
            labelled: false,
            label_font: 0.0,
            // Sheet 11 draws 11; the 12–13 label scale wins (raised, H8).
            cost_font: 12.0,
            inner_gap: 2.0,
        },
    }
}

impl TrayMetrics {
    /// The same metrics moved in by the safe area (`super::safe_shift`), edge by edge
    /// like the status row's, so the tray and the row above it move together.
    pub fn inset(mut self, safe: SafeArea) -> Self {
        let [_, r, b, l] = safe;
        self.left += safe_shift(self.left, l);
        self.right = self.right.map(|right| right + safe_shift(right, r));
        self.bottom += safe_shift(self.bottom, b);
        self
    }
}

/// What the builders use: the layout's tray metrics, cleared of the safe area.
pub fn tray_metrics_in(layout: Layout, safe: SafeArea) -> TrayMetrics {
    tray_metrics(layout).inset(safe)
}

/// Desktop strength picker (sheet 07): 72×64 buttons, radius 14, 8 apart, 8 above UNIT.
pub const PICKER_W: f32 = 72.0;
pub const PICKER_H: f32 = 64.0;
pub const PICKER_GAP: f32 = 8.0;
/// Below this window width (css px) the desktop tray drops its labels (icon and cost
/// only) so it clears the undo + END TURN row (decisions H8).
pub const DESKTOP_LABELS_MIN: f32 = 1140.0;

// ------------------------------------------------------------------ components

/// Everything the tray spawns at the top level (despawned on rebuild).
#[derive(Component)]
pub struct TrayWidget;

/// The tray's row or bar: hidden while the bottom sheet is open.
#[derive(Component)]
pub struct TrayBar;

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrayButton(pub TrayItem);

#[derive(Component)]
pub struct StrengthPicker;

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct StrengthButton(pub u8);

/// The cost text of a tray item.
#[derive(Component, Clone, Copy, Debug)]
pub struct TrayCost(pub TrayItem);

/// The desktop tray's Michroma labels (hidden on narrow desktop windows).
#[derive(Component)]
pub struct TrayLabel;

/// The UNIT icon: it follows the picked strength. Holds the icon name it shows.
#[derive(Component, Clone, Copy, Debug)]
pub struct UnitIcon(pub &'static str);

/// The glass surface a button sits on, for its default look.
#[derive(Component, Clone, Copy, Debug)]
pub struct Surface {
    pub fill: Color,
    pub edge: Color,
    pub tint: f32,
}

fn icon_color(item: TrayItem) -> Color {
    if item == TrayItem::Tree {
        GROWTH
    } else {
        ACCENT
    }
}

// ------------------------------------------------------------------ builders

/// One tray button for `item` (`strength` picks the unit icon).
fn spawn_tray_button(
    commands: &mut Commands,
    ctx: &Ctx,
    item: TrayItem,
    hud: &HudSnapshot,
) -> Entity {
    let m = tray_metrics_in(ctx.layout, ctx.safe);
    let surface = match ctx.layout {
        Layout::Desktop => Surface {
            fill: theme::css_white(theme::GLASS_FILL_ALPHA),
            edge: theme::css_white(theme::GLASS_BORDER_ALPHA),
            tint: theme::SELECTED_FILL,
        },
        // On the phone bar the buttons are bare until selected.
        _ => Surface {
            fill: Color::NONE,
            edge: Color::NONE,
            tint: theme::SELECTED_FILL_PHONE,
        },
    };
    let (look, edge) = look_colors(TrayLook::Disabled, surface.fill, surface.edge, surface.tint);
    let mut node = Node {
        height: px(m.button_h),
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        column_gap: px(m.inner_gap),
        row_gap: px(m.inner_gap),
        padding: UiRect::new(px(m.pad_l), px(m.pad_r), px(0), px(0)),
        border: UiRect::all(px(1)),
        border_radius: BorderRadius::all(px(m.button_radius)),
        ..default()
    };
    if !m.labelled {
        node.flex_direction = FlexDirection::Column;
        match m.button_w {
            Some(w) => node.width = px(w),
            None => {
                node.flex_grow = 1.0;
                node.flex_basis = px(0);
            }
        }
    }
    let name = item.label();
    let mut button = commands.spawn((
        TrayButton(item),
        button_base(node, look),
        BorderColor::all(edge),
        surface,
        InteractionDisabled,
    ));
    // Desktop UNIT and every item but UNIT on the phone: enter placement (the same
    // commands as the keys). Phone UNIT: open the RECRUIT sheet.
    match (item, ctx.layout) {
        (TrayItem::Unit, Layout::PhonePortrait | Layout::PhoneLandscape) => {
            button.insert(observe(
                |_: On<Activate>,
                 layout: Res<CurrentLayout>,
                 hud: Res<HudSnapshot>,
                 mut tab: ResMut<SheetTab>,
                 mut out: MessageWriter<UiCommand>| {
                    info!("ui: button UNIT (sheet)");
                    *tab = SheetTab::Recruit;
                    let h = sheet::sheet_height(layout.0, hud.safe_area);
                    out.write(UiCommand::Sheet(Some(h)));
                },
            ));
        }
        (_, Layout::Desktop) => {
            button.insert(sends(name, UiCommand::Tray(item)));
        }
        _ => {
            button.insert(observe(
                move |_: On<Activate>, hud: Res<HudSnapshot>, mut out: MessageWriter<UiCommand>| {
                    info!("ui: button {name}");
                    out.write(UiCommand::Tray(item));
                    if hud.sheet.is_some() {
                        out.write(UiCommand::Sheet(None));
                    }
                },
            ));
        }
    }
    let icon_name = item.icon(hud.strength);
    let colour = icon_color(item);
    button.with_children(|c| {
        let mut ic = c.spawn((icon(ctx, icon_name, m.icon, colour), Tint(colour)));
        if item == TrayItem::Unit {
            ic.insert(UnitIcon(icon_name));
        }
        let cost = (
            TrayCost(item),
            Tint(ACCENT),
            label(ctx, Face::SairaSemibold, m.cost_font, 0.0, ACCENT, ""),
        );
        if m.labelled {
            c.spawn(container(Node {
                flex_direction: FlexDirection::Column,
                row_gap: px(5),
                ..default()
            }))
            .with_children(|c| {
                c.spawn((
                    TrayLabel,
                    Tint(TEXT),
                    label(ctx, Face::Michroma, m.label_font, 0.16, TEXT, name),
                ));
                c.spawn(cost);
            });
        } else {
            c.spawn(cost);
        }
    });
    button.id()
}

/// Desktop: the strength picker above UNIT, hidden until a unit is being placed.
fn spawn_picker(commands: &mut Commands, ctx: &Ctx) -> Entity {
    let m = tray_metrics_in(ctx.layout, ctx.safe);
    let surface = Surface {
        fill: theme::css_white(theme::GLASS_FILL_ALPHA),
        edge: theme::css_white(theme::GLASS_BORDER_ALPHA),
        tint: theme::SELECTED_FILL,
    };
    let picker = commands
        .spawn((
            StrengthPicker,
            TrayWidget,
            container(Node {
                display: Display::None,
                position_type: PositionType::Absolute,
                left: px(m.left),
                bottom: px(m.bottom + m.button_h + PICKER_GAP),
                column_gap: px(PICKER_GAP),
                ..default()
            }),
        ))
        .id();
    for strength in 1..=4u8 {
        let (look, edge) =
            look_colors(TrayLook::Disabled, surface.fill, surface.edge, surface.tint);
        let icon_name = TrayItem::Unit.icon(strength);
        let b = commands
            .spawn((
                StrengthButton(strength),
                button_base(
                    Node {
                        width: px(PICKER_W),
                        height: px(PICKER_H),
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::Center,
                        justify_content: JustifyContent::Center,
                        row_gap: px(2),
                        border: UiRect::all(px(1)),
                        border_radius: BorderRadius::all(px(theme::R_PICKER)),
                        ..default()
                    },
                    look,
                ),
                BorderColor::all(edge),
                surface,
                InteractionDisabled,
                observe(move |_: On<Activate>, mut out: MessageWriter<UiCommand>| {
                    info!("ui: button STRENGTH {strength}");
                    // Exactly what key `strength` sends.
                    out.write(UiCommand::Strength(strength));
                    out.write(UiCommand::Tray(TrayItem::Unit));
                }),
            ))
            .with_children(|c| {
                c.spawn((icon(ctx, icon_name, 26.0, ACCENT), Tint(ACCENT)));
                c.spawn((
                    Tint(ACCENT),
                    label(
                        ctx,
                        Face::SairaSemibold,
                        13.0,
                        0.0,
                        ACCENT,
                        (strength as i32 * 10).to_string(),
                    ),
                    StrengthCost(strength),
                ));
            })
            .id();
        commands.entity(picker).add_child(b);
    }
    picker
}

/// A picker button's cost text (from `HudSnapshot.units`).
#[derive(Component, Clone, Copy, Debug)]
pub struct StrengthCost(pub u8);

/// Spawns the tray (and on desktop the picker) for `ctx.layout` under `root`.
pub fn spawn_tray(commands: &mut Commands, ctx: &Ctx, root: Entity, hud: &HudSnapshot) {
    let m = tray_metrics_in(ctx.layout, ctx.safe);
    let buttons: Vec<Entity> = TrayItem::ALL
        .iter()
        .map(|&item| spawn_tray_button(commands, ctx, item, hud))
        .collect();
    let mut node = Node {
        position_type: PositionType::Absolute,
        left: px(m.left),
        bottom: px(m.bottom),
        align_items: AlignItems::Center,
        column_gap: px(m.gap),
        ..default()
    };
    if let Some(r) = m.right {
        node.right = px(r);
    }
    let tray = match m.bar {
        // Phones: a glass bar that takes taps between its buttons (H1 gate).
        Some(h) => {
            node.height = px(h);
            node.padding = UiRect::all(px(m.bar_pad));
            node.border = UiRect::all(px(1));
            node.border_radius = BorderRadius::all(px(theme::R_TRAY));
            commands
                .spawn((
                    TrayWidget,
                    TrayBar,
                    Hovered::default(),
                    node,
                    theme::glass(ctx.layout),
                ))
                .id()
        }
        None => commands.spawn((TrayWidget, TrayBar, container(node))).id(),
    };
    commands.entity(tray).add_children(&buttons);
    commands.entity(root).add_child(tray);
    if ctx.layout == Layout::Desktop {
        let picker = spawn_picker(commands, ctx);
        commands.entity(root).add_child(picker);
    }
}

// ------------------------------------------------------------------ systems

/// (Re)builds the tray for the current layout: on the first frame and whenever the
/// layout changes.
pub fn build_tray(
    mut commands: Commands,
    layout: Res<CurrentLayout>,
    fonts: Res<theme::Fonts>,
    assets: Res<AssetServer>,
    hud: Res<HudSnapshot>,
    root: Single<Entity, With<HudRoot>>,
    old: Query<Entity, With<TrayWidget>>,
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
    spawn_tray(&mut commands, &ctx, *root, &hud);
}

/// The parts of a stateful button that `apply_look` sets.
pub type LookParts = (
    Entity,
    &'static mut ButtonLook,
    &'static mut BorderColor,
    &'static Surface,
    Has<InteractionDisabled>,
);
pub type LookItem<'w, 's> = bevy::ecs::query::QueryItem<'w, 's, LookParts>;

/// Applies a look: colours, `InteractionDisabled`, and the fade of the children.
pub fn apply_look(
    commands: &mut Commands,
    parts: LookItem,
    want: TrayLook,
    children: &Query<&Children>,
    tinted: &mut Query<(&Tint, Option<&mut TextColor>, Option<&mut ImageNode>)>,
) {
    let (entity, mut look, mut border, surface, disabled) = parts;
    let (colors, edge) = look_colors(want, surface.fill, surface.edge, surface.tint);
    set_look(&mut look, &mut border, colors, edge);
    set_disabled(commands, entity, disabled, want == TrayLook::Disabled);
    fade_children(entity, want.alpha(), children, tinted);
}

/// Mirrors the snapshot into the tray and picker: looks, costs, picker visibility and
/// the desktop labels.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn sync_tray(
    mut commands: Commands,
    hud: Res<HudSnapshot>,
    layout: Res<CurrentLayout>,
    window: Single<&Window, With<PrimaryWindow>>,
    mut buttons: Query<(LookParts, &TrayButton), Without<StrengthButton>>,
    mut strengths: Query<(LookParts, &StrengthButton), Without<TrayButton>>,
    mut picker: Query<&mut Node, (With<StrengthPicker>, Without<TrayLabel>, Without<TrayBar>)>,
    mut labels: Query<&mut Node, (With<TrayLabel>, Without<StrengthPicker>, Without<TrayBar>)>,
    mut bars: Query<&mut Node, (With<TrayBar>, Without<StrengthPicker>, Without<TrayLabel>)>,
    mut costs: Query<(&mut Text, Option<&TrayCost>, Option<&StrengthCost>)>,
    children: Query<&Children>,
    mut tinted: Query<(&Tint, Option<&mut TextColor>, Option<&mut ImageNode>)>,
) {
    for (parts, &TrayButton(item)) in &mut buttons {
        let want = tray_look(&hud, item);
        apply_look(&mut commands, parts, want, &children, &mut tinted);
    }
    for (parts, &StrengthButton(s)) in &mut strengths {
        let want = strength_look(&hud, s);
        apply_look(&mut commands, parts, want, &children, &mut tinted);
    }
    for (mut text, tray, strength) in &mut costs {
        let want = match (tray, strength) {
            (Some(&TrayCost(item)), _) => cost_text(hud.tray[tray_index(item)].cost),
            (_, Some(&StrengthCost(s))) => hud.units[(s.clamp(1, 4) - 1) as usize].cost.to_string(),
            _ => continue,
        };
        if text.0 != want {
            text.0 = want;
        }
    }
    let picking = layout.0 == Layout::Desktop && hud.placing == Some(TrayItem::Unit);
    for mut node in &mut picker {
        set_shown(&mut node, picking);
    }
    for mut node in &mut bars {
        set_shown(&mut node, hud.sheet.is_none());
    }
    let labelled = window.width() >= DESKTOP_LABELS_MIN;
    for mut node in &mut labels {
        set_shown(&mut node, labelled);
    }
}

/// Swaps the UNIT icon when the picked strength changes.
pub fn sync_unit_icon(
    hud: Res<HudSnapshot>,
    assets: Res<AssetServer>,
    mut icons: Query<(&mut UnitIcon, &mut ImageNode)>,
) {
    let want = TrayItem::Unit.icon(hud.strength);
    for (mut current, mut image) in &mut icons {
        if current.0 != want {
            current.0 = want;
            image.image = assets.load(theme::icon(want, hud.dpr));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::{ProvinceInfo, UnitOption};

    /// A human-turn snapshot with a province of `money`, every item and strength with
    /// `targets` hexes, priced as level 1 prices them.
    fn hud(money: i32, targets: usize) -> HudSnapshot {
        let mut hud = HudSnapshot {
            human_turn: true,
            province: Some(ProvinceInfo { money, profit: 5 }),
            ..default()
        };
        let costs = [10, 15, 35, 12, 10];
        for (t, cost) in hud.tray.iter_mut().zip(costs) {
            t.cost = Some(cost);
            t.affordable = money >= cost;
            t.targets = if money >= cost { targets } else { 0 };
        }
        for (i, u) in hud.units.iter_mut().enumerate() {
            let cost = 10 * (i as i32 + 1);
            *u = UnitOption {
                cost,
                upkeep: [2, 6, 18, 36][i],
                affordable: money >= cost,
                targets: if money >= cost { targets } else { 0 },
            };
        }
        hud
    }

    #[test]
    fn tray_states_default_selected_cant_afford_disabled() {
        let mut h = hud(20, 3);
        assert_eq!(tray_look(&h, TrayItem::Tower), TrayLook::Default);
        assert_eq!(tray_look(&h, TrayItem::Unit), TrayLook::Default);
        // Fortress (35) has no target at 20: disabled, not merely faded.
        assert_eq!(tray_look(&h, TrayItem::Fortress), TrayLook::Disabled);
        h.placing = Some(TrayItem::Tower);
        assert_eq!(tray_look(&h, TrayItem::Tower), TrayLook::Selected);
        assert_eq!(tray_look(&h, TrayItem::Farm), TrayLook::Default);
        // UNIT at a strength the province cannot pay, while a peasant fits: faded but
        // tappable, so the picker / sheet can still be reached.
        h.placing = None;
        h.strength = 4;
        h.tray[0] = crate::board::TrayState {
            item: TrayItem::Unit,
            cost: Some(40),
            affordable: false,
            targets: 0,
        };
        assert_eq!(tray_look(&h, TrayItem::Unit), TrayLook::CantAfford);
        assert_eq!(TrayLook::CantAfford.alpha(), 0.4);
        // Off-turn or without a province: everything disabled.
        h.human_turn = false;
        assert!(
            TrayItem::ALL
                .iter()
                .all(|&i| tray_look(&h, i) == TrayLook::Disabled)
        );
        let mut h = hud(20, 3);
        h.province = None;
        assert!(
            TrayItem::ALL
                .iter()
                .all(|&i| tray_look(&h, i) == TrayLook::Disabled)
        );
    }

    #[test]
    fn a_broke_province_disables_the_whole_tray_and_picker() {
        // Review focus: nothing affordable → every item and strength disabled, 40 %.
        let h = hud(0, 3);
        for item in TrayItem::ALL {
            assert_eq!(tray_look(&h, item), TrayLook::Disabled, "{item:?}");
        }
        for s in 1..=4 {
            assert_eq!(strength_look(&h, s), TrayLook::Disabled);
        }
        assert_eq!(item_targets(&h, TrayItem::Unit), 0);
        // Even while a unit placement is active (entered by key): still disabled.
        let mut h = h;
        h.placing = Some(TrayItem::Unit);
        assert_eq!(tray_look(&h, TrayItem::Unit), TrayLook::Disabled);
        let (look, _) = look_colors(TrayLook::Disabled, Color::WHITE, Color::WHITE, 0.1);
        assert!((look.normal.alpha() - 0.4).abs() < 1e-6);
    }

    #[test]
    fn strength_picker_highlights_the_picked_strength() {
        let mut h = hud(25, 2);
        h.strength = 2;
        assert_eq!(strength_look(&h, 1), TrayLook::Default);
        assert_eq!(strength_look(&h, 2), TrayLook::Selected);
        assert_eq!(strength_look(&h, 3), TrayLook::Disabled);
        assert_eq!(strength_look(&h, 4), TrayLook::Disabled);
    }

    #[test]
    fn selected_uses_the_accent_tint_and_border() {
        let (look, edge) = look_colors(TrayLook::Selected, Color::NONE, Color::NONE, 0.10);
        assert_eq!(look.normal, theme::css_tint(ACCENT, 0.10));
        assert_eq!(edge, theme::css_tint(ACCENT, 0.60));
        let (look, edge) = look_colors(TrayLook::Default, Color::BLACK, Color::WHITE, 0.10);
        assert_eq!((look.normal, edge), (Color::BLACK, Color::WHITE));
    }

    #[test]
    fn costs_print_or_dash() {
        assert_eq!(cost_text(Some(16)), "16");
        assert_eq!(cost_text(None), "\u{2013}");
    }

    #[test]
    fn tray_metrics_follow_the_sheets_and_tokens() {
        let d = tray_metrics(Layout::Desktop);
        assert_eq!(
            (d.left, d.bottom, d.button_h, d.button_radius),
            (32.0, 32.0, 64.0, 16.0)
        );
        assert!(d.labelled && d.bar.is_none());
        let p = tray_metrics(Layout::PhonePortrait);
        // The 72 px band status.rs reserves under the undo row.
        assert_eq!(
            (p.bar, p.left, p.right, p.bottom),
            (Some(72.0), 16.0, Some(16.0), 16.0)
        );
        let l = tray_metrics(Layout::PhoneLandscape);
        assert_eq!((l.left, l.bottom, l.bar), (56.0, 20.0, Some(60.0)));
        // Saira 600 labels sit on the asset-spec 12–13 scale.
        for m in [d, p, l] {
            assert!((12.0..=13.0).contains(&m.cost_font), "{}", m.cost_font);
        }
        for m in [p, l] {
            assert!(!m.labelled);
            assert!(m.button_h >= theme::TOUCH_MIN);
            assert!(m.button_w.is_none_or(|w| w >= theme::TOUCH_MIN));
        }
    }

    // The picker's buttons are touch targets too.
    const _: () = assert!(PICKER_W >= theme::TOUCH_MIN && PICKER_H >= theme::TOUCH_MIN);
}
