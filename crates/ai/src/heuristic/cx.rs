//! The scratch context a [`super::Brain`] plans in: a private copy of the state,
//! the AI's own RNG, and the commands applied so far.

use antiyoy_core::{Command, GameRng, State, apply};

/// Most commands one planned turn may hold (the plan is cut here, then `EndTurn`).
pub const MAX_STEPS: usize = 400;

/// Planning context for one AI turn. Commands go through [`Cx::exec`], which
/// applies them to the scratch `state` and records the accepted ones in `out`.
pub struct Cx {
    pub state: State,
    pub fraction: u8,
    pub rng: GameRng,
    pub out: Vec<Command>,
    /// Units bought so far this turn.
    pub units_built: u32,
}

impl Cx {
    pub const MAX_STEPS: usize = MAX_STEPS;

    pub fn new(state: State, fraction: u8, rng: GameRng) -> Self {
        Self {
            state,
            fraction,
            rng,
            out: Vec::new(),
            units_built: 0,
        }
    }

    /// Apply `cmd` to the scratch state; on success record it and return true.
    /// Returns false without applying once `steps() >= MAX_STEPS`, so every brain
    /// loop that stops on a failed `exec` terminates. Never pass `EndTurn`.
    pub fn exec(&mut self, cmd: Command) -> bool {
        if self.steps() >= MAX_STEPS {
            return false;
        }
        debug_assert!(cmd != Command::EndTurn);
        if apply(&mut self.state, cmd).is_ok() {
            self.out.push(cmd);
            true
        } else {
            false
        }
    }

    /// Commands recorded so far.
    pub fn steps(&self) -> usize {
        self.out.len()
    }
}
