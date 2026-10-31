//! The Java `ArtificialIntelligence` + `ArtificialIntelligenceGeneric` bodies: the
//! default of every [`Brain`] method. Each function takes the brain as `b`, so the
//! calls inside dispatch to the brain's overrides (Java virtual calls), and an
//! override can call the Java `super` body here directly.
//!
//! Province indices go stale when a capture merges, splits or removes provinces, so
//! every function re-checks `pi` with [`own`] and loops that buy by attack re-find
//! their province through an anchor hex with [`own_at`]. Every `while` stops when
//! [`Cx::exec`] fails (it refuses once the 400-step cap is reached) and is also bounded
//! by [`LOOP_BOUND`].

use std::collections::BTreeSet;

use antiyoy_core::rules::unit_price;
use antiyoy_core::{Command, Coord, Object};

use super::query as q;
use super::{Brain, Cx, MAX_STEPS};

/// Java `ArtificialIntelligenceGeneric.MAX_EXTRA_FARM_COST`.
pub const MAX_EXTRA_FARM_COST: i32 = 80;
/// Java `needTowerOnHex`: the predicted defence gain that earns a tower.
pub const TOWER_GAIN: i32 = 5;
/// Java `moveAfkUnits`: units idle in provinces of more hexes than this move.
pub const AFK_PROVINCE_HEXES: usize = 20;
/// Local bound on every brain loop, on top of the step cap in [`Cx::exec`].
pub const LOOP_BOUND: usize = MAX_STEPS;

/// The plain Generic brain: Java `ArtificialIntelligenceGeneric` with no overrides.
pub struct Base;
impl Brain for Base {}

// ---- province bookkeeping

/// True while `pi` names one of the AI's provinces.
pub fn own(cx: &Cx, pi: usize) -> bool {
    cx.state
        .provinces
        .get(pi)
        .is_some_and(|p| p.fraction == cx.fraction)
}

/// The AI's province containing `c`, if any.
pub fn own_at(cx: &Cx, c: Coord) -> Option<usize> {
    cx.state.province_index_at(c).filter(|&i| own(cx, i))
}

/// A hex that stays inside province `pi` through captures (own hexes cannot be lost
/// on the AI's own turn): Java `getCapital`, the town or else the first hex.
pub fn anchor(cx: &Cx, pi: usize) -> Coord {
    q::capital_or_first(&cx.state, pi)
}

/// A snapshot of province `pi`'s hexes (callers mutate the state while walking it).
pub fn province_hexes(cx: &Cx, pi: usize) -> Vec<Coord> {
    cx.state.provinces[pi].hexes.clone()
}

/// The strength of the ready unit on `c`, if any.
pub fn ready_unit_at(cx: &Cx, c: Coord) -> Option<u8> {
    cx.state
        .field
        .hex(c)
        .unit
        .filter(|u| u.ready)
        .map(|u| u.strength)
}

/// Java `buildUnit`: execute a purchase and count it in `units_built`.
pub fn buy(cx: &mut Cx, cmd: Command) -> bool {
    let ok = cx.exec(cmd);
    if ok {
        cx.units_built += 1;
    }
    ok
}

// ---- turn

pub fn make_move<B: Brain + ?Sized>(b: &mut B, cx: &mut Cx) {
    b.move_units(cx);
    b.spend_money_and_merge_units(cx);
}

/// Java `moveUnits`, over the ready units snapshotted at the start (Java walks each
/// province's hexes in reverse; `ready_units` walks them in sorted order).
pub fn move_units<B: Brain + ?Sized>(b: &mut B, cx: &mut Cx) {
    for unit in q::ready_units(&cx.state, cx.fraction) {
        if ready_unit_at(cx, unit).is_none() {
            continue;
        }
        let moves = q::unit_moves(&cx.state, unit);
        if moves.is_empty() {
            continue;
        }
        let Some(pi) = own_at(cx, unit) else {
            continue;
        };
        b.decide_about_unit(cx, unit, &moves, pi);
    }
}

