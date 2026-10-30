//! AI players over `antiyoy-core`. Every AI only reads the state and issues
//! `Command`s through `antiyoy_core::apply`, like a human player.
//!
//! For now there is only [`RandomAi`] (random legal moves), used by the headless
//! simulation; the heuristic AI comes later.

use antiyoy_core::{Command, GameRng, State, legal_commands};

/// Something that decides the next command for the fraction whose turn it is.
pub trait Ai {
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
