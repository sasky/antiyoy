//! The heuristic AI: plans a whole turn against a scratch copy of the state, then
//! hands the recorded commands out one per [`Ai::next_command`] call.

pub mod balancer;
pub mod base;
pub mod cx;
pub mod easy;
pub mod expert;
pub mod hard;
pub mod normal;
pub mod query;
#[cfg(test)]
mod test_board;

use std::collections::VecDeque;

pub use balancer::Balancer;
pub use base::Base;
pub use cx::{Cx, MAX_STEPS};
pub use easy::Easy;
pub use expert::Expert;
pub use hard::Hard;
pub use normal::Normal;

use crate::Ai;
use antiyoy_core::{Command, Coord, GameRng, State, check};

/// A strategy that plays one turn by calling [`Cx::exec`].
///
/// The methods mirror the Java `ArtificialIntelligence` chain. Every default body is a
/// free function in [`base`] taking the brain as its first argument, so calls inside it
/// dispatch to the brain's overrides (Java virtual calls) and an override can call the
/// Java `super` body directly (`base::decide_about_unit(self, ..)`). A difficulty
/// overrides only what its Java class overrides; a brain that extends another
/// difficulty (Java Balancer extends Expert) reuses that difficulty's free functions.
///
/// `pi` is an index into `cx.state.provinces`. A capture can merge, split or remove
/// provinces, so every body re-checks that `pi` is still one of the AI's provinces and
/// does nothing (or returns false/`None`) when it is not.
pub trait Brain: Send + Sync {
    /// Java `makeMove`: `move_units`, then `spend_money_and_merge_units`.
    fn make_move(&mut self, cx: &mut Cx) {
        base::make_move(self, cx)
    }

    /// Java `moveUnits`: `decide_about_unit` for each ready unit with somewhere to go.
    fn move_units(&mut self, cx: &mut Cx) {
        base::move_units(self, cx)
    }

    /// Java `decideAboutUnit`: palms (strength <= 2), else attack, else trees, else
    /// step back from the perimeter.
    fn decide_about_unit(&mut self, cx: &mut Cx, unit: Coord, moves: &[Coord], pi: usize) {
        base::decide_about_unit(self, cx, unit, moves, pi)
    }

    /// Java `checkToCleanSomePalms`: move onto the first own palm hex in `moves`.
    fn clean_some_palms(&mut self, cx: &mut Cx, unit: Coord, moves: &[Coord], pi: usize) -> bool {
        base::clean_some_palms(self, cx, unit, moves, pi)
    }

    /// Java `checkToCleanSomeTrees`: move onto the first own tree hex in `moves`.
    fn clean_some_trees(&mut self, cx: &mut Cx, unit: Coord, moves: &[Coord], pi: usize) -> bool {
        base::clean_some_trees(self, cx, unit, moves, pi)
    }

    /// Java `pushUnitToBetterDefense`: step onto the first adjacent own free hex with
    /// no enemy hex next to it.
    fn push_unit_to_better_defense(&mut self, cx: &mut Cx, unit: Coord, pi: usize) {
        base::push_unit_to_better_defense(self, cx, unit, pi)
    }

    /// Java `spendMoneyAndMergeUnits`: for each of the AI's provinces, `spend_money`
    /// then `merge_units`.
    fn spend_money_and_merge_units(&mut self, cx: &mut Cx) {
        base::spend_money_and_merge_units(self, cx)
    }

    /// Java `ArtificialIntelligenceGeneric.spendMoney`: towers, farms, units.
    fn spend_money(&mut self, cx: &mut Cx, pi: usize) {
        base::spend_money(self, cx, pi)
    }

    /// Java `tryToBuildTowers`.
    fn try_to_build_towers(&mut self, cx: &mut Cx, pi: usize) {
        base::try_to_build_towers(self, cx, pi)
    }

    /// Java `findHexThatNeedsTower`: the first province hex where `need_tower_on_hex`.
    fn find_hex_that_needs_tower(&mut self, cx: &mut Cx, pi: usize) -> Option<Coord> {
        base::find_hex_that_needs_tower(self, cx, pi)
    }

