//! Java `AiExpertGenericRules`: the Generic base, plus a unit only attacks when its
//! departure leaves at most three perimeter hexes uncovered, plain towers from a
//! defence gain of 4, Tower to strong-tower upgrades facing a large rival, purchases
//! by attack that restart from a peasant after every success, and idle units in big
//! provinces marching to the perimeter.
//!
//! Every override body is a free function generic over the brain, so
//! [`super::Balancer`] (Java: extends Expert) reuses them and their inner calls still
//! dispatch to its own overrides.

use antiyoy_core::rules::{PRICE_PER_STRENGTH, TAX_STRONG_TOWER};
use antiyoy_core::{Command, Coord, Field, Object};

use super::base::{self, LOOP_BOUND, anchor, own, own_at};
use super::query as q;
use super::{Brain, Cx};

/// Java `AiExpertGenericRules.needTowerOnHex`: the predicted defence gain that earns
/// a tower.
pub const TOWER_GAIN: i32 = 4;
/// Java `provinceCanAffordStrongTower`: the profit that must remain after the strong
/// tower's upkeep (`PRICE_UNIT / 2`, a peasant's price halved).
pub const STRONG_TOWER_SPARE_PROFIT: i32 = PRICE_PER_STRENGTH / 2;

/// Java `AiExpertGenericRules`.
pub struct Expert;

impl Brain for Expert {
    fn make_move(&mut self, cx: &mut Cx) {
        make_move(self, cx)
    }

    fn decide_about_unit(&mut self, cx: &mut Cx, unit: Coord, moves: &[Coord], pi: usize) {
        decide_about_unit(self, cx, unit, moves, pi)
    }

    fn try_to_build_towers(&mut self, cx: &mut Cx, pi: usize) {
        try_to_build_towers(self, cx, pi)
    }

    fn need_tower_on_hex(&mut self, cx: &mut Cx, c: Coord) -> bool {
        need_tower_on_hex(self, cx, c)
    }

    fn try_to_build_units(&mut self, cx: &mut Cx, pi: usize) {
        try_to_build_units(self, cx, pi)
    }

    fn move_afk_unit(&mut self, cx: &mut Cx, unit: Coord, pi: usize) {
        move_afk_unit(self, cx, unit, pi)
    }
}

/// Java `makeMove`: move, spend and merge, then the idle units.
pub fn make_move<B: Brain + ?Sized>(b: &mut B, cx: &mut Cx) {
    b.move_units(cx);
    b.spend_money_and_merge_units(cx);
    b.move_afk_units(cx);
}

/// Java `decideAboutUnit` (Expert): palms first (strength <= 2); with something to
/// attack, [`try_to_attack_something`] (and nothing else, even if it holds back);
/// otherwise trees, else step back from the perimeter.
pub fn decide_about_unit<B: Brain + ?Sized>(
    b: &mut B,
    cx: &mut Cx,
    unit: Coord,
    moves: &[Coord],
    pi: usize,
) {
    let Some(strength) = base::ready_unit_at(cx, unit) else {
        return;
    };
    if strength <= 2 && b.clean_some_palms(cx, unit, moves, pi) {
        return;
    }
    let attackable = b.find_attackable_hexes(cx, moves);
    if !attackable.is_empty() {
        try_to_attack_something(
            b,
            cx,
            unit,
            pi,
            &attackable,
            q::is_hex_defended_by_something_else_expert,
        );
    } else if !b.clean_some_trees(cx, unit, moves, pi) && q::in_perimeter(&cx.state, unit) {
        b.push_unit_to_better_defense(cx, unit, pi);
    }
}

