//! Hex info (asset-spec §Layouts & input: "long-press 400 ms / hover hex info (owner,
//! defence, province funds, tent cover)"): a small dark glass chip, beside the pointer on
//! desktop, docked above the tray on phones. Shown while `HudSnapshot.hex_info` is set.
//! It never takes a hit (`Pickable::IGNORE`, no `Hovered`), so the board under the
//! pointer keeps its hover and taps. See docs/decisions.md H11.

use antiyoy_core::{GameStatus, Object};
use bevy::input::touch::Touches;
use bevy::picking::Pickable;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use super::status::{self, HintAt, funds_text};
use super::theme::{self, ACCENT, TEXT, TEXT_ICON, TEXT_MUTED, TEXT_NUMBER};
use super::tray;
use super::widgets::{Ctx, Face, container, icon, label, set_shown};
use super::{CurrentLayout, HudRoot, Layout, SafeArea};
use crate::board::HudSnapshot;
use crate::intent::HexInfo;
use crate::palette::{NEUTRAL, fraction_color, fraction_hex};
use crate::screens::Screen;

// ------------------------------------------------------------------ pure text + place

/// What the panel says about a hex.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InfoText {
    /// `YOU`, `RIVAL` or `NEUTRAL`.
    pub owner: &'static str,
    /// `DEF n`: what an attacker must beat.
    pub defense: String,
    /// The province's funds, when the hex is in one.
    pub funds: Option<String>,
    /// `COVERED BY TOWER` (or `TOWN`, `FORTRESS`) when a building sets the defence.
    pub cover: Option<String>,
}

pub fn info_text(info: &HexInfo, human: u8) -> InfoText {
    let owner = if info.owner == human {
        "YOU"
    } else if fraction_hex(info.owner) == NEUTRAL {
        // Fraction 7, by the palette's own fraction → colour rule.
        "NEUTRAL"
    } else {
        "RIVAL"
    };
    InfoText {
        owner,
        defense: format!("DEF {}", info.defense),
        funds: info.province_money.map(funds_text),
        cover: info
            .covered_by
            .and_then(building_name)
            .map(|b| format!("COVERED BY {b}")),
    }
}

/// The tray's names for the buildings that defend (the strong tower is FORTRESS).
fn building_name(object: Object) -> Option<&'static str> {
    match object {
        Object::Town => Some("TOWN"),
        Object::Tower => Some("TOWER"),
        Object::StrongTower => Some("FORTRESS"),
        _ => None,
    }
}

/// Where the panel sits: offsets (css px) from the window edges, `None` = auto, and
/// whether it is centred horizontally (then `left` and `right` are both 0).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Anchor {
    pub left: Option<f32>,
    pub right: Option<f32>,
    pub top: Option<f32>,
    pub bottom: Option<f32>,
    pub centred: bool,
}

/// Gap between the pointer and the panel: a mouse pointer, and a finger (above it, so
/// the hand does not cover the panel).
pub const POINTER_GAP: f32 = 16.0;
pub const FINGER_GAP: f32 = 48.0;
/// The panel never comes closer than this to a window edge.
pub const EDGE: f32 = 8.0;
/// Gap above the hint chip (portrait), the tray (landscape) or an open sheet.
pub const DOCK_GAP: f32 = 12.0;

/// Beside the pointer (desktop): toward the window's larger free half on each axis, so
/// a panel smaller than half the window always fits, and at least [`EDGE`] inside it.
/// A finger puts the panel above the touch while there is room (`FINGER_GAP` + 120 px).
pub fn near_pointer(pointer: Vec2, window: Vec2, touch: bool) -> Anchor {
    let gap = if touch { FINGER_GAP } else { POINTER_GAP };
    let (left, right) = if pointer.x <= window.x / 2.0 {
        (Some((pointer.x + POINTER_GAP).max(EDGE)), None)
    } else {
        (None, Some((window.x - pointer.x + POINTER_GAP).max(EDGE)))
    };
    let above = if touch {
        pointer.y > FINGER_GAP + 120.0
    } else {
        pointer.y > window.y / 2.0
    };
    let (top, bottom) = if above {
        (None, Some((window.y - pointer.y + gap).max(EDGE)))
    } else {
        (Some((pointer.y + gap).max(EDGE)), None)
    };
    Anchor {
        left,
        right,
        top,
        bottom,
        centred: false,
    }
}

