//! Pure board queries the Java AI brains are built from (`ArtificialIntelligence`,
//! `AiExpertGenericRules`, `AiBalancerGenericRules`, `Hex`, `Province`, `FieldManager`).
//! Everything reads a `State` or `Field`; results come in sorted-coordinate order
//! (province hex lists are sorted) unless a function says otherwise.

use std::collections::{BTreeMap, VecDeque};

use antiyoy_core::combat::defense_number;
use antiyoy_core::economy::{count_farms, current_farm_cost, province_profit};
use antiyoy_core::rules::{
    FARM_COST_INCREMENT, MAX_FRACTIONS, NEUTRAL_FRACTION, PRICE_FARM, PRICE_STRONG_TOWER,
    PRICE_TOWER, unit_tax,
};
use antiyoy_core::{Command, Coord, Dir, Field, Hex, MoveKind, Object, State, check, legal_moves};

// ---- provinces and units

/// Indices of the provinces of `fraction`, ascending.
pub fn provinces_of(state: &State, fraction: u8) -> Vec<usize> {
    (0..state.provinces.len())
        .filter(|&i| state.provinces[i].fraction == fraction)
        .collect()
}

/// Java `Province.getCapital`: the town hex, else the first hex.
pub fn capital_or_first(state: &State, pi: usize) -> Coord {
    let p = &state.provinces[pi];
    p.capital(&state.field).unwrap_or(p.hexes[0])
}

/// Hexes holding a ready unit of `fraction`, province by province, each in hex order.
pub fn ready_units(state: &State, fraction: u8) -> Vec<Coord> {
    let mut out = Vec::new();
    for pi in provinces_of(state, fraction) {
        for &c in &state.provinces[pi].hexes {
            if state.field.hex(c).unit.is_some_and(|u| u.ready) {
                out.push(c);
            }
        }
    }
    out
}

/// Java `detectMoveZone` minus friendly units and buildings: the targets of
/// `legal_moves` of kind `Move` and `Attack`, sorted.
pub fn unit_moves(state: &State, from: Coord) -> Vec<Coord> {
    let mut v: Vec<Coord> = legal_moves(state, from)
        .into_iter()
        .filter(|&(_, k)| k != MoveKind::Merge)
        .map(|(c, _)| c)
        .collect();
    v.sort();
    v
}

/// Targets of `legal_moves` of kind `Merge`, sorted.
pub fn unit_merges(state: &State, from: Coord) -> Vec<Coord> {
    let mut v: Vec<Coord> = legal_moves(state, from)
        .into_iter()
        .filter(|&(_, k)| k == MoveKind::Merge)
        .map(|(c, _)| c)
        .collect();
    v.sort();
    v
}

/// Java `findAttackableHexes` (unsorted variant): hexes of `moves` not of `fraction`.
pub fn attackable(state: &State, moves: &[Coord], fraction: u8) -> Vec<Coord> {
    moves
        .iter()
        .copied()
        .filter(|&c| state.field.hex(c).fraction != fraction)
        .collect()
}

fn purchase_targets(state: &State, pi: usize, strength: u8, include_neutral: bool) -> Vec<Coord> {
    let p = &state.provinces[pi];
    let from = capital_or_first(state, pi);
    let mut cands: Vec<Coord> = Vec::new();
    for &c in &p.hexes {
        for n in state.field.adjacent(c) {
            if n.active
                && n.fraction != p.fraction
                && (include_neutral || n.fraction != NEUTRAL_FRACTION)
            {
                cands.push(n.coord);
            }
        }
    }
    cands.sort();
    cands.dedup();
    cands.retain(|&at| check(state, Command::BuyUnitAttack { from, at, strength }).is_ok());
    cands
}

/// Hexes a unit bought with `strength` could capture next to province `pi`, enemy
/// (non-neutral) hexes only. Legality, including the price, comes from `check`.
pub fn purchase_attack_targets(state: &State, pi: usize, strength: u8) -> Vec<Coord> {
    purchase_targets(state, pi, strength, false)
}

/// Like [`purchase_attack_targets`] but neutral hexes count too (Java's move zone
/// from the capital includes them).
pub fn purchase_attack_targets_incl_neutral(state: &State, pi: usize, strength: u8) -> Vec<Coord> {
    purchase_targets(state, pi, strength, true)
}

// ---- single-hex predicates

