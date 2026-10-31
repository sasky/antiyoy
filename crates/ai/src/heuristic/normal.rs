//! Java `AiNormalGenericRules`: the Generic base, skipping half its unit decisions
//! and buying units inside its provinces instead of by attack.

use antiyoy_core::Coord;

use super::base;
use super::{Brain, Cx};

/// Java `AiNormalGenericRules`.
pub struct Normal;

impl Brain for Normal {
    /// With probability 0.5 the unit does nothing this turn.
    fn decide_about_unit(&mut self, cx: &mut Cx, unit: Coord, moves: &[Coord], pi: usize) {
        if cx.rng.chance(0.5) {
            return;
        }
        base::decide_about_unit(self, cx, unit, moves, pi);
    }

    /// Palms, inside purchases while affordable, then the kick-start.
    fn try_to_build_units(&mut self, cx: &mut Cx, pi: usize) {
        if !base::own(cx, pi) {
            return;
        }
        let a = base::anchor(cx, pi);
        self.try_to_build_units_on_palms(cx, pi);
        if let Some(pi) = base::own_at(cx, a) {
            base::build_units_inside_then_kick_start(self, cx, pi);
        }
    }
}

#[cfg(test)]
mod tests {
    //! Java `AiNormalGenericRules`.
    use super::*;
    use crate::heuristic::test_board::*;
    use antiyoy_core::Command;

    /// Java `AiNormalGenericRules.decideAboutUnit` returns with probability 0.5
    /// before the base decision: over 20 seeds, the lone peasant's attack is skipped
    /// in roughly half the turns.
    #[test]
    fn normal_skips_about_half_the_unit_decisions() {
        let mut s = flower().unit((3, 3), 1, true).state();
        set_money(&mut s, c(3, 3), 0);
        let skipped = (1..=20)
            .filter(|&seed| !matches!(turn_seeded(Normal, &s, seed)[0], Command::Move { .. }))
            .count();
        assert!((5..=15).contains(&skipped), "skipped {skipped} of 20");
    }

    /// Java `AiNormalGenericRules.tryToBuildUnits` buys inside the province while
    /// affordable (after palms), so money 10 and one unit buys a peasant on own land.
    #[test]
    fn normal_buys_inside_with_money_10_and_one_unit() {
        let mut s = flower().unit((3, 3), 1, false).state();
        set_money(&mut s, c(3, 3), 10);
        let t = turn(Normal, &s);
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

    /// Normal keeps the Generic towers.
    #[test]
    fn normal_builds_a_tower_on_the_high_gain_hex() {
        let mut s = flower().state();
        set_money(&mut s, c(3, 3), 30);
        assert_eq!(turn(Normal, &s)[0], Command::BuildTower { at: c(3, 3) });
    }
}
