//! Java `AiBalancerGenericRules` (extends Expert): Expert's towers and idle-unit
//! march, plus trees before attacks, a defence-number safety check, attack targets
//! ordered by the target player's size with a bonus beside the AI's own town, farms
//! held back against a stronger neighbour, towers only at the front line, and idle
//! armies with a baron merged up with bought peasants.

use std::cmp::Reverse;

use antiyoy_core::rules::{MAX_STRENGTH, unit_price};
use antiyoy_core::{Command, Coord};

use super::base::{self, LOOP_BOUND, anchor, own, own_at};
use super::expert;
use super::query as q;
use super::{Brain, Cx};

/// Java `AiBalancerGenericRules.needTowerOnHex`: the predicted defence gain that
/// earns a tower at the front line.
pub const TOWER_GAIN: i32 = 3;
/// Java `pushUnitToBetterDefense` (Balancer): the predicted defence gain that earns
/// the step.
pub const PUSH_GAIN: i32 = 3;
/// Java `tryToBuildUnits` (Balancer): turns the upkeep must be survivable for.
pub const TURNS_TO_SURVIVE: i32 = 5;

/// Java `AiBalancerGenericRules`.
pub struct Balancer;

impl Brain for Balancer {
    fn make_move(&mut self, cx: &mut Cx) {
        make_move(self, cx)
    }

    fn decide_about_unit(&mut self, cx: &mut Cx, unit: Coord, moves: &[Coord], pi: usize) {
        decide_about_unit(self, cx, unit, moves, pi)
    }

    fn push_unit_to_better_defense(&mut self, cx: &mut Cx, unit: Coord, pi: usize) {
        push_unit_to_better_defense(self, cx, unit, pi)
    }

    fn try_to_build_towers(&mut self, cx: &mut Cx, pi: usize) {
        expert::try_to_build_towers(self, cx, pi)
    }

    fn need_tower_on_hex(&mut self, cx: &mut Cx, c: Coord) -> bool {
        need_tower_on_hex(self, cx, c)
    }

    fn is_ok_to_build_new_farm(&mut self, cx: &mut Cx, pi: usize) -> bool {
        is_ok_to_build_new_farm(self, cx, pi)
    }

    fn try_to_build_units(&mut self, cx: &mut Cx, pi: usize) {
        try_to_build_units(self, cx, pi)
    }

    fn move_afk_unit(&mut self, cx: &mut Cx, unit: Coord, pi: usize) {
        expert::move_afk_unit(self, cx, unit, pi)
    }

    fn find_attackable_hexes(&mut self, cx: &mut Cx, candidates: &[Coord]) -> Vec<Coord> {
        find_attackable_hexes(self, cx, candidates)
    }

    fn attack_allure(&mut self, cx: &mut Cx, c: Coord) -> i32 {
        q::attack_allure_balancer(&cx.state.field, c, cx.fraction)
    }
}

/// Java `makeMove` (Balancer): move, spend and merge, retire idle strength, then the
/// idle units.
pub fn make_move<B: Brain + ?Sized>(b: &mut B, cx: &mut Cx) {
    b.move_units(cx);
    b.spend_money_and_merge_units(cx);
    check_to_kill_redundant_units(b, cx);
    b.move_afk_units(cx);
}

/// Java `checkToKillRedundantUnits`: for each of the AI's provinces (Java walks every
/// province of every player; core only lets the AI buy in its own), when every unit
/// is still ready and one has strength >= 3, [`kill_redundant_units`]. A purchase on
/// an own hex never changes the province list, so the snapshot of indices holds.
pub fn check_to_kill_redundant_units<B: Brain + ?Sized>(b: &mut B, cx: &mut Cx) {
    for pi in q::provinces_of(&cx.state, cx.fraction) {
        if !own(cx, pi) {
            continue;
        }
        let mut strong = false;
        let mut idle = true;
        for &c in &cx.state.provinces[pi].hexes {
            if let Some(u) = cx.state.field.hex(c).unit {
                if !u.ready {
                    idle = false;
                    break;
                }
                strong |= u.strength >= 3;
            }
        }
        if idle && strong {
            kill_redundant_units(b, cx, pi);
        }
    }
}