/// Java `nothingBlocksWayForUnit`: no unit, no building.
pub fn free_for_unit(hex: &Hex) -> bool {
    hex.unit.is_none() && !hex.object.is_building()
}

/// Java `Hex.isFree`: no object, no unit (does not look at `active`).
pub fn is_free(hex: &Hex) -> bool {
    hex.object == Object::None && hex.unit.is_none()
}

/// A hex belongs to a province iff it is owned land with a land neighbour of the same
/// fraction (provinces are connected groups of 2+ hexes), which is what core keeps.
fn in_province(field: &Field, c: Coord) -> bool {
    let Some(h) = field.land(c) else {
        return false;
    };
    h.fraction != NEUTRAL_FRACTION
        && field
            .adjacent(c)
            .any(|n| n.active && n.fraction == h.fraction)
}

fn perimeter_with(field: &Field, c: Coord, in_prov: impl Fn(Coord) -> bool) -> bool {
    let f = field.hex(c).fraction;
    field
        .adjacent(c)
        .any(|n| n.active && n.fraction != f && in_prov(n.coord))
}

/// Java `isInPerimeter`: an adjacent active hex of another fraction that is in a province.
pub fn in_perimeter(state: &State, c: Coord) -> bool {
    perimeter_with(&state.field, c, |n| state.province_index_at(n).is_some())
}

/// Java `isDefendedByTower`: an adjacent same-fraction land hex holds a tower.
pub fn defended_by_tower(field: &Field, c: Coord) -> bool {
    let f = field.hex(c).fraction;
    field
        .adjacent(c)
        .any(|n| n.active && n.fraction == f && n.object.is_tower())
}

/// Java `howManyEnemyHexesNear`: adjacent active hexes of a different fraction
/// (neutral land counts).
pub fn enemy_hexes_near(field: &Field, c: Coord) -> usize {
    let f = field.hex(c).fraction;
    field
        .adjacent(c)
        .filter(|n| n.active && n.fraction != f)
        .count()
}

/// Java `numberOfFriendlyHexesNearby`: adjacent active non-neutral same-fraction hexes.
pub fn friendly_hexes_near(field: &Field, c: Coord) -> usize {
    let f = field.hex(c).fraction;
    field
        .adjacent(c)
        .filter(|n| n.active && n.fraction != NEUTRAL_FRACTION && n.fraction == f)
        .count()
}

/// Java `hasThisSupportiveObjectNearby`: the hex itself or an adjacent same-fraction
/// land hex holds `object`.
pub fn has_supportive_object_nearby(field: &Field, c: Coord, object: Object) -> bool {
    let h = field.hex(c);
    h.object == object
        || field
            .adjacent(c)
            .any(|n| n.active && n.fraction == h.fraction && n.object == object)
}

/// Java `getPredictedDefenseGainByNewTower`.
pub fn predicted_defense_gain_by_new_tower(field: &Field, c: Coord) -> i32 {
    let h = field.hex(c);
    let mut gain = 0;
    if h.active && !defended_by_tower(field, c) {
        gain += 1;
    }
    for n in field.adjacent(c) {
        if n.active && n.fraction == h.fraction && !defended_by_tower(field, n.coord) {
            gain += 1;
        }
        if n.object.is_tower() {
            gain -= 1;
        }
    }
    gain
}

// ---- nearby provinces

fn push_nearby(state: &State, out: &mut Vec<usize>, src_fraction: u8, adj: Option<&Hex>) {
    let Some(h) = adj else { return };
    if !h.active || h.fraction == NEUTRAL_FRACTION || h.fraction == src_fraction {
        return;
    }
    if let Some(pi) = state.province_index_at(h.coord)
        && !out.contains(&pi)
    {
        out.push(pi);
    }
}

/// Java `updateNearbyProvinces(Province)`: rival provinces touching province `pi`,
/// deduplicated, in discovery order.
pub fn nearby_provinces_of_province(state: &State, pi: usize) -> Vec<usize> {
    let p = &state.provinces[pi];
    let mut out = Vec::new();
    for &c in &p.hexes {
        for d in Dir::ALL {
            push_nearby(state, &mut out, p.fraction, state.field.neighbour(c, d));
        }
    }
    out
}

