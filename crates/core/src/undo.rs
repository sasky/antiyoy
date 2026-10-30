//! Undo through whole-state snapshots. Undo reaches back to the start of the
//! current fraction's turn; ending a turn clears the history.

use crate::command::{Command, Event, RuleError, apply};
use crate::state::State;

#[derive(Clone, Debug, Default)]
pub struct UndoStack {
    snapshots: Vec<State>,
}

impl UndoStack {
    pub fn new() -> Self {
        Self::default()
    }

    /// `apply`, remembering the prior state when the command succeeds.
    pub fn apply(&mut self, state: &mut State, cmd: Command) -> Result<Vec<Event>, RuleError> {
        let before = state.clone();
        let events = apply(state, cmd)?;
        if cmd == Command::EndTurn {
            self.snapshots.clear();
        } else {
            self.snapshots.push(before);
        }
        Ok(events)
    }

    /// Restore the state before the last undoable command. Returns false if there is none.
    pub fn undo(&mut self, state: &mut State) -> bool {
        match self.snapshots.pop() {
            Some(s) => {
                *state = s;
                true
            }
            None => false,
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.snapshots.is_empty()
    }

    pub fn clear(&mut self) {
        self.snapshots.clear();
    }
}