/// Java `killRedundantUnits`: while the money covers a peasant and the profit is not
/// negative, buy a peasant onto the strongest non-knight unit (a merge; the first in
/// hex order wins ties). Raises upkeep until the province can no longer pay it.
pub fn kill_redundant_units<B: Brain + ?Sized>(b: &mut B, cx: &mut Cx, pi: usize) {
    for _ in 0..LOOP_BOUND {
        if !own(cx, pi)
            || cx.state.provinces[pi].money < unit_price(1)
            || q::profit(&cx.state, pi) < 0
        {
            return;
        }
        let Some(at) = strongest_unit_except_knight(cx, pi) else {
            return;
        };
        if !b.can_province_build_unit(cx, pi, 1) {
            return;
        }
        if !base::buy(cx, Command::BuyUnit { at, strength: 1 }) {
            return;
        }
    }
}

/// Java `findUnitWithMaxStrenghExceptKnight`: the hex of the strongest unit below a
/// knight in province `pi`, the first in hex order on ties.
fn strongest_unit_except_knight(cx: &Cx, pi: usize) -> Option<Coord> {
    let mut best: Option<(Coord, u8)> = None;
    for &c in &cx.state.provinces[pi].hexes {
        let Some(u) = cx.state.field.hex(c).unit else {
            continue;
        };
        if u.strength == MAX_STRENGTH {
            continue;
        }
        if best.is_none_or(|(_, s)| u.strength > s) {
            best = Some((c, u.strength));
        }
    }
    best.map(|(c, _)| c)
}

/// Java `isOkToBuildNewFarm` (Balancer): yes with more than twice the farm price;
/// otherwise no if a neighbouring rival province's army is big enough that ours is
/// below half of it (Java `src < army / 2`, integer halving), or if a hex needs a
/// tower; else yes.
pub fn is_ok_to_build_new_farm<B: Brain + ?Sized>(b: &mut B, cx: &mut Cx, pi: usize) -> bool {
    if !own(cx, pi) {
        return false;
    }
    let s = &cx.state;
    if s.provinces[pi].money > 2 * q::current_farm_price(s, pi) {
        return true;
    }
    let ours = q::army_strength(s, pi);
    let outgunned = q::nearby_provinces_of_province(s, pi)
        .into_iter()
        .any(|np| np != pi && ours < q::army_strength(s, np) / 2);
    if outgunned {
        return false;
    }
    b.find_hex_that_needs_tower(cx, pi).is_none()
}

/// Java `decideAboutUnit` (Balancer): palms (strength <= 2), then trees, then
/// [`expert::try_to_attack_something`] with the Balancer safety check, else step back
/// from the perimeter.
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
    if b.clean_some_trees(cx, unit, moves, pi) {
        return;
    }
    let attackable = b.find_attackable_hexes(cx, moves);
    if !attackable.is_empty() {
        expert::try_to_attack_something(
            b,
            cx,
            unit,
            pi,
            &attackable,
            q::is_hex_defended_by_something_else_balancer,
        );
    } else if q::in_perimeter(&cx.state, unit) {
        b.push_unit_to_better_defense(cx, unit, pi);
    }
}

/// Java `pushUnitToBetterDefense` (Balancer): step onto the first adjacent own free
/// hex where the predicted defence gain is at least 3.
pub fn push_unit_to_better_defense<B: Brain + ?Sized>(
    _b: &mut B,
    cx: &mut Cx,
    unit: Coord,
    _pi: usize,
) {
    let Some(strength) = base::ready_unit_at(cx, unit) else {
        return;
    };
    let field = &cx.state.field;
    let f = field.hex(unit).fraction;
    let to = field
        .adjacent(unit)
        .find(|n| {
            n.active
                && n.fraction == f
                && q::is_free(n)
                && q::predict_defense_gain_with_unit(field, n.coord, unit, strength) >= PUSH_GAIN
        })
        .map(|n| n.coord);
    if let Some(to) = to {
        cx.exec(Command::Move { from: unit, to });
    }
}