/// Java `tryToAttackSomething`: hold unless `unitCanMoveSafely` (with the brain's
/// `isHexDefendedBySomethingElse`, passed as `defended`), else move onto the most
/// attractive hex. Balancer's override differs only in `defended` and in skipping a
/// missing target, which this does for both (the base never returns `None` for a
/// non-empty list).
pub fn try_to_attack_something<B: Brain + ?Sized>(
    b: &mut B,
    cx: &mut Cx,
    unit: Coord,
    pi: usize,
    attackable: &[Coord],
    defended: fn(&Field, Coord, Coord) -> bool,
) {
    let Some(strength) = base::ready_unit_at(cx, unit) else {
        return;
    };
    if !q::unit_can_move_safely(&cx.state.field, unit, defended) {
        return;
    }
    if let Some(to) = b.most_attractive_hex(cx, attackable, pi, strength) {
        cx.exec(Command::Move { from: unit, to });
    }
}

/// Java `tryToBuildTowers` (Expert): plain towers as the base (through the brain's
/// `need_tower_on_hex`), then strong towers on Tower hexes while affordable.
pub fn try_to_build_towers<B: Brain + ?Sized>(b: &mut B, cx: &mut Cx, pi: usize) {
    base::try_to_build_towers(b, cx, pi);
    for _ in 0..LOOP_BOUND {
        if !own(cx, pi) || !province_can_afford_strong_tower(cx, pi) {
            return;
        }
        let Some(at) = find_hex_for_strong_tower(cx, pi) else {
            return;
        };
        if !cx.exec(Command::BuildStrongTower { at }) {
            return;
        }
    }
}

/// Java `findHexForStrongTower`: the first province hex holding a Tower where
/// [`needs_strong_tower_on_hex`].
pub fn find_hex_for_strong_tower(cx: &Cx, pi: usize) -> Option<Coord> {
    if !own(cx, pi) {
        return None;
    }
    cx.state.provinces[pi].hexes.iter().copied().find(|&c| {
        cx.state.field.hex(c).object == Object::Tower && needs_strong_tower_on_hex(cx, pi, c)
    })
}

/// Java `needsStrongTowerOnHex`: a rival province near `c` (`updateNearbyProvinces`
/// of the hex) has more than half as many hexes as province `pi` (integer halving).
pub fn needs_strong_tower_on_hex(cx: &Cx, pi: usize, c: Coord) -> bool {
    let s = &cx.state;
    let half = s.provinces[pi].hexes.len() / 2;
    q::nearby_provinces_of_hex(s, c)
        .into_iter()
        .any(|np| s.provinces[np].hexes.len() > half)
}

/// Java `provinceCanAffordStrongTower`: the money covers one and the profit after its
/// upkeep stays at least `PRICE_UNIT / 2`.
pub fn province_can_afford_strong_tower(cx: &Cx, pi: usize) -> bool {
    q::has_money_for_strong_tower(&cx.state, pi)
        && q::profit(&cx.state, pi) - TAX_STRONG_TOWER >= STRONG_TOWER_SPARE_PROFIT
}

/// Java `needTowerOnHex` (Expert): active, free, predicted defence gain >= 4.
pub fn need_tower_on_hex<B: Brain + ?Sized>(_b: &mut B, cx: &mut Cx, c: Coord) -> bool {
    let field = &cx.state.field;
    let hex = field.hex(c);
    hex.active && q::is_free(hex) && q::predicted_defense_gain_by_new_tower(field, c) >= TOWER_GAIN
}

/// Java `tryToBuildUnits` (Expert): palms; then for strength 1..=4, stop once the
/// upkeep is unaffordable (`canAiAffordUnit(strength)`), and after every successful
/// purchase by attack start again from a peasant (Java `i = 0`); then the kick-start.
/// The restarts are bounded by [`LOOP_BOUND`] (each needs a purchase, and
/// [`Cx::exec`] stops at the step cap anyway).
pub fn try_to_build_units<B: Brain + ?Sized>(b: &mut B, cx: &mut Cx, pi: usize) {
    if !own(cx, pi) {
        return;
    }
    let a = anchor(cx, pi);
    b.try_to_build_units_on_palms(cx, pi);
    let Some(mut pi) = own_at(cx, a) else { return };
    let mut strength = 1u8;
    let mut restarts = 0;
    while strength <= 4 {
        if !q::can_ai_afford_unit(&cx.state, pi, strength, strength as i32 + 1) {
            break;
        }
        let attacked = b.can_province_build_unit(cx, pi, strength)
            && b.try_to_attack_with_strength(cx, pi, strength);
        if !attacked {
            strength += 1;
            continue;
        }
        // The capture may have joined provinces and shifted indices.
        let Some(i) = own_at(cx, a) else { return };
        pi = i;
        restarts += 1;
        if restarts >= LOOP_BOUND {
            break;
        }
        strength = 1;
    }
    base::kick_start(b, cx, pi);
}