    /// Java `needTowerOnHex`: active, free, predicted defence gain >= 5.
    fn need_tower_on_hex(&mut self, cx: &mut Cx, c: Coord) -> bool {
        base::need_tower_on_hex(self, cx, c)
    }

    /// Java `ArtificialIntelligenceGeneric.tryToBuildFarms`.
    fn try_to_build_farms(&mut self, cx: &mut Cx, pi: usize) {
        base::try_to_build_farms(self, cx, pi)
    }

    /// Java `isOkToBuildNewFarm`.
    fn is_ok_to_build_new_farm(&mut self, cx: &mut Cx, pi: usize) -> bool {
        base::is_ok_to_build_new_farm(self, cx, pi)
    }

    /// Java `findGoodHexForFarm`: a uniformly random good farm hex.
    fn find_good_hex_for_farm(&mut self, cx: &mut Cx, pi: usize) -> Option<Coord> {
        base::find_good_hex_for_farm(self, cx, pi)
    }

    /// Java `ArtificialIntelligence.tryToBuildUnits`: palms, attack purchases per
    /// strength, then the kick-start.
    fn try_to_build_units(&mut self, cx: &mut Cx, pi: usize) {
        base::try_to_build_units(self, cx, pi)
    }

    /// Java `tryToBuildUnitsOnPalms`.
    fn try_to_build_units_on_palms(&mut self, cx: &mut Cx, pi: usize) {
        base::try_to_build_units_on_palms(self, cx, pi)
    }

    /// Java `canProvinceBuildUnit`: money covers the price (the build limit only
    /// applies with diplomacy).
    fn can_province_build_unit(&mut self, cx: &mut Cx, pi: usize, strength: u8) -> bool {
        base::can_province_build_unit(self, cx, pi, strength)
    }

    /// Java `tryToAttackWithStrength`: buy a unit onto the most attractive capturable
    /// hex next to the province. True if a unit was bought.
    fn try_to_attack_with_strength(&mut self, cx: &mut Cx, pi: usize, strength: u8) -> bool {
        base::try_to_attack_with_strength(self, cx, pi, strength)
    }

    /// Java `tryToBuiltUnitInsideProvince`. True if a unit was bought.
    fn try_to_build_unit_inside_province(&mut self, cx: &mut Cx, pi: usize, strength: u8) -> bool {
        base::try_to_build_unit_inside_province(self, cx, pi, strength)
    }

    /// Java `mergeUnits`.
    fn merge_units(&mut self, cx: &mut Cx, pi: usize) {
        base::merge_units(self, cx, pi)
    }

    /// Java `tryToMergeWithSomeone`.
    fn try_to_merge_with_someone(&mut self, cx: &mut Cx, unit: Coord, pi: usize) {
        base::try_to_merge_with_someone(self, cx, unit, pi)
    }

    /// Java `mergeConditions` for merging the unit on `unit` onto the one on `target`.
    fn merge_conditions(&mut self, cx: &mut Cx, pi: usize, unit: Coord, target: Coord) -> bool {
        base::merge_conditions(self, cx, pi, unit, target)
    }

    /// Java `moveAfkUnits`: `move_afk_unit` for each ready unit in a province of more
    /// than 20 hexes.
    fn move_afk_units(&mut self, cx: &mut Cx) {
        base::move_afk_units(self, cx)
    }

    /// Java `moveAfkUnit`: a random move.
    fn move_afk_unit(&mut self, cx: &mut Cx, unit: Coord, pi: usize) {
        base::move_afk_unit(self, cx, unit, pi)
    }

    /// Java `findAttackableHexes`: the hexes of `candidates` (a unit's moves, or the
    /// legal purchase-by-attack targets) worth attacking, in preference order. Base:
    /// those not of the AI's fraction; Balancer sorts them.
    fn find_attackable_hexes(&mut self, cx: &mut Cx, candidates: &[Coord]) -> Vec<Coord> {
        base::find_attackable_hexes(self, cx, candidates)
    }

    /// Java `getAttackAllure` for the AI's fraction: how much the hex `c` is worth
    /// taking. Used by the default `most_attractive_hex`.
    fn attack_allure(&mut self, cx: &mut Cx, c: Coord) -> i32 {
        base::attack_allure(self, cx, c)
    }

