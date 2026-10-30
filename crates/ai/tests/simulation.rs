//! Headless simulation: random-legal-move AIs play level 1 for up to 200 rounds
//! under fixed seeds, and every `invariant` from web/specs/*.allium (plus the
//! model checks in `invariants::check`) is asserted after every command.
//!
//! Run in release for speed: `cargo test -p antiyoy-ai --release --test simulation`.

use antiyoy_ai::{Ai, RandomAi};
use antiyoy_core::{Command, Event, GameStatus, State, UndoStack, apply, invariants, start};
use antiyoy_levels::{bundled, load_level};

const ROUNDS: u32 = 200;
const SEEDS: [u64; 6] = [1, 2, 3, 42, 1234, 0xA11E];

struct Outcome {
    state: State,
    commands: usize,
    captures: usize,
    deaths: usize,
}

fn check(state: &State, ctx: &str) {
    if let Err(v) = invariants::check(state) {
        panic!("invariants broken after {ctx}:\n  {}", v.join("\n  "));
    }
}

fn play(seed: u64) -> Outcome {
    let mut state = load_level(&bundled(1).unwrap(), seed);
    check(&state, "load");
    start(&mut state);
    check(&state, "start");
    let mut ai = RandomAi::new(seed ^ 0x5EED);
    let (mut commands, mut captures, mut deaths) = (0, 0, 0);
    while state.game.status == GameStatus::Playing && state.game.round < ROUNDS {
        let cmd = ai.next_command(&state);
        let events = apply(&mut state, cmd)
            .unwrap_or_else(|e| panic!("seed {seed}: legal command {cmd:?} rejected: {e}"));
        commands += 1;
        captures += events
            .iter()
            .filter(|e| matches!(e, Event::HexCaptured { .. }))
            .count();
        deaths += events
            .iter()
            .filter(|e| matches!(e, Event::UnitKilled { .. }))
            .count();
        check(&state, &format!("seed {seed}, command #{commands} {cmd:?}"));
    }
    Outcome {
        state,
        commands,
        captures,
        deaths,
    }
}

#[test]
fn random_play_keeps_every_invariant() {
    for seed in SEEDS {
        let o = play(seed);
        println!(
            "seed {seed:>6}: {:>5} commands, round {:>3}, status {:?}, {} captures, {} deaths, alive {:?}",
            o.commands,
            o.state.game.round,
            o.state.game.status,
            o.captures,
            o.deaths,
            o.state.alive_fractions()
        );
        assert!(o.commands > 100, "seed {seed}: the game barely ran");
        assert!(o.captures > 0, "seed {seed}: nobody ever captured a hex");
    }
}

#[test]
fn same_seed_replays_identically() {
    let a = play(7).state;
    let b = play(7).state;
    assert_eq!(a, b);
}

#[test]
fn serde_round_trip_mid_game() {
    let state = play(3).state;
    let json = serde_json::to_string(&state).unwrap();
    let back: State = serde_json::from_str(&json).unwrap();
    assert_eq!(state, back);
}

#[test]
fn rejected_commands_leave_the_state_untouched() {
    let mut state = load_level(&bundled(1).unwrap(), 9);
    start(&mut state);
    let before = state.clone();
    let field = state.field.clone();
    // Throw every conceivable command at the state; failures must be no-ops.
    for h in field.iter() {
        for cmd in [
            Command::BuyUnit {
                at: h.coord,
                strength: 4,
            },
            Command::BuildStrongTower { at: h.coord },
            Command::BuildFarm { at: h.coord },
            Command::Move {
                from: h.coord,
                to: h.coord,
            },
        ] {
            let snapshot = state.clone();
            if apply(&mut state, cmd).is_err() {
                assert_eq!(state, snapshot, "{cmd:?} failed but changed the state");
            } else {
                state = before.clone();
            }
        }
    }
}

#[test]
fn undo_restores_snapshots_within_a_turn() {
    let mut state = load_level(&bundled(1).unwrap(), 5);
    start(&mut state);
    let mut undo = UndoStack::new();
    let mut ai = RandomAi::new(11);
    let mut history = vec![state.clone()];
    for _ in 0..8 {
        let cmd = ai.next_command(&state);
        if cmd == Command::EndTurn {
            break;
        }
        undo.apply(&mut state, cmd).unwrap();
        history.push(state.clone());
    }
    history.pop();
    while undo.undo(&mut state) {
        assert_eq!(state, history.pop().unwrap());
    }
    assert!(history.is_empty());
    undo.apply(&mut state, Command::EndTurn).unwrap();
    assert!(!undo.can_undo(), "end turn clears the undo history");
}
