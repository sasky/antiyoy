//! Java `AiEasy`. It extends the plain `ArtificialIntelligence`, not the Generic
//! base, so it never builds farms; it builds no towers either, buys units inside
//! its provinces, moves units at random and rarely merges.

use antiyoy_core::{Command, Coord};

use super::base;
use super::{Brain, Cx};

/// Java `AiEasy`.
pub struct Easy;

impl Brain for Easy {
    /// Clean a tree, else a random move.
    fn decide_about_unit(&mut self, cx: &mut Cx, unit: Coord, moves: &[Coord], pi: usize) {
        if self.clean_some_trees(cx, unit, moves, pi) || moves.is_empty() {
            return;
        }
        let to = moves[cx.rng.below(moves.len())];
        cx.exec(Command::Move { from: unit, to });
    }

    /// `ArtificialIntelligence.spendMoney`: towers (none for Easy), then units.
    fn spend_money(&mut self, cx: &mut Cx, pi: usize) {
        base::spend_money_without_farms(self, cx, pi)
    }

    fn try_to_build_towers(&mut self, _cx: &mut Cx, _pi: usize) {}

    /// No palms; inside purchases while affordable, then the kick-start.
    fn try_to_build_units(&mut self, cx: &mut Cx, pi: usize) {
        base::build_units_inside_then_kick_start(self, cx, pi)
    }

    /// The base conditions, and both units are peasants.
    fn merge_conditions(&mut self, cx: &mut Cx, pi: usize, unit: Coord, target: Coord) -> bool {
        let peasant = |c: Coord| cx.state.field.hex(c).unit.is_some_and(|u| u.strength == 1);
        let both = peasant(unit) && peasant(target);
        base::merge_conditions(self, cx, pi, unit, target) && both
    }

    /// Merges in a province only with probability 0.25.
    fn merge_units(&mut self, cx: &mut Cx, pi: usize) {
        if cx.rng.chance(0.25) {
            base::merge_units(self, cx, pi);
        }
    }
}

#[cfg(test)]
mod tests {
    //! Java `AiEasy`.
    use super::*;
    use crate::heuristic::test_board::*;
    use antiyoy_core::Command;

    /// Java `AiEasy.tryToBuildTowers` does nothing.
    #[test]
    fn easy_builds_no_tower() {
        let mut s = flower().state();
        set_money(&mut s, c(3, 3), 30);
        let t = turn(Easy, &s);
        assert!(
            !has(&t, |m| matches!(
                m,
                Command::BuildTower { .. } | Command::BuildStrongTower { .. }
            )),
            "{t:?}"
        );
        // The money goes to units instead (fails if Easy does nothing at all).
        assert!(has(&t, |m| matches!(m, Command::BuyUnit { .. })), "{t:?}");
    }

    /// Java `AiEasy.tryToBuildUnits` buys inside the province while affordable, so
    /// with money 10 and one unit it places a peasant on its own land, not an attack.
    #[test]
    fn easy_buys_inside_with_money_10_and_one_unit() {
        let mut s = flower().unit((3, 3), 1, false).state();
        set_money(&mut s, c(3, 3), 10);
        let t = turn(Easy, &s);
        assert!(
            has(
                &t,
                |&m| matches!(m, Command::BuyUnit { at, strength: 1 } if in_flower(at))
            ),
            "{t:?}"
        );
        assert!(
            !has(&t, |m| matches!(m, Command::BuyUnitAttack { .. })),
            "{t:?}"
        );
    }

    /// The same on an island (no capturable hex at all).
    #[test]
    fn easy_buys_inside_on_an_island() {
        let mut s = flower().unit((3, 3), 1, false).island().state();
        set_money(&mut s, c(3, 3), 10);
        let t = turn(Easy, &s);
        assert!(
            has(&t, |m| matches!(m, Command::BuyUnit { strength: 1, .. })),
            "{t:?}"
        );
    }

    /// Java `AiEasy` extends the non-Generic base: `spendMoney` never builds farms.
    #[test]
    fn easy_builds_no_farm() {
        let mut s = flower().island().state();
        set_money(&mut s, c(3, 3), 100);
        let t = turn(Easy, &s);
        assert!(
            !has(&t, |m| matches!(m, Command::BuildFarm { .. })),
            "{t:?}"
        );
        assert!(has(&t, |m| matches!(m, Command::BuyUnit { .. })), "{t:?}");
    }
}