// ---- units

pub fn decide_about_unit<B: Brain + ?Sized>(
    b: &mut B,
    cx: &mut Cx,
    unit: Coord,
    moves: &[Coord],
    pi: usize,
) {
    let Some(strength) = ready_unit_at(cx, unit) else {
        return;
    };
    // Cleaning palms has the highest priority.
    if strength <= 2 && b.clean_some_palms(cx, unit, moves, pi) {
        return;
    }
    let attackable = b.find_attackable_hexes(cx, moves);
    if !attackable.is_empty() {
        if let Some(to) = b.most_attractive_hex(cx, &attackable, pi, strength) {
            cx.exec(Command::Move { from: unit, to });
        }
    } else if !b.clean_some_trees(cx, unit, moves, pi) && q::in_perimeter(&cx.state, unit) {
        b.push_unit_to_better_defense(cx, unit, pi);
    }
}

/// Move onto the first hex of `moves` of the unit's fraction holding a matching tree.
/// True once a target was found (Java returns true after `moveUnit`).
fn clean_first(cx: &mut Cx, unit: Coord, moves: &[Coord], tree: fn(Object) -> bool) -> bool {
    let f = cx.state.field.hex(unit).fraction;
    let Some(to) = moves.iter().copied().find(|&h| {
        let hex = cx.state.field.hex(h);
        tree(hex.object) && hex.fraction == f
    }) else {
        return false;
    };
    cx.exec(Command::Move { from: unit, to });
    true
}

pub fn clean_some_palms<B: Brain + ?Sized>(
    _b: &mut B,
    cx: &mut Cx,
    unit: Coord,
    moves: &[Coord],
    _pi: usize,
) -> bool {
    clean_first(cx, unit, moves, |o| o == Object::Palm)
}

pub fn clean_some_trees<B: Brain + ?Sized>(
    _b: &mut B,
    cx: &mut Cx,
    unit: Coord,
    moves: &[Coord],
    _pi: usize,
) -> bool {
    clean_first(cx, unit, moves, Object::is_tree)
}

pub fn push_unit_to_better_defense<B: Brain + ?Sized>(
    _b: &mut B,
    cx: &mut Cx,
    unit: Coord,
    _pi: usize,
) {
    let field = &cx.state.field;
    let f = field.hex(unit).fraction;
    let to = field
        .adjacent(unit)
        .find(|n| {
            n.active && n.fraction == f && q::is_free(n) && q::enemy_hexes_near(field, n.coord) == 0
        })
        .map(|n| n.coord);
    if let Some(to) = to {
        cx.exec(Command::Move { from: unit, to });
    }
}

// ---- spending

/// Java `spendMoneyAndMergeUnits`: `spend_money` then `merge_units` once for each of
/// the AI's provinces. Core's capture moves the capturing province to the end of
/// `state.provinces` (Java adds the hex in place), so an index loop would revisit it
/// and skip the next one (ruling R12). Instead one anchor hex per own province is
/// snapshotted at the start and each is visited through the province now holding
/// it; a province already processed this pass (it absorbed a later anchor's
/// province) is skipped.
pub fn spend_money_and_merge_units<B: Brain + ?Sized>(b: &mut B, cx: &mut Cx) {
    let anchors: Vec<Coord> = q::provinces_of(&cx.state, cx.fraction)
        .into_iter()
        .map(|pi| anchor(cx, pi))
        .collect();
    let mut done: BTreeSet<Coord> = BTreeSet::new();
    for a in anchors {
        if done.contains(&a) {
            continue;
        }
        let Some(pi) = own_at(cx, a) else { continue };
        b.spend_money(cx, pi);
        if let Some(pi) = own_at(cx, a) {
            b.merge_units(cx, pi);
        }
        if let Some(pi) = own_at(cx, a) {
            done.extend(cx.state.provinces[pi].hexes.iter().copied());
        }
    }
}