/// Java `updateNearbyProvinces(Hex)`: for each direction i the adjacent hex (which
/// must be land), its neighbour in direction i and in direction i+1.
pub fn nearby_provinces_of_hex(state: &State, c: Coord) -> Vec<usize> {
    let field = &state.field;
    let f = field.hex(c).fraction;
    let mut out = Vec::new();
    for (i, d) in Dir::ALL.into_iter().enumerate() {
        let Some(a1) = field.neighbour(c, d).filter(|h| h.active) else {
            continue;
        };
        let a2 = field.neighbour(a1.coord, d);
        let a3 = field.neighbour(a1.coord, Dir::ALL[(i + 1) % 6]);
        push_nearby(state, &mut out, f, Some(a1));
        push_nearby(state, &mut out, f, a2);
        push_nearby(state, &mut out, f, a3);
    }
    out
}

// ---- economy

/// Java `getArmyStrength`: sum of unit strengths in the province.
pub fn army_strength(state: &State, pi: usize) -> i32 {
    state.provinces[pi]
        .hexes
        .iter()
        .filter_map(|&c| state.field.hex(c).unit)
        .map(|u| u.strength as i32)
        .sum()
}

/// Java `howManyUnitsInProvince`.
pub fn units_in_province(state: &State, pi: usize) -> usize {
    state.provinces[pi]
        .hexes
        .iter()
        .filter(|&&c| state.field.hex(c).unit.is_some())
        .count()
}

pub fn profit(state: &State, pi: usize) -> i32 {
    province_profit(&state.field, &state.provinces[pi])
}

/// Java `getExtraFarmCost`.
pub fn extra_farm_cost(state: &State, pi: usize) -> i32 {
    FARM_COST_INCREMENT * count_farms(&state.field, &state.provinces[pi]) as i32
}

/// Java `getCurrentFarmPrice`.
pub fn current_farm_price(state: &State, pi: usize) -> i32 {
    current_farm_cost(&state.field, &state.provinces[pi])
}

/// Java `canAiAffordUnit(strength, turnsToSurvive)` (Java default turns = strength + 1).
pub fn can_ai_afford_unit(state: &State, pi: usize, strength: u8, turns_to_survive: i32) -> bool {
    let income = profit(state, pi) - unit_tax(strength);
    state.provinces[pi].money + turns_to_survive * income >= 0
}

pub fn has_money_for_tower(state: &State, pi: usize) -> bool {
    state.provinces[pi].money >= PRICE_TOWER
}

pub fn has_money_for_strong_tower(state: &State, pi: usize) -> bool {
    state.provinces[pi].money >= PRICE_STRONG_TOWER
}

/// Java `hasMoneyForFarm`: money covers the current farm price (`PRICE_FARM` + extras).
pub fn has_money_for_farm(state: &State, pi: usize) -> bool {
    debug_assert_eq!(
        current_farm_price(state, pi),
        PRICE_FARM + extra_farm_cost(state, pi)
    );
    state.provinces[pi].money >= current_farm_price(state, pi)
}

/// Java `isHexGoodForFarm`: free, and a town or farm is at or next to it.
pub fn is_hex_good_for_farm(state: &State, c: Coord) -> bool {
    let f = &state.field;
    is_free(f.hex(c))
        && (has_supportive_object_nearby(f, c, Object::Town)
            || has_supportive_object_nearby(f, c, Object::Farm))
}

pub fn good_farm_hexes(state: &State, pi: usize) -> Vec<Coord> {
    state.provinces[pi]
        .hexes
        .iter()
        .copied()
        .filter(|&c| is_hex_good_for_farm(state, c))
        .collect()
}

// ---- attack choice

/// Java `getAttackAllure`: adjacent active hexes of `fraction`.
pub fn attack_allure(field: &Field, c: Coord, fraction: u8) -> i32 {
    field
        .adjacent(c)
        .filter(|n| n.active && n.fraction == fraction)
        .count() as i32
}

/// Balancer `getAttackAllure`: as [`attack_allure`], plus 5 per adjacent own town,
/// doubled when the target holds a farm (Java literal: a town neighbour counts 1 + 5).
pub fn attack_allure_balancer(field: &Field, c: Coord, fraction: u8) -> i32 {
    let mut n = attack_allure(field, c, fraction);
    n += 5 * field
        .adjacent(c)
        .filter(|h| h.active && h.fraction == fraction && h.object == Object::Town)
        .count() as i32;
    if field.hex(c).object == Object::Farm {
        n *= 2;
    }
    n
}

