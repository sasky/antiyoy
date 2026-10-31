//! Headless simulation: random-legal-move AIs play level 37 (Java 71, the old
//! level 1) for up to 200 rounds under fixed seeds, and every `invariant` from
//! specs/*.allium (plus the model checks in `invariants::check`) is asserted after
//! every command.
//!
//! Run in release for speed: `cargo test -p antiyoy-ai --release --test simulation`.

use antiyoy_ai::heuristic::{Balancer, HeuristicAi};
use antiyoy_ai::{Ai, Difficulty, RandomAi, make_ai};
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
    let mut ai = RandomAi::new(seed ^ 0x5EED);
    run(seed, ROUNDS, |_, state| ai.next_command(state))
}

/// `ais[f]` plays fraction `f` (the human seat included).
fn play_with(ais: &mut [Box<dyn Ai + Send + Sync>], seed: u64, rounds: u32) -> Outcome {
    run(seed, rounds, |f, state| ais[f as usize].next_command(state))
}

fn run(seed: u64, rounds: u32, mut next: impl FnMut(u8, &State) -> Command) -> Outcome {
    let mut state = load_level(&bundled(37).unwrap(), seed);
    check(&state, "load");
    start(&mut state);
    check(&state, "start");
    let (mut commands, mut captures, mut deaths) = (0, 0, 0);
    while state.game.status == GameStatus::Playing && state.game.round < rounds {
        let cmd = next(state.game.current_turn, &state);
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
    let mut state = load_level(&bundled(37).unwrap(), 9);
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
    let mut state = load_level(&bundled(37).unwrap(), 5);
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

fn heuristic_ais(d: Difficulty, seed: u64) -> Vec<Box<dyn Ai + Send + Sync>> {
    (0..3u8)
        .map(|f| make_ai(d, f, seed ^ 0xA1 ^ ((f as u64) << 16)))
        .collect()
}

/// Debug builds are ~10x slower, so plain `cargo test` plays one seed for 30 rounds;
/// release plays the full 3 seeds x 200 rounds.
fn heuristic_scale() -> (&'static [u64], u32) {
    if cfg!(debug_assertions) {
        (&[1], 30)
    } else {
        (&[1, 2, 42], ROUNDS)
    }
}

#[test]
fn heuristic_play_keeps_every_invariant() {
    use Difficulty::*;
    let (seeds, rounds) = heuristic_scale();
    for d in [Easy, Normal, Hard, Expert, Balancer] {
        for &seed in seeds {
            let o = play_with(&mut heuristic_ais(d, seed), seed, rounds);
            println!(
                "{d:?} seed {seed:>3}: {:>5} commands, round {:>3}, status {:?}, {} captures, {} deaths, alive {:?}",
                o.commands,
                o.state.game.round,
                o.state.game.status,
                o.captures,
                o.deaths,
                o.state.alive_fractions()
            );
            assert!(o.commands > 100, "{d:?} seed {seed}: the game barely ran");
            assert!(o.captures > 0, "{d:?} seed {seed}: nobody captured a hex");
        }
    }
}

#[test]
fn heuristic_same_seed_replays_identically() {
    let (_, rounds) = heuristic_scale();
    let a = play_with(&mut heuristic_ais(Difficulty::Balancer, 7), 7, rounds).state;
    let b = play_with(&mut heuristic_ais(Difficulty::Balancer, 7), 7, rounds).state;
    assert_eq!(a, b);
}

/// Spec M5: planning one AI turn on the dev level takes < 100 ms (release).
#[test]
fn ai_turn_planning_budget() {
    let seed = 11;
    let mut state = load_level(&bundled(37).unwrap(), seed);
    start(&mut state);
    let mut ais: Vec<_> = (0..3u8)
        .map(|f| HeuristicAi::new(Balancer, f, seed ^ ((f as u64) << 16)))
        .collect();
    let mut times = Vec::new();
    let mut last_key = (u32::MAX, 0);
    while times.len() < 50 && state.game.status == GameStatus::Playing {
        let f = state.game.current_turn as usize;
        let key = (state.game.round, state.game.current_turn);
        let cmd = if key != last_key {
            last_key = key;
            let t = std::time::Instant::now();
            let c = ais[f].next_command(&state);
            let dt = t.elapsed();
            assert!(ais[f].plan_len() > 0 || c == Command::EndTurn);
            times.push(dt);
            c
        } else {
            ais[f].next_command(&state)
        };
        apply(&mut state, cmd).unwrap();
    }
    assert!(times.len() >= 50, "game ended after {} turns", times.len());
    let max = times.iter().max().unwrap();
    let mean = times.iter().sum::<std::time::Duration>() / times.len() as u32;
    println!(
        "planning over {} turns: max {max:?}, mean {mean:?}",
        times.len()
    );
    if !cfg!(debug_assertions) {
        assert!(max.as_millis() < 100, "planning took {max:?}");
    }
}
