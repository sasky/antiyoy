//! Board-side interaction logic behind the HUD seam: the build tray's items, costs
//! and target hexes, the context hint and hex info. Pure functions over core state,
//! no Bevy types, so the rules for what lights up are unit-tested here.

use antiyoy_core::buildings;
use antiyoy_core::combat::{building_defense, defense_number};
use antiyoy_core::rules::unit_price;
use antiyoy_core::{Command, Coord, Object, State, check};

/// One entry of the build tray (asset-spec §HUD).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TrayItem {
    Unit,
    Tower,
    Fortress,
    Farm,
    Tree,
}

impl TrayItem {
    pub const ALL: [TrayItem; 5] = [
        TrayItem::Unit,
        TrayItem::Tower,
        TrayItem::Fortress,
        TrayItem::Farm,
        TrayItem::Tree,
    ];

    #[allow(dead_code)] // read by the HUD tray (M4 Tasks 4–6)
    pub fn label(self) -> &'static str {
        match self {
            TrayItem::Unit => "UNIT",
            TrayItem::Tower => "TOWER",
            TrayItem::Fortress => "FORTRESS",
            TrayItem::Farm => "FARM",
            TrayItem::Tree => "TREE",
        }
    }

    /// Icon name (`hud::theme::icon`); the unit icon follows the picked strength.
    #[allow(dead_code)] // read by the HUD tray (M4 Tasks 4–6)
    pub fn icon(self, strength: u8) -> &'static str {
        match self {
            TrayItem::Unit => match strength {
                0 | 1 => "peasant",
                2 => "spearman",
                3 => "baron",
                _ => "knight",
            },
            TrayItem::Tower => "tower",
            TrayItem::Fortress => "fortress",
            TrayItem::Farm => "farm",
            TrayItem::Tree => "tree",
        }
    }

    /// The building a non-unit item places (the tree is priced as a pine; core picks
    /// pine or palm by the coast).
    fn object(self) -> Option<Object> {
        match self {
            TrayItem::Unit => None,
            TrayItem::Tower => Some(Object::Tower),
            TrayItem::Fortress => Some(Object::StrongTower),
            TrayItem::Farm => Some(Object::Farm),
            TrayItem::Tree => Some(Object::Pine),
        }
    }
}

/// A hex the current placement can go to; `attack` = a purchase onto an enemy or
/// neutral hex (`Command::BuyUnitAttack`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Target {
    pub at: Coord,
    pub attack: bool,
}

/// What `item` costs the province containing `province_hex` (farms escalate per
/// province, so a farm has no price outside one).
pub fn tray_cost(state: &State, province_hex: Coord, item: TrayItem, strength: u8) -> Option<i32> {
    match item.object() {
        None => Some(unit_price(strength)),
        Some(object) => buildings::price(state, province_hex, object),
    }
}

/// Every hex `item` can go to for the province containing `province_hex`, as core's
/// `check` judges it: own hexes of that province, and for a unit also the adjacent
/// enemy or neutral hexes it could take by purchase (MVP-10). Sorted by hex.
pub fn tray_targets(
    state: &State,
    province_hex: Coord,
    item: TrayItem,
    strength: u8,
) -> Vec<Target> {
    let Some(province) = state.province_at(province_hex) else {
        return Vec::new();
    };
    let ok =
        |target: Target| check(state, tray_command(item, strength, province_hex, target)).is_ok();
    let mut targets: Vec<Target> = province
        .hexes
        .iter()
        .map(|&at| Target { at, attack: false })
        .filter(|&t| ok(t))
        .collect();
    if item == TrayItem::Unit {
        let mut around: Vec<Coord> = province
            .hexes
            .iter()
            .flat_map(|&h| state.field.adjacent(h))
            .filter(|n| n.active && !province.contains(n.coord))
            .map(|n| n.coord)
            .collect();
        around.sort();
        around.dedup();
        targets.extend(
            around
                .into_iter()
                .map(|at| Target { at, attack: true })
                .filter(|&t| ok(t)),
        );
    }
    targets.sort_by_key(|t| t.at);
    targets
}

/// The command that places `item` on `target`, paid by the province containing
/// `province_hex`.
pub fn tray_command(item: TrayItem, strength: u8, province_hex: Coord, target: Target) -> Command {
    let at = target.at;
    match item {
        TrayItem::Unit if target.attack => Command::BuyUnitAttack {
            from: province_hex,
            at,
            strength,
        },
        TrayItem::Unit => Command::BuyUnit { at, strength },
        TrayItem::Tower => Command::BuildTower { at },
        TrayItem::Fortress => Command::BuildStrongTower { at },
        TrayItem::Farm => Command::BuildFarm { at },
        TrayItem::Tree => Command::PlantTree { at },
    }
}

/// Hex info for long-press / hover (asset-spec §Layouts & input): owner, defence,
/// province funds, tent cover.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HexInfo {
    pub owner: u8,
    /// Core's defence number (combat.allium): what an attacker must beat.
    pub defense: u8,
    /// Funds of the province the hex belongs to (none for neutral or lone hexes).
    pub province_money: Option<i32>,
    /// The building that sets the defence, on the hex or an adjacent hex of the same
    /// fraction; none when nothing defends it or a unit outranks every building.
    pub covered_by: Option<Object>,
}

