//! Antiyoy rules engine (Generic ruleset), ported from `web/specs/*.allium`.
//!
//! Pure and deterministic: no engine or web dependencies, all randomness through
//! the [`GameRng`] in the state. Everything that changes the game goes through
//! [`apply`]; readers (renderer, HUD, AI) use the query functions and the state.

pub mod buildings;
pub mod combat;
pub mod command;
pub mod economy;
pub mod hex;
pub mod invariants;
pub mod province;
pub mod rng;
pub mod rules;
pub mod state;
pub mod trees;
pub mod turns;
pub mod undo;
pub mod units;

pub use command::{Command, DeathCause, Event, RuleError, apply, check, legal_commands};
pub use hex::{Coord, Dir, Field, Hex, Object, Unit};
pub use province::Province;
pub use rng::GameRng;
pub use state::{Game, GameStatus, State};
pub use turns::start;
pub use undo::UndoStack;
pub use units::{MoveKind, legal_moves, reachable_hexes};

/// Build a state from a prepared field: detects provinces (placing missing capitals
/// with the seeded RNG) and gives each the starting money. Does not start the game;
/// call [`start`] for that.
pub fn new_state(mut field: Field, fractions_quantity: u8, seed: u64) -> State {
    let mut rng = GameRng::seeded(seed);
    let provinces = province::detect_provinces(&mut field, &mut rng);
    State {
        field,
        provinces,
        game: Game::new(fractions_quantity),
        rng,
    }
}