/// Java `ArtificialIntelligenceGeneric.spendMoney`: towers, farms, units.
pub fn spend_money<B: Brain + ?Sized>(b: &mut B, cx: &mut Cx, pi: usize) {
    if !own(cx, pi) {
        return;
    }
    let a = anchor(cx, pi);
    b.try_to_build_towers(cx, pi);
    let Some(pi) = own_at(cx, a) else { return };
    b.try_to_build_farms(cx, pi);
    let Some(pi) = own_at(cx, a) else { return };
    b.try_to_build_units(cx, pi);
}

/// Java `ArtificialIntelligence.spendMoney` (the non-Generic base Easy extends):
/// towers then units, no farms.
pub fn spend_money_without_farms<B: Brain + ?Sized>(b: &mut B, cx: &mut Cx, pi: usize) {
    if !own(cx, pi) {
        return;
    }
    let a = anchor(cx, pi);
    b.try_to_build_towers(cx, pi);
    let Some(pi) = own_at(cx, a) else { return };
    b.try_to_build_units(cx, pi);
}

pub fn try_to_build_towers<B: Brain + ?Sized>(b: &mut B, cx: &mut Cx, pi: usize) {
    for _ in 0..LOOP_BOUND {
        if !own(cx, pi) || !q::has_money_for_tower(&cx.state, pi) {
            return;
        }
        let Some(at) = b.find_hex_that_needs_tower(cx, pi) else {
            return;
        };
        if !cx.exec(Command::BuildTower { at }) {
            return;
        }
    }
}

pub fn find_hex_that_needs_tower<B: Brain + ?Sized>(
    b: &mut B,
    cx: &mut Cx,
    pi: usize,
) -> Option<Coord> {
    if !own(cx, pi) {
        return None;
    }
    province_hexes(cx, pi)
        .into_iter()
        .find(|&c| b.need_tower_on_hex(cx, c))
}

pub fn need_tower_on_hex<B: Brain + ?Sized>(_b: &mut B, cx: &mut Cx, c: Coord) -> bool {
    let field = &cx.state.field;
    let hex = field.hex(c);
    hex.active && q::is_free(hex) && q::predicted_defense_gain_by_new_tower(field, c) >= TOWER_GAIN
}

pub fn try_to_build_farms<B: Brain + ?Sized>(b: &mut B, cx: &mut Cx, pi: usize) {
    if !own(cx, pi) || q::extra_farm_cost(&cx.state, pi) > MAX_EXTRA_FARM_COST {
        return;
    }
    for _ in 0..LOOP_BOUND {
        if !own(cx, pi) || !q::has_money_for_farm(&cx.state, pi) {
            return;
        }
        if !b.is_ok_to_build_new_farm(cx, pi) {
            return;
        }
        let Some(at) = b.find_good_hex_for_farm(cx, pi) else {
            return;
        };
        if !cx.exec(Command::BuildFarm { at }) {
            return;
        }
    }
}

pub fn is_ok_to_build_new_farm<B: Brain + ?Sized>(b: &mut B, cx: &mut Cx, pi: usize) -> bool {
    if !own(cx, pi) {
        return false;
    }
    if cx.state.provinces[pi].money > 2 * q::current_farm_price(&cx.state, pi) {
        return true;
    }
    b.find_hex_that_needs_tower(cx, pi).is_none()
}

/// Java draws random province hexes until one is good: the same uniform choice over
/// the good hexes, drawn once.
pub fn find_good_hex_for_farm<B: Brain + ?Sized>(
    _b: &mut B,
    cx: &mut Cx,
    pi: usize,
) -> Option<Coord> {
    if !own(cx, pi) {
        return None;
    }
    let good = q::good_farm_hexes(&cx.state, pi);
    if good.is_empty() {
        return None;
    }
    Some(good[cx.rng.below(good.len())])
}

