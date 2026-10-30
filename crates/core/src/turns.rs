//! Turn lifecycle (turns.allium, economy.allium): turn-start phases, end turn,
//! win/lose and turn rotation.

use crate::command::{DeathCause, Event};
use crate::economy::province_profit;
use crate::hex::{Coord, Object};
use crate::rules::{NEUTRAL_FRACTION, PLAYER_FRACTION};
use crate::state::{GameStatus, State};
use crate::{province, trees};

/// Start the game: run the opening fraction's turn-start phases, so its units are
/// ready and its first income is in before it acts.
pub fn start(state: &mut State) -> Vec<Event> {
    turn_start(state, state.game.current_turn)
}

/// Phases 1–5 of a fraction's turn, in spec order.
pub fn turn_start(state: &mut State, fraction: u8) -> Vec<Event> {
    let mut events = vec![Event::TurnStarted {
        fraction,
        round: state.game.round,
    }];

    // 1. Trees spread once per round, at the start of player 0's turn.
    if fraction == PLAYER_FRACTION {
        events.extend(trees::expansion_phase(state));
    }

    // 2. Ready this fraction's units.
    for hex in state.field.iter_mut() {
        if hex.active
            && hex.fraction == fraction
            && let Some(u) = hex.unit.as_mut()
        {
            u.ready = true;
        }
    }

    // 3. Graves become trees.
    events.extend(trees::graves_to_trees(state, fraction));

    // 4. Income and upkeep.
    for i in 0..state.provinces.len() {
        if state.provinces[i].fraction != fraction {
            continue;
        }
        let profit = province_profit(&state.field, &state.provinces[i]);
        let p = &mut state.provinces[i];
        p.money += profit;
        events.push(Event::Income {
            capital: p.capital(&state.field),
            profit,
            money: p.money,
        });
    }

    // 5a. Bankruptcy: money below zero resets to 0 and every unit in the province dies.
    for i in 0..state.provinces.len() {
        let p = &state.provinces[i];
        if p.fraction != fraction || p.money >= 0 {
            continue;
        }
        events.push(Event::Bankrupt {
            capital: p.capital(&state.field),
        });
        let hexes = p.hexes.clone();
        state.provinces[i].money = 0;
        for c in hexes {
            kill_to_grave(state, c, DeathCause::Bankruptcy, &mut events);
        }
    }

    // 5b. Starvation: a unit with no friendly land around it dies.
    let alone: Vec<Coord> = state
        .field
        .active_hexes()
        .filter(|h| h.fraction == fraction && h.unit.is_some())
        .map(|h| h.coord)
        .filter(|&c| state.field.friendly_neighbours(c).next().is_none())
        .collect();
    for c in alone {
        kill_to_grave(state, c, DeathCause::Starvation, &mut events);
    }

    // A unit that died on its town (units may be bought onto the town) left a grave
    // there; PlaceCapital re-founds the capital elsewhere.
    for i in 0..state.provinces.len() {
        if state.provinces[i].fraction == fraction && !state.provinces[i].has_capital(&state.field)
        {
            let p = state.provinces[i].clone();
            let (at, _) =
                province::ensure_single_capital(&mut state.field, &p, None, &mut state.rng);
            events.push(Event::CapitalPlaced { at });
        }
    }

    events
}

fn kill_to_grave(state: &mut State, at: Coord, cause: DeathCause, events: &mut Vec<Event>) {
    let hex = state.field.hex_mut(at);
    if let Some(u) = hex.unit.take() {
        hex.object = Object::Grave;
        events.push(Event::UnitKilled {
            at,
            strength: u.strength,
            cause,
            grave: true,
        });
    }
}

/// Phase 7: unready the current fraction's units, decide win/lose, otherwise pass
/// the turn on and run the next fraction's turn start.
pub fn end_turn(state: &mut State) -> Vec<Event> {
    let fraction = state.game.current_turn;
    for hex in state.field.iter_mut() {
        if hex.fraction == fraction
            && let Some(u) = hex.unit.as_mut()
        {
            u.ready = false;
        }
    }
    let mut events = vec![Event::TurnEnded { fraction }];

    let player_alive = state.has_province(PLAYER_FRACTION);
    let enemies_alive = state
        .alive_fractions()
        .iter()
        .any(|&f| f != PLAYER_FRACTION);
    let status = if !player_alive {
        GameStatus::Lost
    } else if !enemies_alive {
        GameStatus::Won
    } else {
        GameStatus::Playing
    };
    if status != GameStatus::Playing {
        state.game.status = status;
        events.push(Event::GameOver { status });
        return events;
    }

    let next = next_turn(state, fraction);
    if next <= fraction {
        state.game.round += 1;
    }
    state.game.current_turn = next;
    events.extend(turn_start(state, next));
    events
}

/// The next fraction after `current` in 0..fractions_quantity order, skipping
/// neutral and eliminated fractions (those without a province).
pub fn next_turn(state: &State, current: u8) -> u8 {
    let q = state.game.fractions_quantity.max(1);
    (1..=q)
        .map(|k| (current + k) % q)
        .find(|&f| f != NEUTRAL_FRACTION && state.has_province(f))
        .unwrap_or(current)
}