/// Docked (phones): above an open sheet (centred); else portrait centred above the hint
/// chip (which sits above the undo + END TURN row and the tray), landscape above the
/// tray at its left edge (the landscape hint is at the top).
pub fn docked(layout: Layout, sheet: Option<f32>, safe: SafeArea) -> Anchor {
    let centred = |bottom: f32| Anchor {
        left: Some(0.0),
        right: Some(0.0),
        bottom: Some(bottom),
        centred: true,
        ..default()
    };
    if let Some(h) = sheet {
        return centred(h + DOCK_GAP);
    }
    let s = status::metrics_in(layout, safe);
    let t = tray::tray_metrics_in(layout, safe);
    match (layout, s.hint_at) {
        (Layout::PhonePortrait, HintAt::Bottom(y)) => centred(y + s.hint_h + DOCK_GAP),
        _ => Anchor {
            left: Some(t.left),
            bottom: Some(t.bottom + t.bar.unwrap_or(t.button_h) + DOCK_GAP),
            ..default()
        },
    }
}

// ------------------------------------------------------------------ components

/// The positioned wrapper (top level, despawned on rebuild).
#[derive(Component)]
pub struct InfoAnchor;

/// The glass chip itself.
#[derive(Component)]
pub struct HexInfoPanel;

#[derive(Component)]
pub struct InfoDot;

/// Rows that show only for some hexes.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum InfoRow {
    Funds,
    Cover,
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum InfoLabel {
    Owner,
    Defense,
    Funds,
    Cover,
}

// ------------------------------------------------------------------ builder + systems

/// Above the HUD and the sheet (5), under the menu panel (10) and the game-over overlay.
pub const Z: i32 = 6;
/// Saira 600 caps labels (asset-spec: 12–13, +0.1–0.24em).
const TRACK: f32 = 0.16;

pub fn spawn_info(commands: &mut Commands, ctx: &Ctx, root: Entity) {
    let caps = |size: f32, color: Color| label(ctx, Face::SairaSemibold, size, TRACK, color, "");
    let anchor = commands
        .spawn((
            InfoAnchor,
            container(Node {
                display: Display::None,
                position_type: PositionType::Absolute,
                ..default()
            }),
            GlobalZIndex(Z),
        ))
        .id();
    let panel = commands
        .spawn((
            HexInfoPanel,
            Node {
                flex_direction: FlexDirection::Column,
                row_gap: px(8),
                padding: UiRect::axes(px(14), px(10)),
                border: UiRect::all(px(1)),
                border_radius: BorderRadius::all(px(theme::R_CHIP)),
                ..default()
            },
            // The dark phone fill everywhere (as the menu panel): without backdrop blur
            // the 4.5 % desktop glass leaves the tiles legible through the text.
            theme::glass(Layout::PhonePortrait),
            Pickable::IGNORE,
        ))
        .with_children(|c| {
            c.spawn(container(Node {
                align_items: AlignItems::Center,
                column_gap: px(8),
                ..default()
            }))
            .with_children(|c| {
                c.spawn((
                    InfoDot,
                    Node {
                        width: px(8),
                        height: px(8),
                        border: UiRect::all(px(1)),
                        border_radius: BorderRadius::MAX,
                        ..default()
                    },
                    BackgroundColor(ACCENT),
                    // Neutral #323D50 nearly vanishes on the dark fill without it.
                    BorderColor::all(theme::css_white(0.3)),
                    Pickable::IGNORE,
                ));
                c.spawn((InfoLabel::Owner, caps(theme::LABEL, TEXT)));
                c.spawn((
                    InfoLabel::Defense,
                    caps(theme::LABEL, TEXT_NUMBER),
                    Node {
                        margin: UiRect::left(px(8)),
                        ..default()
                    },
                ));
            });
            c.spawn((
                InfoRow::Funds,
                container(Node {
                    align_items: AlignItems::Center,
                    column_gap: px(6),
                    ..default()
                }),
            ))
            .with_children(|c| {
                // Neutral colours: the funds may be a rival's (the accent is the player's).
                c.spawn(icon(ctx, "funds", 14.0, TEXT_ICON));
                c.spawn((InfoLabel::Funds, caps(13.0, TEXT_NUMBER)));
            });
            c.spawn((
                InfoRow::Cover,
                InfoLabel::Cover,
                caps(theme::LABEL, TEXT_MUTED),
            ));
        })
        .id();
    commands.entity(anchor).add_child(panel);
    commands.entity(root).add_child(anchor);
}