/// Java `needTowerOnHex` (Balancer): active, free, a rival province near the hex
/// (`updateNearbyProvinces`, "build towers only at front line"), gain >= 3.
pub fn need_tower_on_hex<B: Brain + ?Sized>(_b: &mut B, cx: &mut Cx, c: Coord) -> bool {
    let s = &cx.state;
    let hex = s.field.hex(c);
    hex.active
        && q::is_free(hex)
        && !q::nearby_provinces_of_hex(s, c).is_empty()
        && q::predicted_defense_gain_by_new_tower(&s.field, c) >= TOWER_GAIN
}

/// Java `tryToBuildUnits` (Balancer): palms, [`try_to_reinforce_units`], then purchases
/// by attack per strength while five turns of upkeep are affordable, then the
/// kick-start.
pub fn try_to_build_units<B: Brain + ?Sized>(b: &mut B, cx: &mut Cx, pi: usize) {
    if !own(cx, pi) {
        return;
    }
    let a = anchor(cx, pi);
    b.try_to_build_units_on_palms(cx, pi);
    let Some(pi) = own_at(cx, a) else { return };
    try_to_reinforce_units(b, cx, pi);
    let Some(mut pi) = own_at(cx, a) else { return };
    for strength in 1..=4u8 {
        if !q::can_ai_afford_unit(&cx.state, pi, strength, TURNS_TO_SURVIVE) {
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
    base::kick_start(b, cx, pi);
}

/// Java `tryToReinforceUnits`, ported literally: a peasant is bought onto every unit
/// that [`unit_has_to_be_reinforced`] when `canAiAffordUnit(strength + 1)` holds.
/// As in Java this never buys anything (see [`unit_has_to_be_reinforced`]).
pub fn try_to_reinforce_units<B: Brain + ?Sized>(b: &mut B, cx: &mut Cx, pi: usize) {
    for c in base::province_hexes(cx, pi) {
        if !own(cx, pi) {
            return;
        }
        let Some(u) = cx.state.field.hex(c).unit else {
            continue;
        };
        let stronger = u.strength + 1;
        if unit_has_to_be_reinforced(b, cx, c)
            && q::can_ai_afford_unit(&cx.state, pi, stronger, stronger as i32 + 1)
        {
            base::buy(cx, Command::BuyUnit { at: c, strength: 1 });
        }
    }
}

/// Java `unitHasToBeReinforced`: not a knight, its move zone holds a hex of another
/// fraction, and `findAttackableHexes` of that zone is empty. The last two contradict
/// each other (`findAttackableHexes` keeps exactly the hexes of another fraction), so
/// this is always false, in Java too (decisions, A-series).
pub fn unit_has_to_be_reinforced<B: Brain + ?Sized>(b: &mut B, cx: &mut Cx, c: Coord) -> bool {
    let Some(u) = cx.state.field.hex(c).unit else {
        return false;
    };
    if u.strength == MAX_STRENGTH {
        return false;
    }
    let moves = q::unit_moves(&cx.state, c);
    let f = cx.fraction;
    if !moves.iter().any(|&m| cx.state.field.hex(m).fraction != f) {
        return false;
    }
    b.find_attackable_hexes(cx, &moves).is_empty()
}

/// Java `findAttackableHexes` (Balancer): the hexes of `candidates` not of the AI's
/// fraction, stably sorted by Balancer `unitsNearby` descending (always 0, see
/// [`q::units_nearby_balancer`]), then by the target fraction's hex count
/// (`getPlayerHexCount`, neutral 0) descending: "top players will be attacked first".
pub fn find_attackable_hexes<B: Brain + ?Sized>(
    _b: &mut B,
    cx: &mut Cx,
    candidates: &[Coord],
) -> Vec<Coord> {
    let s = &cx.state;
    let counts = q::player_hex_count(s);
    let mut v = q::attackable(s, candidates, cx.fraction);
    v.sort_by_key(|&c| {
        let units = q::units_nearby_balancer(&s.field, c, cx.fraction);
        let count = counts
            .get(s.field.hex(c).fraction as usize)
            .copied()
            .unwrap_or(0);
        Reverse((units, count))
    });
    v
}

#[cfg(test)]
mod tests {
    //! Java `AiBalancerGenericRules`, turn by turn through `HeuristicAi`.
    use super::*;
    use crate::heuristic::test_board::*;
    use crate::heuristic::{Base, Cx, Expert, HeuristicAi};
    use crate::{Ai, Difficulty, make_ai};
    use antiyoy_core::{Command, GameRng, GameStatus, Object, State, apply, invariants, start};
    use antiyoy_levels::{bundled, load_level};

    /// Own town (2,2) and a ready peasant on (2,3), all else water except two
    /// neutral hexes: (1,4) beside the peasant, (2,1) beside the town. Each has one
    /// own neighbour (plain allure 1); (1,4) sorts first.
    fn two_targets() -> State {
        let mut b = Board::new(6, 6)
            .own(0, &[(2, 2), (2, 3)])
            .obj((2, 2), Object::Town)
            .unit((2, 3), 1, true)
            .island();
        b.field.hex_mut(c(1, 4)).active = true;
        b.field.hex_mut(c(2, 1)).active = true;
        let mut s = b.state();
        set_money(&mut s, c(2, 2), 0);
        s
    }

    /// Balancer `getAttackAllure`: +5 per own town beside the target, so the
    /// peasant takes (2,1) next to its town; Expert's plain allure ties and the
    /// first hex, (1,4), wins.
    #[test]
    fn balancer_attacks_the_hex_beside_its_town() {
        let s = two_targets();
        let mv = |to| Command::Move { from: c(2, 3), to };
        let t = turn(Balancer, &s);
        assert!(t.contains(&mv(c(2, 1))), "{t:?}");
        let e = turn(Expert, &s);
        assert!(e.contains(&mv(c(1, 4))), "{e:?}");
    }

    /// Balancer `findAttackableHexes`: targets sorted by the target fraction's hex
    /// count, descending (stable), so a rival hex comes before neutral land.
    #[test]
    fn balancer_puts_rival_hexes_before_neutral_ones() {
        let s = attack_board();
        let cands = [c(1, 2), c(2, 4), c(3, 2)];
        let mut cx = Cx::new(s.clone(), 0, GameRng::seeded(1));
        assert_eq!(
            Balancer.find_attackable_hexes(&mut cx, &cands),
            vec![c(2, 4), c(1, 2), c(3, 2)]
        );
        assert_eq!(Base.find_attackable_hexes(&mut cx, &cands), cands.to_vec());
    }

    /// A 19-hex island strip (2, 0..=18), town (2,0), a ready baron on (2,1): the
    /// baron has nothing to do, the town has no free neighbour for a farm, and the
    /// profit is 19 - 18 = 1.
    fn idle_baron_strip() -> State {
        let hexes: Vec<(i32, i32)> = (0..=18).map(|b| (2, b)).collect();
        let mut s = Board::new(4, 20)
            .own(0, &hexes)
            .obj((2, 0), Object::Town)
            .unit((2, 1), 3, true)
            .island()
            .state();
        set_money(&mut s, c(2, 0), 20);
        s
    }

    /// Balancer `checkToKillRedundantUnits`: every unit is ready and one is a baron,
    /// money 20 >= 10 and profit >= 0: a peasant is bought onto the strongest
    /// non-knight unit (a merge into a knight). Then the profit is negative: stop.
    #[test]
    fn balancer_merges_a_peasant_into_an_idle_baron() {
        let s = idle_baron_strip();
        let buy = Command::BuyUnit {
            at: c(2, 1),
            strength: 1,
        };
        assert_eq!(turn(Balancer, &s), vec![buy, Command::EndTurn]);
        assert_eq!(turn(Expert, &s), vec![Command::EndTurn]);
        // Master plays the Balancer brain.
        let mut ai = make_ai(Difficulty::Master, 0, 1);
        assert_eq!(ai.next_command(&s), buy);
    }

    /// Balancer `tryToReinforceUnits`, ported literally: Java requires the unit's move
    /// zone to hold a hex of another fraction while `findAttackableHexes` of that same
    /// zone (every hex of another fraction) is empty, which never holds. A peasant
    /// facing a rival town it cannot take, with money to spare, is not reinforced.
    #[test]
    fn blocked_peasant_is_not_reinforced_as_in_java() {
        let mut s = Board::new(6, 8)
            .own(0, &[(2, 2), (2, 3)])
            .obj((2, 2), Object::Town)
            .unit((2, 3), 1, true)
            .own(1, &[(2, 4), (2, 5)])
            .obj((2, 4), Object::Town)
            .island()
            .state();
        set_money(&mut s, c(2, 2), 30);
        let t = turn(Balancer, &s);
        assert!(
            !has(
                &t,
                |&m| matches!(m, Command::BuyUnit { at, .. } if at == c(2, 3))
            ),
            "{t:?}"
        );
    }

    /// Balancer `needTowerOnHex`: towers only at the front line. The flower centre
    /// (gain 7) gets none with no rival province near; with a rival two hexes off it
    /// does (gain >= 3).
    #[test]
    fn balancer_needs_no_tower_far_from_rivals() {
        let s = flower().state();
        let mut cx = Cx::new(s, 0, GameRng::seeded(1));
        assert!(!Balancer.need_tower_on_hex(&mut cx, c(3, 3)));
        assert!(Base.need_tower_on_hex(&mut cx, c(3, 3)));

        let s = flower()
            .own(1, &[(5, 3), (6, 3)])
            .obj((6, 3), Object::Town)
            .state();
        let mut cx = Cx::new(s, 0, GameRng::seeded(1));
        assert!(Balancer.need_tower_on_hex(&mut cx, c(3, 3)));
    }

    /// Dev level: one full Balancer turn for each fraction in turn, replayed legally
    /// with no planned command dropped (`turn_seeded` checks both).
    #[test]
    fn balancer_turn_for_every_fraction_on_the_dev_level() {
        let mut s = load_level(&bundled(37).unwrap(), 3);
        start(&mut s);
        let round = s.game.round;
        for _ in 0..3 {
            let t = turn_seeded(Balancer, &s, 5);
            for &m in &t {
                apply(&mut s, m).unwrap();
            }
        }
        assert_eq!(s.game.round, round + 1);
    }

    /// Expert, Balancer and Master play 40 rounds of the dev level against each
    /// other: every planned command is legal when replayed and the invariants hold.
    #[test]
    fn expert_balancer_master_play_the_dev_level_legally() {
        let mut s = load_level(&bundled(37).unwrap(), 3);
        start(&mut s);
        let mut e = HeuristicAi::new(Expert, 0, 21);
        let mut b = HeuristicAi::new(Balancer, 1, 22);
        let mut m = HeuristicAi::new(Balancer, 2, 23);
        let mut commands = 0;
        while s.game.status == GameStatus::Playing && s.game.round < 40 {
            let cmd = match s.game.current_turn {
                0 => e.next_command(&s),
                1 => b.next_command(&s),
                _ => m.next_command(&s),
            };
            if cmd != Command::EndTurn {
                commands += 1;
            }
            apply(&mut s, cmd).expect("AI command is legal");
            if cmd == Command::EndTurn {
                invariants::check(&s).expect("invariants");
            }
        }
        assert_eq!((e.skipped, b.skipped, m.skipped), (0, 0, 0));
        assert!(commands > 40, "the brains act ({commands} commands)");
    }
}