/// Java `ArtificialIntelligence.tryToBuildUnits`.
pub fn try_to_build_units<B: Brain + ?Sized>(b: &mut B, cx: &mut Cx, pi: usize) {
    if !own(cx, pi) {
        return;
    }
    let a = anchor(cx, pi);
    b.try_to_build_units_on_palms(cx, pi);
    let Some(mut pi) = own_at(cx, a) else { return };
    for strength in 1..=4u8 {
        if !q::can_ai_afford_unit(&cx.state, pi, strength, strength as i32 + 1) {
            break;
        }
        for _ in 0..LOOP_BOUND {
            if !b.can_province_build_unit(cx, pi, strength) {
                break;
            }
            if !b.try_to_attack_with_strength(cx, pi, strength) {
                break;
            }
            // The capture may have joined provinces and shifted indices.
            let Some(i) = own_at(cx, a) else { return };
            pi = i;
        }
    }
    kick_start(b, cx, pi);
}

/// The end of Java `tryToBuildUnits` ("this is to kick start province"): a province
/// with the money for a peasant and at most one unit buys one by attack.
pub fn kick_start<B: Brain + ?Sized>(b: &mut B, cx: &mut Cx, pi: usize) {
    if b.can_province_build_unit(cx, pi, 1) && q::units_in_province(&cx.state, pi) <= 1 {
        b.try_to_attack_with_strength(cx, pi, 1);
    }
}

/// Java `AiEasy.tryToBuildUnits` and the tail of `AiNormalGenericRules.tryToBuildUnits`:
/// peasants and up bought on free own hexes while the AI can afford their upkeep,
/// then the kick-start.
pub fn build_units_inside_then_kick_start<B: Brain + ?Sized>(b: &mut B, cx: &mut Cx, pi: usize) {
    if !own(cx, pi) {
        return;
    }
    for strength in 1..=4u8 {
        if !q::can_ai_afford_unit(&cx.state, pi, strength, strength as i32 + 1) {
            break;
        }
        for _ in 0..LOOP_BOUND {
            if !b.can_province_build_unit(cx, pi, strength) {
                break;
            }
            if !b.try_to_build_unit_inside_province(cx, pi, strength) {
                break;
            }
        }
    }
    kick_start(b, cx, pi);
}

/// Java `tryToBuildUnitsOnPalms`: a peasant on every own palm hex, repeated while a
/// peasant is affordable and the last pass bought one.
pub fn try_to_build_units_on_palms<B: Brain + ?Sized>(b: &mut B, cx: &mut Cx, pi: usize) {
    if !own(cx, pi) || !q::can_ai_afford_unit(&cx.state, pi, 1, 2) {
        return;
    }
    for _ in 0..LOOP_BOUND {
        if !b.can_province_build_unit(cx, pi, 1) {
            return;
        }
        let palms: Vec<Coord> = province_hexes(cx, pi)
            .into_iter()
            .filter(|&c| cx.state.field.hex(c).object == Object::Palm)
            .collect();
        let mut bought = false;
        for at in palms {
            bought |= buy(cx, Command::BuyUnit { at, strength: 1 });
        }
        if !bought {
            return;
        }
    }
}

pub fn can_province_build_unit<B: Brain + ?Sized>(
    _b: &mut B,
    cx: &mut Cx,
    pi: usize,
    strength: u8,
) -> bool {
    own(cx, pi) && cx.state.provinces[pi].money >= unit_price(strength)
}