/// Java `findHexAttractiveToBaron`.
pub fn hex_attractive_to_baron(state: &State, attackable: &[Coord], strength: u8) -> Option<Coord> {
    let f = &state.field;
    for &c in attackable {
        let o = f.hex(c).object;
        if o == Object::Tower || (strength == 4 && o == Object::StrongTower) {
            return Some(c);
        }
    }
    attackable
        .iter()
        .copied()
        .find(|&c| defended_by_tower(f, c))
}

/// Java `findMostAttractiveHex`: the baron rule for strength 3 and 4, then the highest
/// `allure` (first wins ties).
pub fn most_attractive_hex(
    state: &State,
    attackable: &[Coord],
    fraction: u8,
    strength: u8,
    allure: fn(&Field, Coord, u8) -> i32,
) -> Option<Coord> {
    if (strength == 3 || strength == 4)
        && let Some(c) = hex_attractive_to_baron(state, attackable, strength)
    {
        return Some(c);
    }
    let mut best = None;
    let mut max = -1;
    for &c in attackable {
        let a = allure(&state.field, c, fraction);
        if a > max {
            max = a;
            best = Some(c);
        }
    }
    best
}

/// Java `getPlayerHexCount`: hexes inside provinces per fraction, neutral excluded.
pub fn player_hex_count(state: &State) -> [usize; MAX_FRACTIONS as usize] {
    let mut out = [0; MAX_FRACTIONS as usize];
    for p in &state.provinces {
        if p.fraction != NEUTRAL_FRACTION && (p.fraction as usize) < out.len() {
            out[p.fraction as usize] += p.hexes.len();
        }
    }
    out
}

/// Balancer `unitsNearby`, ported literally: adjacent own hexes holding both a unit and
/// a tower (a unit cannot stand on a tower, so this is effectively always zero).
pub fn units_nearby_balancer(field: &Field, c: Coord, fraction: u8) -> usize {
    field
        .adjacent(c)
        .filter(|n| n.active && n.fraction == fraction && n.unit.is_some() && n.object.is_tower())
        .count()
}

// ---- unit safety

/// Balancer `predictDefenseGainWithUnit(hex, unit)` for the unit standing on `unit_from`.
pub fn predict_defense_gain_with_unit(
    field: &Field,
    at: Coord,
    unit_from: Coord,
    strength: u8,
) -> i32 {
    let s = strength as i32;
    let mut gain = -(defense_number(field, at, None) as i32) + s;
    let f = field.hex(unit_from).fraction;
    for n in field.adjacent(unit_from) {
        if n.active && n.fraction == f {
            gain -= defense_number(field, n.coord, None) as i32;
            gain += s;
        }
    }
    gain
}

/// Expert `isHexDefendedBySomethingElse`: an adjacent same-fraction building, or
/// a unit other than the one on `unit_from`.
pub fn is_hex_defended_by_something_else_expert(
    field: &Field,
    hex: Coord,
    unit_from: Coord,
) -> bool {
    let f = field.hex(hex).fraction;
    field.adjacent(hex).any(|n| {
        n.active
            && n.fraction == f
            && (n.object.is_building() || (n.unit.is_some() && n.coord != unit_from))
    })
}

/// Balancer `isHexDefendedBySomethingElse`: false when the defence number without the
/// unit is 0, else whether the unit adds less than 2 to the defence number.
pub fn is_hex_defended_by_something_else_balancer(
    field: &Field,
    hex: Coord,
    unit_from: Coord,
) -> bool {
    let without = defense_number(field, hex, Some(unit_from)) as i32;
    if without == 0 {
        return false;
    }
    defense_number(field, hex, None) as i32 - without < 2
}

/// Java `unitCanMoveSafely`: at most 3 adjacent own perimeter hexes would be left
/// without other defence. Province membership is read off the field (see `in_province`).
pub fn unit_can_move_safely(
    field: &Field,
    unit_from: Coord,
    defended: fn(&Field, Coord, Coord) -> bool,
) -> bool {
    let f = field.hex(unit_from).fraction;
    let left = field
        .adjacent(unit_from)
        .filter(|n| {
            n.active
                && n.fraction == f
                && !defended(field, n.coord, unit_from)
                && perimeter_with(field, n.coord, |x| in_province(field, x))
        })
        .count();
    left <= 3
}