/// (Re)builds the panel on the first frame and whenever the layout changes.
pub fn build_info(
    mut commands: Commands,
    layout: Res<CurrentLayout>,
    fonts: Res<theme::Fonts>,
    assets: Res<AssetServer>,
    hud: Res<HudSnapshot>,
    root: Single<Entity, With<HudRoot>>,
    old: Query<Entity, With<InfoAnchor>>,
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
    spawn_info(&mut commands, &ctx, *root);
}

/// Mirrors `hex_info` into the panel and places it: text, rows, dot colour, position.
/// Hidden while the game is over (the overlay owns the screen).
#[allow(clippy::too_many_arguments)]
pub fn sync_info(
    hud: Res<HudSnapshot>,
    layout: Res<CurrentLayout>,
    window: Single<&Window, With<PrimaryWindow>>,
    touches: Res<Touches>,
    mut anchors: Query<&mut Node, (With<InfoAnchor>, Without<InfoRow>)>,
    mut rows: Query<(&mut Node, &InfoRow), Without<InfoAnchor>>,
    mut texts: Query<(&mut Text, &InfoLabel)>,
    mut dots: Query<&mut BackgroundColor, With<InfoDot>>,
) {
    let over = matches!(hud.status, Some(GameStatus::Won | GameStatus::Lost));
    let info = hud.hex_info.filter(|_| !over);
    let text = info.map(|(_, i)| info_text(&i, hud.human));
    let place = match layout.0 {
        Layout::Desktop => window
            .cursor_position()
            .map(|p| (p, false))
            .or_else(|| touches.iter().next().map(|t| (t.position(), true)))
            .map(|(p, touch)| near_pointer(p, Vec2::new(window.width(), window.height()), touch)),
        phone => Some(docked(phone, hud.sheet, hud.safe_area)),
    };
    for mut node in &mut anchors {
        set_shown(&mut node, text.is_some());
        // Keep the last place while no pointer is known.
        if let (Some(a), true) = (place, text.is_some()) {
            // Compare through `Deref` first: writing through `Mut` marks the node
            // changed, and an unchanged node must not re-run UI layout every frame.
            let val = |v: Option<f32>| v.map_or(Val::Auto, Val::Px);
            if node.left != val(a.left) {
                node.left = val(a.left);
            }
            if node.right != val(a.right) {
                node.right = val(a.right);
            }
            if node.top != val(a.top) {
                node.top = val(a.top);
            }
            if node.bottom != val(a.bottom) {
                node.bottom = val(a.bottom);
            }
            let justify = if a.centred {
                JustifyContent::Center
            } else {
                JustifyContent::Start
            };
            if node.justify_content != justify {
                node.justify_content = justify;
            }
        }
    }
    let Some(text) = text else {
        return;
    };
    for (mut node, row) in &mut rows {
        let shown = match row {
            InfoRow::Funds => text.funds.is_some(),
            InfoRow::Cover => text.cover.is_some(),
        };
        set_shown(&mut node, shown);
    }
    for (mut t, which) in &mut texts {
        let want = match which {
            InfoLabel::Owner => text.owner,
            InfoLabel::Defense => &text.defense,
            InfoLabel::Funds => text.funds.as_deref().unwrap_or_default(),
            InfoLabel::Cover => text.cover.as_deref().unwrap_or_default(),
        };
        if t.0 != want {
            t.0 = want.to_string();
        }
    }
    let colour = info.map_or(ACCENT, |(_, i)| fraction_color(i.owner));
    for mut bg in &mut dots {
        if bg.0 != colour {
            bg.0 = colour;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(owner: u8, defense: u8, money: Option<i32>, cover: Option<Object>) -> HexInfo {
        HexInfo {
            owner,
            defense,
            province_money: money,
            covered_by: cover,
        }
    }

    #[test]
    fn panel_text_names_owner_defence_funds_and_cover() {
        let rival = info_text(&info(1, 2, Some(12), Some(Object::Tower)), 0);
        assert_eq!(
            rival,
            InfoText {
                owner: "RIVAL",
                defense: "DEF 2".into(),
                funds: Some("12".into()),
                cover: Some("COVERED BY TOWER".into()),
            }
        );
        let own = info_text(&info(0, 1, Some(-3), Some(Object::Town)), 0);
        assert_eq!(own.owner, "YOU");
        assert_eq!(own.funds.as_deref(), Some("\u{2212}3"));
        assert_eq!(own.cover.as_deref(), Some("COVERED BY TOWN"));
        let fort = info_text(&info(2, 3, None, Some(Object::StrongTower)), 0);
        assert_eq!(fort.cover.as_deref(), Some("COVERED BY FORTRESS"));
        let neutral = info_text(&info(7, 0, None, None), 0);
        assert_eq!(
            (
                neutral.owner,
                neutral.defense.as_str(),
                neutral.funds,
                neutral.cover
            ),
            ("NEUTRAL", "DEF 0", None, None)
        );
        // YOU follows the human's fraction, not fraction 0.
        assert_eq!(info_text(&info(0, 0, None, None), 3).owner, "RIVAL");
        assert_eq!(info_text(&info(3, 0, None, None), 3).owner, "YOU");
    }

    #[test]
    fn panel_follows_the_pointer_and_stays_on_screen() {
        let w = Vec2::new(1440.0, 900.0);
        // Top-left quarter: below and right of the pointer.
        let a = near_pointer(Vec2::new(300.0, 200.0), w, false);
        assert_eq!(
            (a.left, a.right, a.top, a.bottom),
            (Some(316.0), None, Some(216.0), None)
        );
        // Bottom-right quarter: above and left, measured from the far edges.
        let a = near_pointer(Vec2::new(1400.0, 880.0), w, false);
        assert_eq!(
            (a.left, a.right, a.top, a.bottom),
            (None, Some(56.0), None, Some(36.0))
        );
        // Every pointer in the window: the panel opens into the larger half, at least
        // EDGE inside, so a panel under half the window fits.
        for x in [0.0, 1.0, 719.0, 720.0, 721.0, 1439.0, 1440.0] {
            for y in [0.0, 1.0, 449.0, 451.0, 899.0, 900.0] {
                for touch in [false, true] {
                    let a = near_pointer(Vec2::new(x, y), w, touch);
                    let room_x = a.left.map_or_else(|| w.x - a.right.unwrap(), |l| w.x - l);
                    let room_y = a.top.map_or_else(|| w.y - a.bottom.unwrap(), |t| w.y - t);
                    assert!(room_x >= w.x / 2.0 - POINTER_GAP, "{x},{y}: {a:?}");
                    let min_y = if touch {
                        120.0
                    } else {
                        w.y / 2.0 - POINTER_GAP
                    };
                    assert!(room_y >= min_y, "{x},{y}: {a:?}");
                    for v in [a.left, a.right, a.top, a.bottom].into_iter().flatten() {
                        assert!(v >= EDGE);
                    }
                    assert!(a.left.is_some() != a.right.is_some());
                    assert!(a.top.is_some() != a.bottom.is_some());
                }
            }
        }
        // A finger: above the touch, clear of it.
        let a = near_pointer(Vec2::new(300.0, 600.0), w, true);
        assert_eq!(a.bottom, Some(900.0 - 600.0 + FINGER_GAP));
        // …unless the touch is near the top.
        assert_eq!(
            near_pointer(Vec2::new(300.0, 100.0), w, true).top,
            Some(148.0)
        );
    }

    #[test]
    fn phones_dock_the_panel_above_the_tray() {
        // Portrait: centred, 12 px above the hint chip (which is above the undo row
        // and the 72 px tray).
        let none = [0.0; 4];
        let p = docked(Layout::PhonePortrait, None, none);
        let s = status::metrics(Layout::PhonePortrait);
        let HintAt::Bottom(hint) = s.hint_at else {
            panic!("portrait hint at the bottom")
        };
        assert!(p.centred);
        assert_eq!(p.bottom, Some(hint + s.hint_h + DOCK_GAP));
        assert!(p.bottom.unwrap() > 16.0 + 72.0 + 12.0 + 56.0);
        // Landscape: at the tray's left edge, 12 px above its 60 px bar.
        let l = docked(Layout::PhoneLandscape, None, none);
        assert_eq!(
            (l.left, l.bottom, l.centred),
            (Some(56.0), Some(92.0), false)
        );
        // An open sheet: centred above it.
        let s = docked(Layout::PhonePortrait, Some(369.0), none);
        assert_eq!((s.bottom, s.centred), (Some(381.0), true));
        // A home indicator lifts the docked panel with the row and tray under it.
        let i = docked(Layout::PhonePortrait, None, [47.0, 0.0, 34.0, 0.0]);
        assert_eq!(i.bottom, Some(p.bottom.unwrap() + 34.0));
    }
}