/// True only if a unit was bought (Java returns true even when `buildUnit` failed;
/// here that would spin the caller's `while`).
pub fn try_to_attack_with_strength<B: Brain + ?Sized>(
    b: &mut B,
    cx: &mut Cx,
    pi: usize,
    strength: u8,
) -> bool {
    if !own(cx, pi) {
        return false;
    }
    // Java `findAttackableHexes(fraction, detectMoveZone(capital, strength))`: core
    // supplies the legal capture targets, the brain filters and orders them.
    let candidates = q::purchase_attack_targets(&cx.state, pi, strength);
    let targets = b.find_attackable_hexes(cx, &candidates);
    if targets.is_empty() {
        return false;
    }
    let Some(at) = b.most_attractive_hex(cx, &targets, pi, strength) else {
        return false;
    };
    let from = q::capital_or_first(&cx.state, pi);
    buy(cx, Command::BuyUnitAttack { from, at, strength })
}

/// True only if a unit was bought (see [`try_to_attack_with_strength`]).
pub fn try_to_build_unit_inside_province<B: Brain + ?Sized>(
    _b: &mut B,
    cx: &mut Cx,
    pi: usize,
    strength: u8,
) -> bool {
    if !own(cx, pi) {
        return false;
    }
    let Some(at) = province_hexes(cx, pi)
        .into_iter()
        .find(|&c| q::free_for_unit(cx.state.field.hex(c)))
    else {
        return false;
    };
    buy(cx, Command::BuyUnit { at, strength })
}

// ---- merging

pub fn merge_units<B: Brain + ?Sized>(b: &mut B, cx: &mut Cx, pi: usize) {
    if !own(cx, pi) {
        return;
    }
    for c in province_hexes(cx, pi) {
        if ready_unit_at(cx, c).is_some() {
            b.try_to_merge_with_someone(cx, c, pi);
        }
    }
}

pub fn try_to_merge_with_someone<B: Brain + ?Sized>(
    b: &mut B,
    cx: &mut Cx,
    unit: Coord,
    pi: usize,
) {
    for target in q::unit_merges(&cx.state, unit) {
        if b.merge_conditions(cx, pi, unit, target) {
            cx.exec(Command::Move {
                from: unit,
                to: target,
            });
            return;
        }
    }
}

/// Java `mergeConditions`. Same fraction, a different unit and the strength cap come
/// from `legal_moves` (the targets are its `Merge` moves).
pub fn merge_conditions<B: Brain + ?Sized>(
    _b: &mut B,
    cx: &mut Cx,
    pi: usize,
    unit: Coord,
    target: Coord,
) -> bool {
    if !own(cx, pi) {
        return false;
    }
    let (Some(a), Some(t)) = (
        cx.state.field.hex(unit).unit,
        cx.state.field.hex(target).unit,
    ) else {
        return false;
    };
    if !t.ready {
        return false;
    }
    let merged = a.strength + t.strength;
    q::can_ai_afford_unit(&cx.state, pi, merged, merged as i32 + 1)
}

// ---- idle units (Hard and up)

pub fn move_afk_units<B: Brain + ?Sized>(b: &mut B, cx: &mut Cx) {
    for unit in q::ready_units(&cx.state, cx.fraction) {
        if ready_unit_at(cx, unit).is_none() {
            continue;
        }
        let Some(pi) = own_at(cx, unit) else {
            continue;
        };
        if cx.state.provinces[pi].hexes.len() > AFK_PROVINCE_HEXES {
            b.move_afk_unit(cx, unit, pi);
        }
    }
}

pub fn move_afk_unit<B: Brain + ?Sized>(_b: &mut B, cx: &mut Cx, unit: Coord, _pi: usize) {
    let moves = q::unit_moves(&cx.state, unit);
    if moves.is_empty() {
        return;
    }
    let to = moves[cx.rng.below(moves.len())];
    cx.exec(Command::Move { from: unit, to });
}

// ---- attack choice

/// Java `findAttackableHexes`: the hexes of `candidates` not of the AI's fraction, in
/// the given order.
pub fn find_attackable_hexes<B: Brain + ?Sized>(
    _b: &mut B,
    cx: &mut Cx,
    candidates: &[Coord],
) -> Vec<Coord> {
    q::attackable(&cx.state, candidates, cx.fraction)
}

