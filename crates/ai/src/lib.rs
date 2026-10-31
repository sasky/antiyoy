//! AI players over `antiyoy-core`. Every AI only reads the state and issues
//! `Command`s through `antiyoy_core::apply`, like a human player.
//!
//! [`RandomAi`] plays random legal moves (the headless simulation's opponent);
//! [`heuristic`] plans a whole turn on a scratch state and hands the commands out
//! one at a time. [`make_ai`] picks an AI for a [`Difficulty`].

pub mod heuristic;

use antiyoy_core::{Command, GameRng, State, legal_commands};

/// AI strength, numbered like the Java `Difficulty` constants. Mirrors
/// `antiyoy_levels::Difficulty` (this crate does not depend on `antiyoy-levels`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Difficulty {
    Easy,
    Normal,
    Hard,
    Expert,
    Balancer,
    Master,
}

impl Difficulty {
    /// The Java code 0-5, or `None` outside it.
    pub fn from_code(code: u8) -> Option<Difficulty> {
        Some(match code {
            0 => Difficulty::Easy,
            1 => Difficulty::Normal,
            2 => Difficulty::Hard,
            3 => Difficulty::Expert,
            4 => Difficulty::Balancer,
            5 => Difficulty::Master,
            _ => return None,
        })
    }

    pub fn code(self) -> u8 {
        self as u8
    }
}

/// The AI for `fraction` at `difficulty`. `Master` uses the Balancer brain.
pub fn make_ai(difficulty: Difficulty, fraction: u8, seed: u64) -> Box<dyn Ai + Send + Sync> {
    use heuristic::{Balancer, Easy, Expert, Hard, HeuristicAi, Normal};
    match difficulty {
        Difficulty::Easy => Box::new(HeuristicAi::new(Easy, fraction, seed)),
        Difficulty::Normal => Box::new(HeuristicAi::new(Normal, fraction, seed)),
        Difficulty::Hard => Box::new(HeuristicAi::new(Hard, fraction, seed)),
        Difficulty::Expert => Box::new(HeuristicAi::new(Expert, fraction, seed)),
        Difficulty::Balancer | Difficulty::Master => {
            Box::new(HeuristicAi::new(Balancer, fraction, seed))
        }
    }
}

/// Something that decides the next command for the fraction whose turn it is.
pub trait Ai: Send + Sync {
    fn next_command(&mut self, state: &State) -> Command;
}

/// Plays uniformly random legal commands, ending its turn after `max_actions` or
/// when it randomly decides to stop. Has its own seeded RNG so it never disturbs
/// the game's RNG stream.
#[derive(Clone, Debug)]
pub struct RandomAi {
    rng: GameRng,
    pub max_actions: u32,
    /// Probability of ending the turn early before each action.
    pub stop_chance: f64,
    actions_this_turn: u32,
    turn_key: (u32, u8),
}

impl RandomAi {
    pub fn new(seed: u64) -> Self {
        Self {
            rng: GameRng::seeded(seed),
            max_actions: 12,
            stop_chance: 0.1,
            actions_this_turn: 0,
            turn_key: (u32::MAX, 0),
        }
    }
}

impl Ai for RandomAi {
    fn next_command(&mut self, state: &State) -> Command {
        let key = (state.game.round, state.game.current_turn);
        if key != self.turn_key {
            self.turn_key = key;
            self.actions_this_turn = 0;
        }
        let mut cmds = legal_commands(state);
        cmds.retain(|&c| c != Command::EndTurn);
        if cmds.is_empty()
            || self.actions_this_turn >= self.max_actions
            || self.rng.chance(self.stop_chance)
        {
            return Command::EndTurn;
        }
        self.actions_this_turn += 1;
        cmds[self.rng.below(cmds.len())]
    }
}

/// A stand-in for the heuristic AI: currently delegates to [`RandomAi`].
pub fn stub_ai(seed: u64) -> impl Ai {
    RandomAi::new(seed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn difficulty_codes() {
        assert_eq!(Difficulty::from_code(4), Some(Difficulty::Balancer));
        assert_eq!(Difficulty::from_code(6), None);
        assert_eq!(Difficulty::Master.code(), 5);
        for c in 0..=5 {
            assert_eq!(Difficulty::from_code(c).unwrap().code(), c);
        }
    }

    #[test]
    fn make_ai_builds_every_difficulty() {
        for c in 0..=5 {
            let _ = make_ai(Difficulty::from_code(c).unwrap(), 1, 7);
        }
    }
}