    /// Java `findMostAttractiveHex`, scoring with `attack_allure`.
    fn most_attractive_hex(
        &mut self,
        cx: &mut Cx,
        attackable: &[Coord],
        pi: usize,
        strength: u8,
    ) -> Option<Coord> {
        base::most_attractive_hex(self, cx, attackable, pi, strength)
    }
}

/// Wraps a [`Brain`] as an [`Ai`]: plan once per `(round, current_turn)`, replay
/// the plan, re-checking each command against the real state.
pub struct HeuristicAi<B: Brain> {
    brain: B,
    fraction: u8,
    seed: u64,
    plan: VecDeque<Command>,
    turn_key: (u32, u8),
    /// Planned commands dropped because they were no longer legal (ends the turn).
    pub skipped: u32,
}

impl<B: Brain> HeuristicAi<B> {
    pub fn new(brain: B, fraction: u8, seed: u64) -> Self {
        Self {
            brain,
            fraction,
            seed,
            plan: VecDeque::new(),
            turn_key: (u32::MAX, 0),
            skipped: 0,
        }
    }

    /// Commands still queued for the current turn (the planning cost is paid on the
    /// first `next_command` of a turn; used by the budget test).
    pub fn plan_len(&self) -> usize {
        self.plan.len()
    }

    fn plan_turn(&mut self, state: &State) {
        let rng =
            GameRng::seeded(self.seed ^ ((state.game.round as u64) << 8) ^ self.fraction as u64);
        let mut cx = Cx::new(state.clone(), self.fraction, rng);
        self.brain.make_move(&mut cx);
        cx.out.truncate(MAX_STEPS);
        self.plan = cx.out.into();
        self.plan.push_back(Command::EndTurn);
    }
}

impl<B: Brain> Ai for HeuristicAi<B> {
    fn next_command(&mut self, state: &State) -> Command {
        let key = (state.game.round, state.game.current_turn);
        if key != self.turn_key {
            self.turn_key = key;
            self.plan_turn(state);
        }
        let Some(cmd) = self.plan.pop_front() else {
            return Command::EndTurn;
        };
        if cmd != Command::EndTurn && check(state, cmd).is_err() {
            self.skipped += 1;
            self.plan.clear();
            return Command::EndTurn;
        }
        cmd
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use antiyoy_core::{State, apply, legal_commands, start};
    use antiyoy_levels::{bundled, load_level};

    struct NullBrain;
    impl Brain for NullBrain {
        fn make_move(&mut self, _cx: &mut Cx) {}
    }

    /// Executes the first non-EndTurn legal command, up to 500 times.
    struct GreedyBrain;
    impl Brain for GreedyBrain {
        fn make_move(&mut self, cx: &mut Cx) {
            for _ in 0..500 {
                let Some(c) = legal_commands(&cx.state)
                    .into_iter()
                    .find(|&c| c != Command::EndTurn)
                else {
                    break;
                };
                if !cx.exec(c) {
                    break;
                }
            }
        }
    }

    /// The dev level (campaign 37, Java 71: 7 fractions) at fraction 1's turn.
    fn state_at_fraction_1() -> State {
        let mut s = load_level(&bundled(37).unwrap(), 3);
        start(&mut s);
        while s.game.current_turn != 1 {
            apply(&mut s, Command::EndTurn).unwrap();
        }
        s
    }

    #[test]
    fn null_brain_ends_turn() {
        let s = state_at_fraction_1();
        let mut ai = HeuristicAi::new(NullBrain, 1, 1);
        assert_eq!(ai.next_command(&s), Command::EndTurn);
    }

    #[test]
    fn greedy_brain_is_capped_and_every_command_is_legal() {
        let mut s = state_at_fraction_1();
        let mut ai = HeuristicAi::new(GreedyBrain, 1, 1);
        let mut n = 0;
        loop {
            let cmd = ai.next_command(&s);
            if cmd == Command::EndTurn {
                break;
            }
            apply(&mut s, cmd).expect("planned command applies in order");
            n += 1;
            assert!(n <= Cx::MAX_STEPS);
        }
        assert!(n > 0);
        assert_eq!(ai.skipped, 0);
    }
}