/// Java `getAttackAllure`: adjacent active hexes of the AI's fraction.
pub fn attack_allure<B: Brain + ?Sized>(_b: &mut B, cx: &mut Cx, c: Coord) -> i32 {
    q::attack_allure(&cx.state.field, c, cx.fraction)
}

/// Java `findMostAttractiveHex`: the baron rule for strength 3 and 4, then the highest
/// `attack_allure` through the brain (first wins ties), so an allure override reaches
/// both unit attacks and purchases.
pub fn most_attractive_hex<B: Brain + ?Sized>(
    b: &mut B,
    cx: &mut Cx,
    attackable: &[Coord],
    _pi: usize,
    strength: u8,
) -> Option<Coord> {
    if (strength == 3 || strength == 4)
        && let Some(c) = q::hex_attractive_to_baron(&cx.state, attackable, strength)
    {
        return Some(c);
    }
    let mut best = None;
    let mut max = -1;
    for &c in attackable {
        let a = b.attack_allure(cx, c);
        if a > max {
            max = a;
            best = Some(c);
        }
    }
    best
}

#[cfg(test)]
mod tests {
    //! Behaviour of the Java `ArtificialIntelligence` + `ArtificialIntelligenceGeneric`
    //! base (the plain Generic brain), turn by turn through `HeuristicAi`.
    use super::*;
    use crate::Ai;
    use crate::heuristic::test_board::*;
    use crate::heuristic::{Easy, Hard, HeuristicAi, Normal};
    use antiyoy_core::{Command, GameStatus, Object, apply, invariants, start};
    use antiyoy_levels::{bundled, load_level};

    /// Java `decideAboutUnit`: a unit with an attackable hex in its move zone attacks
    /// the most attractive one.
    #[test]
    fn lone_peasant_attacks_a_neutral_hex() {
        let mut s = flower().unit((3, 3), 1, true).state();
        set_money(&mut s, c(3, 3), 0);
        let t = turn(Base, &s);
        assert!(
            has(
                &t,
                |&m| matches!(m, Command::Move { from, to } if from == c(3, 3) && !in_flower(to))
            ),
            "{t:?}"
        );
        assert_eq!(t.last(), Some(&Command::EndTurn));
    }

    /// Java `tryToBuildTowers` / `needTowerOnHex`: the first free hex with predicted
    /// defence gain >= 5 gets a tower before anything else is bought.
    #[test]
    fn money_30_builds_a_tower_on_the_high_gain_hex_first() {
        let mut s = flower().state();
        set_money(&mut s, c(3, 3), 30);
        let t = turn(Base, &s);
        assert_eq!(t[0], Command::BuildTower { at: c(3, 3) }, "{t:?}");
    }

    /// Java `tryToBuildUnits`: with money 10 and one unit, the base buys a peasant
    /// onto a capturable hex next to the province.
    #[test]
    fn money_10_and_one_unit_buys_an_attack() {
        let mut s = flower().unit((3, 3), 1, false).state();
        set_money(&mut s, c(3, 3), 10);
        let t = turn(Base, &s);
        assert!(
            has(
                &t,
                |&m| matches!(m, Command::BuyUnitAttack { at, strength: 1, .. } if !in_flower(at))
            ),
            "{t:?}"
        );
        assert!(!has(&t, |m| matches!(m, Command::BuyUnit { .. })), "{t:?}");
    }

    /// Java `tryToAttackWithStrength` finds no attackable hex on an island: the base
    /// buys nothing at all (it never buys inside the province).
    #[test]
    fn island_with_money_10_and_one_unit_buys_nothing() {
        let mut s = flower().unit((3, 3), 1, false).island().state();
        set_money(&mut s, c(3, 3), 10);
        assert_eq!(turn(Base, &s), vec![Command::EndTurn]);
    }