/// Java `MassMarchManager` for one unit: of the unit's own-hex moves onto empty or
/// tree hexes, the one with the smallest own-hex BFS distance to `target`
/// (first in sorted order wins ties). `None` if the unit's hex is not linked to `target`.
pub fn march_step(state: &State, from: Coord, target: Coord) -> Option<Coord> {
    let field = &state.field;
    let fraction = field.get(target)?.fraction;
    let mut dist: BTreeMap<Coord, u32> = BTreeMap::from([(target, 0)]);
    let mut queue = VecDeque::from([target]);
    while let Some(cur) = queue.pop_front() {
        let d = dist[&cur];
        for n in field.adjacent(cur) {
            if n.active && n.fraction == fraction && !dist.contains_key(&n.coord) {
                dist.insert(n.coord, d + 1);
                queue.push_back(n.coord);
            }
        }
    }
    dist.get(&from)?;
    let own = field.hex(from).fraction;
    let mut best: Option<(Coord, u32)> = None;
    for c in unit_moves(state, from) {
        let h = field.hex(c);
        if h.fraction != own || !(is_free(h) || h.contains_tree()) {
            continue;
        }
        let Some(&d) = dist.get(&c) else { continue };
        if best.is_none_or(|(_, b)| d < b) {
            best = Some((c, d));
        }
    }
    best.map(|(c, _)| c)
}

