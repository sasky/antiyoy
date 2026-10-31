//! Java `AiHardGenericRules`: the Generic base, plus strong towers when affordable
//! and random moves for units idling in big provinces.

use antiyoy_core::Command;

use super::base;
use super::query as q;
use super::{Brain, Cx};

/// Java `AiHardGenericRules`.
pub struct Hard;

impl Brain for Hard {
    /// The base turn, then `move_afk_units`.
    fn make_move(&mut self, cx: &mut Cx) {
        base::make_move(self, cx);
        self.move_afk_units(cx);
    }

    /// As the base, but a strong tower whenever the money covers one.
    fn try_to_build_towers(&mut self, cx: &mut Cx, pi: usize) {
        for _ in 0..base::LOOP_BOUND {
            if !base::own(cx, pi) || !q::has_money_for_tower(&cx.state, pi) {
                return;
            }
            let Some(at) = self.find_hex_that_needs_tower(cx, pi) else {
                return;
            };
            let cmd = if q::has_money_for_strong_tower(&cx.state, pi) {
                Command::BuildStrongTower { at }
            } else {
                Command::BuildTower { at }
            };
            if !cx.exec(cmd) {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    //! Java `AiHardGenericRules`.
    use super::*;
    use crate::heuristic::test_board::*;
    use antiyoy_core::Command;

    /// Java `AiHardGenericRules.tryToBuildTowers`: a strong tower when the money
    /// covers one, on the same hex a tower would go.
    #[test]
    fn hard_builds_a_strong_tower_with_money_40() {
        let mut s = flower().state();
        set_money(&mut s, c(3, 3), 40);
        let t = turn(Hard, &s);
        assert_eq!(t[0], Command::BuildStrongTower { at: c(3, 3) }, "{t:?}");
        assert!(
            !has(&t, |m| matches!(m, Command::BuildTower { .. })),
            "{t:?}"
        );
    }

    /// With less than a strong tower's price Hard builds a plain tower.
    #[test]
    fn hard_builds_a_plain_tower_with_money_30() {
        let mut s = flower().state();
        set_money(&mut s, c(3, 3), 30);
        assert_eq!(turn(Hard, &s)[0], Command::BuildTower { at: c(3, 3) });
    }

    /// Java `AiHardGenericRules.makeMove` ends with `moveAfkUnits`: an idle unit in a
    /// province of more than 20 hexes moves at random (the base leaves it).
    #[test]
    fn hard_moves_an_idle_unit_in_a_big_province() {
        let mut s = big_island().state();
        set_money(&mut s, c(3, 3), 0);
        let t = turn(Hard, &s);
        assert!(
            has(
                &t,
                |&m| matches!(m, Command::Move { from, .. } if from == c(3, 3))
            ),
            "{t:?}"
        );
    }
}