    /// Java `tryToBuildUnits` kick-start: when the AI cannot afford upkeep for a new
    /// peasant (a knight eats the income) but has the money and at most one unit, it
    /// still buys one onto a capturable hex.
    #[test]
    fn kick_start_buys_an_attack_when_upkeep_is_unaffordable() {
        let mut s = flower().unit((3, 3), 4, false).state();
        set_money(&mut s, c(3, 3), 10);
        for t in [turn(Base, &s), turn(Easy, &s), turn(Normal, &s)] {
            assert!(
                has(&t, |&m| matches!(
                    m,
                    Command::BuyUnitAttack { strength: 1, .. }
                )),
                "{t:?}"
            );
            assert!(!has(&t, |m| matches!(m, Command::BuyUnit { .. })), "{t:?}");
        }
    }

    /// Java `spendMoneyAndMergeUnits` loops `i < provinces.size()` while a purchase by
    /// attack joins two of the AI's provinces: the list shrinks mid-loop and the
    /// loop must carry on without indexing past the end.
    #[test]
    fn purchase_that_joins_two_provinces_keeps_spending_safely() {
        // Gap (3,3) touches both provinces (allure 4), so it is the attack target.
        let mut s = Board::new(7, 7)
            .own(0, &[(2, 4), (2, 3)])
            .obj((2, 3), Object::Town)
            .own(0, &[(4, 2), (4, 3)])
            .obj((4, 3), Object::Town)
            .state();
        set_money(&mut s, c(2, 3), 10);
        set_money(&mut s, c(4, 3), 10);
        assert_eq!(s.provinces.len(), 2);
        let t = turn(Base, &s);
        assert!(
            has(&t, |&m| m
                == Command::BuyUnitAttack {
                    from: c(2, 3),
                    at: c(3, 3),
                    strength: 1
                }
                || m == Command::BuyUnitAttack {
                    from: c(4, 3),
                    at: c(3, 3),
                    strength: 1
                }),
            "{t:?}"
        );
        let mut after = s.clone();
        for &m in &t[..t.len() - 1] {
            apply(&mut after, m).unwrap();
        }
        assert_eq!(
            after.provinces.iter().filter(|p| p.fraction == 0).count(),
            1
        );
        assert_eq!(t.last(), Some(&Command::EndTurn));
    }

    /// Java `spendMoneyAndMergeUnits` visits every own province once. Core's capture
    /// moves the capturing province to the end of `state.provinces`, so an index loop
    /// would revisit it and skip the next one: both separate provinces must buy.
    #[test]
    fn every_own_province_spends_after_a_capture_reorders_the_list() {
        let mut s = Board::new(7, 7)
            .own(0, &[(1, 1), (1, 2)])
            .obj((1, 1), Object::Town)
            .own(0, &[(5, 4), (5, 5)])
            .obj((5, 5), Object::Town)
            .state();
        set_money(&mut s, c(1, 1), 10);
        set_money(&mut s, c(5, 5), 10);
        assert_eq!(s.provinces.len(), 2);
        let t = turn(Base, &s);
        for town in [c(1, 1), c(5, 5)] {
            assert!(
                has(
                    &t,
                    |&m| matches!(m, Command::BuyUnitAttack { from, .. } if from == town)
                ),
                "province with town {town:?} did not buy: {t:?}"
            );
        }
    }

