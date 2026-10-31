//! The heuristic AI: plans a whole turn against a scratch copy of the state, then
//! hands the recorded commands out one per [`Ai::next_command`] call.

pub mod cx;
pub mod query;
#[cfg(test)]
mod test_board;

use std::collections::VecDeque;

pub use cx::{Cx, MAX_STEPS};

use crate::Ai;
use antiyoy_core::{Command, GameRng, State, check};

/// A strategy that plays one turn by calling [`Cx::exec`].
pub trait Brain: Send + Sync {
    fn make_move(&mut self, cx: &mut Cx);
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

    /// Dev level (3 fractions) at fraction 1's turn.
    fn state_at_fraction_1() -> State {
        let mut s = load_level(&bundled(1).unwrap(), 3);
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