/// Java `moveAfkUnit` (Expert): march toward a random perimeter hex of the province
/// (`MassMarchManager.performForSingleUnit`); if the unit did not move, the base
/// random move. A province with no perimeter leaves the unit where it is.
pub fn move_afk_unit<B: Brain + ?Sized>(b: &mut B, cx: &mut Cx, unit: Coord, pi: usize) {
    if !own(cx, pi) || base::ready_unit_at(cx, unit).is_none() {
        return;
    }
    let perimeter = q::perimeter_hexes(&cx.state, pi);
    if perimeter.is_empty() {
        return;
    }
    let target = perimeter[cx.rng.below(perimeter.len())];
    let marched = q::march_step(&cx.state, unit, target)
        .is_some_and(|to| cx.exec(Command::Move { from: unit, to }));
    if !marched {
        base::move_afk_unit(b, cx, unit, pi);
    }
}

#[cfg(test)]
mod tests {
    //! Java `AiExpertGenericRules`, turn by turn through `HeuristicAi`.
    use super::*;
    use crate::heuristic::test_board::*;
    use crate::heuristic::{Hard, query as q};
    use antiyoy_core::{Command, Coord, Object};

    /// Seven own hexes around (4,4); neighbours N (5,4) NE (4,5) SE (3,5) S (3,4)
    /// SW (4,3) NW (5,3). Every ring hex touches open neutral land, so is perimeter.
    const CLUSTER: [(i32, i32); 7] = [(4, 4), (5, 4), (3, 4), (4, 5), (4, 3), (3, 5), (5, 3)];

    /// Town on N, a ready spearman on the centre, no money.
    fn guarded_cluster() -> Board {
        Board::new(9, 9)
            .own(0, &CLUSTER)
            .obj((5, 4), Object::Town)
            .unit((4, 4), 2, true)
    }

    fn in_cluster(at: Coord) -> bool {
        CLUSTER.iter().any(|&(a, b)| c(a, b) == at)
    }

    fn moved_from(t: &[Command], from: Coord) -> Option<Coord> {
        t.iter().find_map(|&m| match m {
            Command::Move { from: f, to } if f == from => Some(to),
            _ => None,
        })
    }

    /// Java `tryToAttackSomething` / `unitCanMoveSafely`: leaving the centre would
    /// leave N, SE, S and SW (perimeter, nothing else beside them) undefended: four
    /// is more than three, so the Expert unit holds. The base brain attacks.
    #[test]
    fn expert_unit_holds_when_four_perimeter_hexes_would_be_left() {
        let mut s = guarded_cluster().state();
        set_money(&mut s, c(4, 4), 0);
        let t = turn(Expert, &s);
        assert_eq!(moved_from(&t, c(4, 4)), None, "{t:?}");
        let h = turn(Hard, &s);
        assert!(
            moved_from(&h, c(4, 4)).is_some_and(|to| !in_cluster(to)),
            "{h:?}"
        );
    }

    /// With towers on S (guards SE, SW) and NE (guards N) only S is left: the
    /// Expert unit attacks out of the cluster.
    #[test]
    fn expert_unit_attacks_when_one_perimeter_hex_would_be_left() {
        let mut s = guarded_cluster()
            .obj((3, 4), Object::Tower)
            .obj((4, 5), Object::Tower)
            .state();
        set_money(&mut s, c(4, 4), 0);
        let t = turn(Expert, &s);
        assert!(
            moved_from(&t, c(4, 4)).is_some_and(|to| !in_cluster(to)),
            "{t:?}"
        );
    }