    /// R13: Balancer overrides Java `findAttackableHexes` and `getAttackAllure`, which
    /// base `tryToAttackWithStrength` reaches virtually. Overriding either hook alone
    /// redirects the purchase by attack.
    #[test]
    fn attack_hooks_reach_the_purchase_path() {
        struct LastOnly;
        impl Brain for LastOnly {
            fn find_attackable_hexes(&mut self, cx: &mut Cx, cands: &[Coord]) -> Vec<Coord> {
                find_attackable_hexes(self, cx, cands)
                    .last()
                    .copied()
                    .into_iter()
                    .collect()
            }
        }
        struct Prefers(Coord);
        impl Brain for Prefers {
            fn attack_allure(&mut self, _cx: &mut Cx, c: Coord) -> i32 {
                i32::from(c == self.0)
            }
        }
        let mut s = flower().unit((3, 3), 1, false).state();
        set_money(&mut s, c(3, 3), 10);
        let targets = q::purchase_attack_targets(&s, 0, 1);
        let last = *targets.last().unwrap();
        let bought_at = |t: &[Command]| {
            t.iter().find_map(|&m| match m {
                Command::BuyUnitAttack { at, .. } => Some(at),
                _ => None,
            })
        };
        assert_ne!(
            bought_at(&turn(Base, &s)),
            Some(last),
            "base must pick another hex"
        );
        assert_eq!(bought_at(&turn(LastOnly, &s)), Some(last));
        assert_eq!(bought_at(&turn(Prefers(last), &s)), Some(last));
    }

    /// Java `moveAfkUnits` is Hard only: the base leaves an idle unit in a big
    /// province where it has nothing to do.
    #[test]
    fn base_leaves_an_idle_unit_alone() {
        let mut s = big_island().state();
        set_money(&mut s, c(3, 3), 0);
        assert_eq!(turn(Base, &s), vec![Command::EndTurn]);
    }

    /// Easy, Normal and Hard play 40 rounds of the dev level against each other:
    /// every planned command is legal when replayed and the invariants hold.
    #[test]
    fn easy_normal_hard_play_the_dev_level_legally() {
        let mut s = load_level(&bundled(37).unwrap(), 3);
        start(&mut s);
        let mut e = HeuristicAi::new(Easy, 0, 11);
        let mut n = HeuristicAi::new(Normal, 1, 12);
        let mut h = HeuristicAi::new(Hard, 2, 13);
        let mut commands = 0;
        while s.game.status == GameStatus::Playing && s.game.round < 40 {
            let f = s.game.current_turn;
            let cmd = match f {
                0 => e.next_command(&s),
                1 => n.next_command(&s),
                _ => h.next_command(&s),
            };
            if cmd != Command::EndTurn {
                commands += 1;
            }
            apply(&mut s, cmd).expect("AI command is legal");
            if cmd == Command::EndTurn {
                invariants::check(&s).expect("invariants");
            }
        }
        assert_eq!((e.skipped, n.skipped, h.skipped), (0, 0, 0));
        assert!(commands > 40, "the brains act ({commands} commands)");
    }

    /// Java `findMostAttractiveHex`: highest allure wins, first wins ties.
    #[test]
    fn most_attractive_hex_picks_more_own_neighbours() {
        let s = Board::new(6, 6)
            .own(0, &[(2, 1), (2, 2), (3, 1), (3, 2)])
            .obj((2, 1), Object::Town)
            .state();
        let mut cx = Cx::new(s.clone(), 0, antiyoy_core::GameRng::seeded(1));
        let a = c(1, 1); // one own neighbour: (2,1)
        let b = c(2, 3); // two own neighbours: (2,2), (3,2)
        assert!(q::attack_allure(&s.field, b, 0) > q::attack_allure(&s.field, a, 0));
        let mut pick = |hexes: &[Coord]| most_attractive_hex(&mut Base, &mut cx, hexes, 0, 1);
        assert_eq!(pick(&[a, b]), Some(b));
        // equal allure, different hexes: the first wins (both listed orders)
        let d = c(2, 0); // one own neighbour: (2,1)
        assert_eq!(
            q::attack_allure(&s.field, a, 0),
            q::attack_allure(&s.field, d, 0)
        );
        assert_eq!(pick(&[a, d]), Some(a));
        assert_eq!(pick(&[d, a]), Some(d));
        assert_eq!(pick(&[]), None);
    }
}
