//! Difficulty ladder report (non-gating): every ordered pair of difficulties plays
//! level 37 (Java 71, the old level 1) over several seeds, fraction 1 against
//! fraction 2 (fraction 0 is an Easy bystander). Prints a win-rate matrix; asserts
//! nothing about who wins.
//!
//! `cargo test -p antiyoy-ai --release --test ladder -- --ignored --nocapture`

use antiyoy_ai::{Ai, Difficulty, make_ai};
use antiyoy_core::{GameStatus, apply, invariants, start};
use antiyoy_levels::{bundled, load_level};

const ROUNDS: u32 = 300;
const SEEDS: u64 = 10;

/// Winner (1 or 2), or None for a draw (both alive at `ROUNDS` with equal hex counts, or both gone; fraction 0 is never consulted).
fn game(row: Difficulty, col: Difficulty, seed: u64) -> (Option<u8>, [usize; 3]) {
    let mut state = load_level(&bundled(37).unwrap(), seed);
    start(&mut state);
    let mut ais: Vec<Box<dyn Ai + Send + Sync>> = vec![
        make_ai(Difficulty::Easy, 0, seed),
        make_ai(row, 1, seed ^ 0x11),
        make_ai(col, 2, seed ^ 0x22),
    ];
    while state.game.status == GameStatus::Playing && state.game.round < ROUNDS {
        let cmd = ais[state.game.current_turn as usize].next_command(&state);
        apply(&mut state, cmd).expect("legal");
    }
    invariants::check(&state).expect("invariants");
    let mut hexes = [0usize; 3];
    for h in state.field.iter() {
        if (h.fraction as usize) < 3 {
            hexes[h.fraction as usize] += 1;
        }
    }
    let alive = state.alive_fractions();
    let a1 = alive.contains(&1);
    let a2 = alive.contains(&2);
    let w = match (a1, a2) {
        (true, false) => Some(1),
        (false, true) => Some(2),
        // Both alive at the round cap: whoever holds more hexes.
        (true, true) if hexes[1] != hexes[2] => Some(if hexes[1] > hexes[2] { 1 } else { 2 }),
        _ => None,
    };
    (w, hexes)
}

#[test]
#[ignore]
fn difficulty_ladder_report() {
    use Difficulty::*;
    let ds = [Easy, Normal, Hard, Expert, Balancer];
    println!("row (fraction 1) wins / col wins / draws, {SEEDS} seeds, {ROUNDS} rounds");
    for &r in &ds {
        let mut line = format!("{r:>9?}:");
        for &c in &ds {
            let (mut rw, mut cw, mut dr) = (0, 0, 0);
            for seed in 1..=SEEDS {
                match game(r, c, seed).0 {
                    Some(1) => rw += 1,
                    Some(_) => cw += 1,
                    None => dr += 1,
                }
            }
            line += &format!("  {rw:>2}/{cw:>2}/{dr:>2}");
        }
        println!("{line}");
    }
}