    /// A 13-hex strip (2, 0..=12), town (2,0), Tower (2,6); rival strip
    /// (4, 0..rival_len), town (4,0), two rows north. No strip hex earns a plain
    /// tower (gain <= 3), so spending starts with the strong-tower pass.
    fn strip_facing_rival(rival_len: i32) -> antiyoy_core::State {
        let own: Vec<(i32, i32)> = (0..=12).map(|b| (2, b)).collect();
        let rival: Vec<(i32, i32)> = (0..rival_len).map(|b| (4, b)).collect();
        let mut s = Board::new(6, 15)
            .own(0, &own)
            .obj((2, 0), Object::Town)
            .obj((2, 6), Object::Tower)
            .own(1, &rival)
            .obj((4, 0), Object::Town)
            .state();
        set_money(&mut s, c(2, 0), 50);
        s
    }

    /// Java `tryToBuildTowers` strong-tower pass: money 50, profit 12 (13 hexes, one
    /// tower) leaves 12 - 6 >= 5 after the strong tower's upkeep, and a rival
    /// province of 8 hexes (> 13 / 2) is within two hexes of the Tower: upgrade it.
    #[test]
    fn expert_upgrades_a_tower_facing_a_large_rival() {
        let s = strip_facing_rival(8);
        assert_eq!(q::profit(&s, s.province_index_at(c(2, 0)).unwrap()), 12);
        let t = turn(Expert, &s);
        assert_eq!(t[0], Command::BuildStrongTower { at: c(2, 6) }, "{t:?}");
    }

    /// Java `needsStrongTowerOnHex`: a rival of 6 hexes is not more than 13 / 2.
    #[test]
    fn expert_keeps_the_tower_facing_a_small_rival() {
        let s = strip_facing_rival(6);
        let t = turn(Expert, &s);
        assert!(
            !has(&t, |m| matches!(m, Command::BuildStrongTower { .. })),
            "{t:?}"
        );
    }

    /// Java `needTowerOnHex` (Expert): gain >= 4, so the first flower hex (2,3), a
    /// ring hex of gain 4, gets the tower (the base's threshold 5 picks the centre).
    #[test]
    fn expert_tower_threshold_is_four() {
        let mut s = flower().state();
        set_money(&mut s, c(3, 3), 30);
        let t = turn(Expert, &s);
        assert_eq!(t[0], Command::BuildTower { at: c(2, 3) }, "{t:?}");
    }

    /// Java `moveAfkUnit` (Expert): an idle peasant in a 25-hex island province
    /// marches toward a random perimeter hex. The perimeter is the three hexes
    /// facing a rival pair it cannot take (both defended by the rival town).
    #[test]
    fn expert_afk_unit_marches_toward_the_perimeter() {
        let mut hexes = Vec::new();
        for a in 1..=5 {
            for b in 1..=5 {
                hexes.push((a, b));
            }
        }
        let mut st = Board::new(8, 7)
            .own(0, &hexes)
            .obj((1, 1), Object::Town)
            .unit((1, 5), 1, true)
            .own(1, &[(6, 1), (6, 2)])
            .obj((6, 1), Object::Town)
            .island()
            .state();
        set_money(&mut st, c(1, 1), 0);
        let pi = st.province_index_at(c(1, 1)).unwrap();
        let perimeter = q::perimeter_hexes(&st, pi);
        assert_eq!(perimeter, vec![c(5, 1), c(5, 2), c(5, 3)]);
        let gap = |x: Coord| perimeter.iter().map(|&p| x.distance(p)).min().unwrap();
        let t = turn(Expert, &st);
        let to = moved_from(&t, c(1, 5)).unwrap_or_else(|| panic!("no afk move: {t:?}"));
        assert!(gap(to) < gap(c(1, 5)), "{to:?} is no closer: {t:?}");
    }
}