/// `None` for water and off-map.
pub fn hex_info(state: &State, at: Coord) -> Option<HexInfo> {
    let hex = state.field.land(at)?;
    let defense = defense_number(&state.field, at, None);
    // Town, tower and strong tower defend with 1, 2 and 3, so the defence names at
    // most one kind of building.
    let covered_by = std::iter::once(hex)
        .chain(
            state
                .field
                .adjacent(at)
                .filter(|n| n.active && n.fraction == hex.fraction),
        )
        .map(|h| h.object)
        .find(|&o| defense > 0 && building_defense(o) == defense);
    Some(HexInfo {
        owner: hex.fraction,
        defense,
        province_money: state.province_at(at).map(|p| p.money),
        covered_by,
    })
}

/// The context hint chip's text. Placement outranks a selected unit: while placing,
/// the unit's moves are hidden.
pub fn hint_text(
    human_turn: bool,
    province: bool,
    unit: bool,
    placing: Option<TrayItem>,
    targets: usize,
) -> &'static str {
    if !human_turn {
        return "Rivals are moving";
    }
    if !province {
        return "Tap your land to select a province";
    }
    match placing {
        Some(_) if targets == 0 => "Nothing affordable there",
        Some(TrayItem::Unit) => "Tap a lit hex to recruit",
        Some(TrayItem::Tree) => "Tap a lit hex to plant",
        Some(_) => "Tap a lit hex to build",
        None if unit => "Tap a lit hex to move",
        None => "Pick from the tray, or tap a unit",
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use antiyoy_core::rules::NEUTRAL_FRACTION;
    use antiyoy_core::{Field, Unit, check, invariants, new_state};

    pub(crate) fn c(i1: i32, i2: i32) -> Coord {
        Coord::new(i1, i2)
    }

    /// Human province (2,2) town + (2,3) with 20; rival (2,4)…(2,6), town (2,6);
    /// everything else neutral land.
    pub(crate) fn board() -> State {
        let mut field = Field::filled(7, 7, true, NEUTRAL_FRACTION);
        for at in [c(2, 2), c(2, 3)] {
            field.hex_mut(at).fraction = 0;
        }
        for at in [c(2, 4), c(2, 5), c(2, 6)] {
            field.hex_mut(at).fraction = 1;
        }
        field.hex_mut(c(2, 2)).object = Object::Town;
        field.hex_mut(c(2, 6)).object = Object::Town;
        let mut s = new_state(field, 2, 1);
        invariants::check(&s).expect("test board is valid");
        set_money(&mut s, 20);
        s
    }

    pub(crate) fn set_money(s: &mut State, money: i32) {
        let i = s.province_index_at(c(2, 2)).expect("human province");
        s.provinces[i].money = money;
    }

    fn has(targets: &[Target], at: Coord, attack: bool) -> bool {
        targets.contains(&Target { at, attack })
    }

    fn lit(targets: &[Target], at: Coord) -> bool {
        targets.iter().any(|t| t.at == at)
    }

    #[test]
    fn tray_costs() {
        let s = board();
        assert_eq!(tray_cost(&s, c(2, 2), TrayItem::Tower, 1), Some(15));
        assert_eq!(tray_cost(&s, c(2, 2), TrayItem::Unit, 3), Some(30));
        assert_eq!(tray_cost(&s, c(2, 3), TrayItem::Fortress, 1), Some(35));
        assert_eq!(tray_cost(&s, c(2, 3), TrayItem::Farm, 1), Some(12));
        assert_eq!(tray_cost(&s, c(2, 3), TrayItem::Tree, 1), Some(10));
    }

    #[test]
    fn unit_targets_own_hexes_and_attackable_neighbours() {
        let mut s = board();
        s.field.hex_mut(c(2, 2)).unit = Some(Unit::new(4, false));
        let t = tray_targets(&s, c(2, 2), TrayItem::Unit, 1);
        assert!(has(&t, c(2, 3), false), "{t:?}");
        assert!(has(&t, c(2, 4), true), "{t:?}");
        assert!(!lit(&t, c(2, 2)), "a strength-4 unit stands there: {t:?}");
        // Sorted by hex, each hex once.
        assert!(t.windows(2).all(|w| w[0].at < w[1].at), "{t:?}");
        // Every target is a command core accepts.
        for &target in &t {
            let cmd = tray_command(TrayItem::Unit, 1, c(2, 2), target);
            assert_eq!(check(&s, cmd), Ok(()), "{cmd:?}");
        }
        // A province that cannot afford anything lights nothing.
        set_money(&mut s, 0);
        assert!(tray_targets(&s, c(2, 2), TrayItem::Unit, 1).is_empty());
        for item in TrayItem::ALL {
            assert!(tray_targets(&s, c(2, 3), item, 1).is_empty(), "{item:?}");
        }
    }

    #[test]
    fn tower_targets_skip_the_town() {
        let s = board();
        let t = tray_targets(&s, c(2, 2), TrayItem::Tower, 1);
        assert!(has(&t, c(2, 3), false), "{t:?}");
        assert!(!lit(&t, c(2, 2)), "{t:?}");
    }

    #[test]
    fn fortress_targets_include_own_towers() {
        // MVP-13 / R19: a strong tower may replace a tower.
        let mut s = board();
        s.field.hex_mut(c(2, 3)).object = Object::Tower;
        set_money(&mut s, 40);
        assert!(has(
            &tray_targets(&s, c(2, 2), TrayItem::Fortress, 1),
            c(2, 3),
            false
        ));
        assert!(!lit(
            &tray_targets(&s, c(2, 2), TrayItem::Tower, 1),
            c(2, 3)
        ));
    }

    #[test]
    fn tray_commands() {
        let (p, at) = (c(2, 2), c(2, 3));
        let own = Target { at, attack: false };
        assert_eq!(
            tray_command(TrayItem::Unit, 2, p, own),
            Command::BuyUnit { at, strength: 2 }
        );
        assert_eq!(
            tray_command(TrayItem::Unit, 3, p, Target { at, attack: true }),
            Command::BuyUnitAttack {
                from: p,
                at,
                strength: 3
            }
        );
        assert_eq!(
            tray_command(TrayItem::Tower, 1, p, own),
            Command::BuildTower { at }
        );
        assert_eq!(
            tray_command(TrayItem::Fortress, 1, p, own),
            Command::BuildStrongTower { at }
        );
        assert_eq!(
            tray_command(TrayItem::Farm, 1, p, own),
            Command::BuildFarm { at }
        );
        assert_eq!(
            tray_command(TrayItem::Tree, 1, p, own),
            Command::PlantTree { at }
        );
    }

    #[test]
    fn labels_and_icons() {
        let labels: Vec<_> = TrayItem::ALL.iter().map(|i| i.label()).collect();
        assert_eq!(labels, ["UNIT", "TOWER", "FORTRESS", "FARM", "TREE"]);
        let units: Vec<_> = (1..=4).map(|s| TrayItem::Unit.icon(s)).collect();
        assert_eq!(units, ["peasant", "spearman", "baron", "knight"]);
        assert_eq!(TrayItem::Fortress.icon(1), "fortress");
        assert_eq!(TrayItem::Tree.icon(4), "tree");
    }

    #[test]
    fn hints() {
        assert_eq!(hint_text(false, true, true, None, 0), "Rivals are moving");
        assert_eq!(
            hint_text(true, false, false, None, 0),
            "Tap your land to select a province"
        );
        assert_eq!(
            hint_text(true, true, true, None, 0),
            "Tap a lit hex to move"
        );
        assert_eq!(
            hint_text(true, true, false, Some(TrayItem::Unit), 0),
            "Nothing affordable there"
        );
        assert_eq!(
            hint_text(true, true, false, Some(TrayItem::Unit), 3),
            "Tap a lit hex to recruit"
        );
        assert_eq!(
            hint_text(true, true, false, Some(TrayItem::Tree), 3),
            "Tap a lit hex to plant"
        );
        assert_eq!(
            hint_text(true, true, false, Some(TrayItem::Farm), 3),
            "Tap a lit hex to build"
        );
        assert_eq!(
            hint_text(true, true, false, None, 0),
            "Pick from the tray, or tap a unit"
        );
        // Placement hides the selected unit's moves, so its hint wins over the unit's.
        assert_eq!(
            hint_text(true, true, true, Some(TrayItem::Tower), 2),
            "Tap a lit hex to build"
        );
    }

    #[test]
    fn hex_info_reports_owner_defence_funds_and_cover() {
        let mut s = board();
        let info = hex_info(&s, c(2, 4)).expect("land");
        assert_eq!(info.owner, 1);
        assert_eq!(info.defense, 0);
        assert_eq!(info.covered_by, None);
        assert!(info.province_money.is_some());
        s.field.hex_mut(c(2, 5)).object = Object::Tower;
        let info = hex_info(&s, c(2, 4)).expect("land");
        assert_eq!(info.defense, 2);
        assert_eq!(info.covered_by, Some(Object::Tower));
        // Own town hex: covered by the town itself; funds of the province.
        let town = hex_info(&s, c(2, 2)).expect("land");
        assert_eq!(
            (
                town.owner,
                town.defense,
                town.covered_by,
                town.province_money
            ),
            (0, 1, Some(Object::Town), Some(20))
        );
        // A stronger unit, not a building, sets the defence: no cover.
        s.field.hex_mut(c(2, 4)).unit = Some(Unit::new(3, true));
        let info = hex_info(&s, c(2, 4)).expect("land");
        assert_eq!((info.defense, info.covered_by), (3, None));
        // Neutral land: no province.
        assert_eq!(hex_info(&s, c(0, 0)).map(|i| i.province_money), Some(None));
        // Water and off-map.
        s.field.hex_mut(c(0, 0)).active = false;
        assert_eq!(hex_info(&s, c(0, 0)), None);
        assert_eq!(hex_info(&s, c(-3, 9)), None);
    }
}