/// Province hexes next to a rival province hex (Java `isInPerimeter`), in hex order.
pub fn perimeter_hexes(state: &State, pi: usize) -> Vec<Coord> {
    state.provinces[pi]
        .hexes
        .iter()
        .copied()
        .filter(|&c| in_perimeter(state, c))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::heuristic::test_board::*;
    use antiyoy_core::rules::NEUTRAL_FRACTION;

    const CLUSTER: [(i32, i32); 7] = [(4, 4), (5, 4), (3, 4), (4, 5), (4, 3), (3, 5), (5, 3)];
    // centre (4,4); neighbours N (5,4) NE (4,5) SE (3,5) S (3,4) SW (4,3) NW (5,3)

    fn cluster() -> Board {
        Board::new(9, 9).own(0, &CLUSTER).obj((4, 4), Object::Town)
    }

    #[test]
    fn predicted_defense_gain_counts_undefended_hexes() {
        let s = cluster().state();
        assert_eq!(predicted_defense_gain_by_new_tower(&s.field, c(4, 4)), 7);
    }

    #[test]
    fn predicted_defense_gain_after_a_neighbouring_tower() {
        // Tower on N (5,4). Java formula by hand at the centre: the centre and the two
        // ring hexes next to the tower (NE, NW) are now defended and stop counting;
        // N itself and the three far ring hexes still count (1 + 3 = 4); -1 for the
        // adjacent tower: 0 + 4 - 1 = 3. (The brief's "7 - 1 - 6" is not what the
        // stated definition gives; see the report.)
        let s = cluster().obj((5, 4), Object::Tower).state();
        assert!(defended_by_tower(&s.field, c(4, 4)));
        assert!(defended_by_tower(&s.field, c(4, 5)));
        assert!(!defended_by_tower(&s.field, c(5, 4)));
        assert_eq!(predicted_defense_gain_by_new_tower(&s.field, c(4, 4)), 3);
    }

    #[test]
    fn in_perimeter_next_to_a_rival_province_not_next_to_neutral() {
        let s = Board::new(6, 6)
            .own(0, &[(1, 1), (1, 2)])
            .obj((1, 1), Object::Town)
            .own(1, &[(1, 3), (1, 4)])
            .obj((1, 3), Object::Town)
            .state();
        assert!(in_perimeter(&s, c(1, 2)));
        assert!(!in_perimeter(&s, c(1, 1)), "only neutral land beside (1,1)");
        assert_eq!(perimeter_hexes(&s, 0), vec![c(1, 2)]);
    }

    fn two_provinces(rival: &[(i32, i32)]) -> State {
        Board::new(10, 10)
            .own(0, &[(3, 3), (3, 2)])
            .obj((3, 3), Object::Town)
            .own(1, rival)
            .obj((rival[0].0, rival[0].1), Object::Town)
            .state()
    }

    #[test]
    fn nearby_provinces_of_hex_two_away_yes_three_away_no() {
        let near = two_provinces(&[(5, 3), (6, 3)]);
        let rival = near.province_index_at(c(5, 3)).unwrap();
        assert_eq!(nearby_provinces_of_hex(&near, c(3, 3)), vec![rival]);
        let far = two_provinces(&[(6, 3), (7, 3)]);
        assert!(nearby_provinces_of_hex(&far, c(3, 3)).is_empty());
    }

    #[test]
    fn nearby_provinces_of_province_touching_rival() {
        let s = two_provinces(&[(3, 4), (3, 5)]);
        let rival = s.province_index_at(c(3, 4)).unwrap();
        let mine = s.province_index_at(c(3, 3)).unwrap();
        assert_eq!(nearby_provinces_of_province(&s, mine), vec![rival]);
        assert_eq!(nearby_provinces_of_province(&s, rival), vec![mine]);
    }

    fn plain_province(money: i32) -> State {
        let mut s = Board::new(5, 5)
            .own(0, &[(1, 1), (1, 2)])
            .obj((1, 1), Object::Town)
            .state();
        s.provinces[0].money = money;
        s
    }

    #[test]
    fn can_ai_afford_unit_uses_profit_and_tax() {
        let s = plain_province(10);
        assert_eq!(profit(&s, 0), 2);
        // strength 1: tax 2, net 0 per turn -> affordable.
        assert!(can_ai_afford_unit(&s, 0, 1, 2));
        // strength 2: tax 6, net -4: 10 - 8 = 2 survives 2 turns, 10 - 12 < 0 does not survive 3
        // (Java default turns = strength + 1 = 3).
        assert!(can_ai_afford_unit(&s, 0, 2, 2));
        assert!(!can_ai_afford_unit(&s, 0, 2, 3));
    }

    #[test]
    fn money_thresholds_and_farm_price() {
        let mut s = plain_province(14);
        assert!(!has_money_for_tower(&s, 0));
        assert!(has_money_for_farm(&s, 0));
        s.field.hex_mut(c(1, 2)).object = Object::Farm;
        assert_eq!(extra_farm_cost(&s, 0), 2);
        assert_eq!(current_farm_price(&s, 0), 14);
        assert!(has_money_for_farm(&s, 0));
        s.provinces[0].money = 35;
        assert!(has_money_for_tower(&s, 0) && has_money_for_strong_tower(&s, 0));
    }

    #[test]
    fn purchase_attack_targets_on_the_attack_board() {
        let mut s = attack_board();
        set_money(&mut s, c(2, 2), 40);
        assert_eq!(purchase_attack_targets(&s, 0, 1), vec![c(2, 4)]);
        s.field.hex_mut(c(2, 5)).object = Object::Tower; // defends (2,4) with 2
        assert_eq!(purchase_attack_targets(&s, 0, 1), Vec::<Coord>::new());
        assert_eq!(purchase_attack_targets(&s, 0, 3), vec![c(2, 4)]);
        // neutral land next to the province only shows in the inclusive variant
        let all = purchase_attack_targets_incl_neutral(&s, 0, 1);
        assert!(all.contains(&c(3, 2)) && !all.contains(&c(2, 4)));
    }

    #[test]
    fn hex_attractive_to_baron_prefers_the_tower_hex() {
        let s = Board::new(8, 8)
            .own(0, &[(1, 1), (1, 2)])
            .obj((1, 1), Object::Town)
            .own(1, &[(5, 5), (5, 6), (6, 5), (6, 6)])
            .obj((5, 5), Object::Town)
            .obj((6, 6), Object::Tower)
            .state();
        // (5,6) is defended by the tower at (6,6); (6,6) is the tower hex itself.
        let list = [c(5, 6), c(6, 6)];
        assert_eq!(hex_attractive_to_baron(&s, &list, 3), Some(c(6, 6)));
        // no tower hex in the list: falls back to the first tower-defended hex
        assert_eq!(hex_attractive_to_baron(&s, &[c(5, 6)], 3), Some(c(5, 6)));
        // strong towers only attract a knight
        let s2 = Board::new(8, 8)
            .own(1, &[(5, 5), (5, 6)])
            .obj((5, 5), Object::Town)
            .obj((5, 6), Object::StrongTower)
            .own(0, &[(1, 1), (1, 2)])
            .obj((1, 1), Object::Town)
            .state();
        assert_eq!(
            hex_attractive_to_baron(&s2, &[c(5, 5), c(5, 6)], 4),
            Some(c(5, 6))
        );
        assert_eq!(
            hex_attractive_to_baron(&s2, &[c(5, 5), c(5, 6)], 3),
            Some(c(5, 5))
        );
    }

    #[test]
    fn most_attractive_hex_picks_more_own_neighbours() {
        let s = Board::new(6, 6)
            .own(0, &[(2, 1), (2, 2), (3, 1), (3, 2)])
            .obj((2, 1), Object::Town)
            .state();
        // (2,3) touches (2,2) and (3,2); (1,2) touches (2,2) only... compare two targets
        let a = c(1, 1); // adjacent own: (2,1) only (N) and (1,2)? (1,2) neutral
        let b = c(2, 3); // adjacent own: (2,2) SW, (3,2) NW
        assert!(attack_allure(&s.field, b, 0) > attack_allure(&s.field, a, 0));
        let pick = most_attractive_hex(&s, &[a, b], 0, 1, attack_allure);
        assert_eq!(pick, Some(b));
        let tie = most_attractive_hex(&s, &[b, b], 0, 1, attack_allure);
        assert_eq!(tie, Some(b));
        assert_eq!(most_attractive_hex(&s, &[], 0, 1, attack_allure), None);
    }

    #[test]
    fn balancer_allure_adds_town_bonus_and_doubles_on_farms() {
        let s = Board::new(6, 6)
            .own(0, &[(2, 1), (2, 2)])
            .obj((2, 1), Object::Town)
            .obj((2, 3), Object::Farm)
            .state();
        // (2,3): own neighbour (2,2) only: plain 1; no town beside it
        assert_eq!(attack_allure_balancer(&s.field, c(2, 3), 0), 2);
        // (3,1): own neighbours (2,1) town (+1 +5) and (2,2): 7
        assert_eq!(attack_allure_balancer(&s.field, c(3, 1), 0), 7);
    }

    #[test]
    fn march_step_moves_toward_the_target() {
        // strip (0..8, 2) owned by 0, town at (0,2), unit at (0,2) is on the town:
        // put the unit at (1,2) instead.
        let hexes: Vec<(i32, i32)> = (0..8).map(|i| (i, 2)).collect();
        let s = Board::new(10, 5)
            .own(0, &hexes)
            .obj((0, 2), Object::Town)
            .unit((1, 2), 1, true)
            .state();
        // target 5 hexes away: the unit goes its full 4 steps, ending 1 short
        assert_eq!(march_step(&s, c(1, 2), c(6, 2)), Some(c(5, 2)));
        // target four hexes away but occupied: one hex short of it
        let s2 = Board::new(10, 5)
            .own(0, &hexes)
            .obj((0, 2), Object::Town)
            .unit((1, 2), 1, true)
            .unit((5, 2), 1, false)
            .state();
        assert_eq!(march_step(&s2, c(1, 2), c(5, 2)), Some(c(4, 2)));
        // a target off the unit's own region is unreachable
        assert_eq!(march_step(&s, c(1, 2), c(9, 4)), None);
    }

    #[test]
    fn capital_or_first_falls_back_to_the_first_hex() {
        let mut s = Board::new(5, 5)
            .own(0, &[(1, 1), (1, 2)])
            .obj((1, 2), Object::Town)
            .state();
        assert_eq!(capital_or_first(&s, 0), c(1, 2));
        s.field.hex_mut(c(1, 2)).object = Object::None;
        assert_eq!(capital_or_first(&s, 0), c(1, 1));
    }

    #[test]
    fn ready_units_unit_moves_merges_and_attackable() {
        let s = Board::new(8, 8)
            .own(0, &[(2, 2), (2, 3), (2, 4)])
            .obj((2, 2), Object::Town)
            .unit((2, 3), 1, true)
            .unit((2, 4), 1, true)
            .state();
        assert_eq!(ready_units(&s, 0), vec![c(2, 3), c(2, 4)]);
        assert!(ready_units(&s, 1).is_empty());
        assert_eq!(unit_merges(&s, c(2, 3)), vec![c(2, 4)]);
        let moves = unit_moves(&s, c(2, 3));
        assert!(!moves.contains(&c(2, 4)), "merge excluded");
        assert!(!moves.contains(&c(2, 2)), "own building excluded");
        assert!(moves.contains(&c(3, 3)), "neutral land is an attack move");
        let att = attackable(&s, &moves, 0);
        assert!(att.contains(&c(3, 3)) && att.iter().all(|&x| s.field.hex(x).fraction != 0));
        assert_eq!(provinces_of(&s, 0), vec![0]);
    }

    #[test]
    fn predicates_and_counts() {
        let s = Board::new(6, 6)
            .own(0, &[(2, 2), (2, 3), (3, 2)])
            .obj((2, 2), Object::Town)
            .obj((3, 2), Object::Tower)
            .unit((2, 3), 2, true)
            .state();
        let f = &s.field;
        assert!(free_for_unit(f.hex(c(4, 4))));
        assert!(!free_for_unit(f.hex(c(2, 2))));
        assert!(!free_for_unit(f.hex(c(2, 3))));
        assert!(is_free(f.hex(c(4, 4))) && !is_free(f.hex(c(2, 3))));
        assert!(has_supportive_object_nearby(f, c(2, 3), Object::Town));
        assert!(!has_supportive_object_nearby(f, c(2, 3), Object::Farm));
        assert_eq!(friendly_hexes_near(f, c(2, 2)), 2);
        // (2,2): neighbours (3,2)N (2,3)NE own; (1,3)SE (1,2)S (2,1)SW (3,1)NW neutral
        assert_eq!(enemy_hexes_near(f, c(2, 2)), 4);
        assert_eq!(army_strength(&s, 0), 2);
        assert_eq!(units_in_province(&s, 0), 1);
        let n = player_hex_count(&s);
        assert_eq!(n[0], 3);
        assert_eq!(n[NEUTRAL_FRACTION as usize], 0);
        assert_eq!(units_nearby_balancer(f, c(2, 2), 0), 0);
    }

    #[test]
    fn farm_hexes_need_a_free_hex_beside_a_town_or_farm() {
        let s = Board::new(6, 6)
            .own(0, &[(2, 2), (2, 3), (2, 4), (2, 5)])
            .obj((2, 2), Object::Town)
            .state();
        // (2,3) touches the town; (2,4) does not; (2,2) holds the town
        assert_eq!(good_farm_hexes(&s, 0), vec![c(2, 3)]);
        assert!(!is_hex_good_for_farm(&s, c(2, 4)));
    }

    #[test]
    fn unit_safety_queries() {
        // unit (2,3) of strength 2 beside own (2,2) town; rival province at (2,5),(2,6)
        let s = Board::new(8, 8)
            .own(0, &[(2, 2), (2, 3), (2, 4)])
            .obj((2, 2), Object::Town)
            .unit((2, 3), 2, true)
            .own(1, &[(2, 5), (2, 6)])
            .obj((2, 6), Object::Town)
            .state();
        let f = &s.field;
        // expert: (2,4) is defended by something else only if a building/other unit is beside it
        assert!(!is_hex_defended_by_something_else_expert(
            f,
            c(2, 4),
            c(2, 3)
        ));
        assert!(
            is_hex_defended_by_something_else_expert(f, c(2, 3), c(2, 3)),
            "town beside (2,3)"
        );
        // balancer: the spearman adds 2 to (2,4)'s defence (0 -> 2): without him defence is 0 -> false
        assert!(!is_hex_defended_by_something_else_balancer(
            f,
            c(2, 4),
            c(2, 3)
        ));
        // (2,3): without the unit the town still gives 1; with it 2; gain 1 < 2 -> defended
        assert!(is_hex_defended_by_something_else_balancer(
            f,
            c(2, 3),
            c(2, 3)
        ));
        assert!(unit_can_move_safely(
            f,
            c(2, 3),
            is_hex_defended_by_something_else_expert
        ));
        // gain: unit strength 2 onto (2,4): -defense(2,4)=-2 (the unit defends it) + 2, then each
        // own neighbour of (2,3): (2,2) -2... literal Java sum
        let g = predict_defense_gain_with_unit(f, c(2, 4), c(2, 3), 2);
        let expect = -(defense_number(f, c(2, 4), None) as i32)
            + 2
            + [c(2, 2), c(2, 4)]
                .iter()
                .map(|&n| 2 - defense_number(f, n, None) as i32)
                .sum::<i32>();
        assert_eq!(g, expect);
    }
}
