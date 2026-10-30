//! Units (units.allium): reachability, moving, attacking, merging, purchasing,
//! plus the capture wiring that splits and merges provinces (provinces.allium
//! HexChangesFraction).

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

use crate::combat::{can_unit_attack_hex, defense_number};
use crate::command::{DeathCause, Event, RuleError, own_province_hex, pay};
use crate::hex::{Coord, Object, Unit};
use crate::province::{find_province_by_hex, merge_provinces, split_province};
use crate::rules::{MAX_STRENGTH, MOVE_LIMIT, NEUTRAL_FRACTION, TREE_CUT_REWARD, unit_price};
use crate::state::State;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MoveKind {
    /// Onto an empty friendly hex (possibly cutting a tree or clearing a grave).
    Move,
    /// Onto a friendly unit; strengths add.
    Merge,
    /// Onto a rival or neutral hex that the unit can take.
    Attack,
}

/// The move zone of the unit at `from` (Java `MoveZoneDetection`): BFS through land
/// of the unit's own fraction up to `MOVE_LIMIT` steps, plus any rival or neutral
/// hex next to that zone (within `MOVE_LIMIT` of `from`) that the unit could take.
/// Own-fraction hexes are traversable even with buildings or units on them, so the
/// zone can include hexes the unit may pass through but not stop on; use
/// [`legal_moves`] for destinations. Excludes `from`. Empty if there is no unit.
pub fn reachable_hexes(state: &State, from: Coord) -> Vec<Coord> {
    let field = &state.field;
    let Some(unit) = field.get(from).and_then(|h| h.unit) else {
        return Vec::new();
    };
    let fraction = field.hex(from).fraction;
    let mut seen = std::collections::HashSet::from([from]);
    let mut queue = VecDeque::from([(from, MOVE_LIMIT)]);
    let mut zone = Vec::new();
    while let Some((cur, steps_left)) = queue.pop_front() {
        if cur != from {
            zone.push(cur);
        }
        if field.hex(cur).fraction != fraction || steps_left == 0 {
            continue; // attack targets end the path
        }
        for n in field.adjacent(cur) {
            if !n.active || seen.contains(&n.coord) {
                continue;
            }
            if n.fraction == fraction {
                seen.insert(n.coord);
                queue.push_back((n.coord, steps_left - 1));
            } else if can_unit_attack_hex(field, unit.strength, n.coord, Some(from)) {
                seen.insert(n.coord);
                queue.push_back((n.coord, 0));
            }
        }
    }
    zone
}

/// Where the unit at `from` may actually go this turn, and what happens there.
/// Empty if the unit is missing, not ready, or not the current fraction's.
pub fn legal_moves(state: &State, from: Coord) -> Vec<(Coord, MoveKind)> {
    reachable_hexes(state, from)
        .into_iter()
        .filter_map(|to| check_move(state, from, to).ok().map(|k| (to, k)))
        .collect()
}

/// Validate a move without applying it.
pub fn check_move(state: &State, from: Coord, to: Coord) -> Result<MoveKind, RuleError> {
    let field = &state.field;
    let src = field.get(from).ok_or(RuleError::OffMap(from))?;
    let unit = src.unit.ok_or(RuleError::NoUnit(from))?;
    if src.fraction != state.game.current_turn {
        return Err(RuleError::NotYourUnit(from));
    }
    if !unit.ready {
        return Err(RuleError::UnitNotReady(from));
    }
    if from == to {
        return Err(RuleError::SameHex);
    }
    let dst = field.get(to).ok_or(RuleError::OffMap(to))?;
    if !dst.active {
        return Err(RuleError::Water(to));
    }
    if dst.fraction == src.fraction {
        if dst.contains_building() {
            return Err(RuleError::BuildingInTheWay(to));
        }
        if let Some(other) = dst.unit
            && unit.strength + other.strength > MAX_STRENGTH
        {
            return Err(RuleError::MergeTooStrong {
                strength: unit.strength + other.strength,
            });
        }
    } else if !can_unit_attack_hex(field, unit.strength, to, Some(from)) {
        return Err(RuleError::TooWeak {
            strength: unit.strength,
            defense: defense_number(field, to, Some(from)),
        });
    }
    if !reachable_hexes(state, from).contains(&to) {
        return Err(RuleError::Unreachable { from, to });
    }
    Ok(if dst.fraction != src.fraction {
        MoveKind::Attack
    } else if dst.unit.is_some() {
        MoveKind::Merge
    } else {
        MoveKind::Move
    })
}

pub(crate) fn move_unit(
    state: &mut State,
    from: Coord,
    to: Coord,
) -> Result<Vec<Event>, RuleError> {
    let kind = check_move(state, from, to)?;
    let unit = state.field.hex_mut(from).unit.take().expect("checked");
    let mut events = vec![Event::UnitMoved { from, to }];
    match kind {
        MoveKind::Move | MoveKind::Merge => {
            clear_on_entry(state, to, &mut events);
            let hex = state.field.hex_mut(to);
            hex.unit = Some(match hex.unit {
                // A merged unit is ready only if both were (the mover always was).
                Some(other) => {
                    let merged = Unit::new(unit.strength + other.strength, other.ready);
                    events.push(Event::UnitsMerged {
                        at: to,
                        strength: merged.strength,
                        ready: merged.ready,
                    });
                    merged
                }
                None => Unit::new(unit.strength, false),
            });
        }
        MoveKind::Attack => {
            capture(
                state,
                to,
                state.field.hex(from).fraction,
                Unit::new(unit.strength, false),
                &mut events,
            );
        }
    }
    Ok(events)
}

/// Validate buying a unit of `strength` on `at`; returns the paying province's index.
pub fn check_buy(state: &State, at: Coord, strength: u8) -> Result<usize, RuleError> {
    if !(1..=MAX_STRENGTH).contains(&strength) {
        return Err(RuleError::InvalidStrength(strength));
    }
    let province = own_province_hex(state, at)?;
    let hex = state.field.hex(at);
    if hex.contains_building() && hex.object != Object::Town {
        return Err(RuleError::BuildingInTheWay(at));
    }
    if let Some(other) = hex.unit
        && other.strength + strength > MAX_STRENGTH
    {
        return Err(RuleError::MergeTooStrong {
            strength: other.strength + strength,
        });
    }
    let (cost, money) = (unit_price(strength), state.provinces[province].money);
    if money < cost {
        return Err(RuleError::NotEnoughMoney { cost, money });
    }
    Ok(province)
}

/// Validate buying a unit of `strength` from the province containing `from` and
/// placing it on the adjacent enemy or neutral hex `at` (units.allium
/// PurchaseUnitByAttack); returns the paying province's index.
pub fn check_buy_attack(
    state: &State,
    from: Coord,
    at: Coord,
    strength: u8,
) -> Result<usize, RuleError> {
    if !(1..=MAX_STRENGTH).contains(&strength) {
        return Err(RuleError::InvalidStrength(strength));
    }
    let province = own_province_hex(state, from)?;
    let hex = state.field.get(at).ok_or(RuleError::OffMap(at))?;
    if !hex.active {
        return Err(RuleError::Water(at));
    }
    if hex.fraction == state.game.current_turn {
        return Err(RuleError::NotAnEnemyHex(at));
    }
    let touches = state.field.adjacent(at).any(|n| {
        state.provinces[province]
            .hexes
            .binary_search(&n.coord)
            .is_ok()
    });
    if !touches {
        return Err(RuleError::Unreachable { from, to: at });
    }
    if !can_unit_attack_hex(&state.field, strength, at, None) {
        return Err(RuleError::TooWeak {
            strength,
            defense: defense_number(&state.field, at, None),
        });
    }
    let (cost, money) = (unit_price(strength), state.provinces[province].money);
    if money < cost {
        return Err(RuleError::NotEnoughMoney { cost, money });
    }
    Ok(province)
}

pub(crate) fn buy_unit_attack(
    state: &mut State,
    from: Coord,
    at: Coord,
    strength: u8,
) -> Result<Vec<Event>, RuleError> {
    let province = check_buy_attack(state, from, at, strength)?;
    let cost = unit_price(strength);
    pay(state, province, cost)?;
    let mut events = vec![Event::UnitPurchased { at, strength, cost }];
    let fraction = state.game.current_turn;
    capture(state, at, fraction, Unit::new(strength, false), &mut events);
    Ok(events)
}

pub(crate) fn buy_unit(
    state: &mut State,
    at: Coord,
    strength: u8,
) -> Result<Vec<Event>, RuleError> {
    let province = check_buy(state, at, strength)?;
    let cost = unit_price(strength);
    pay(state, province, cost)?;
    let mut events = vec![Event::UnitPurchased { at, strength, cost }];
    clear_on_entry(state, at, &mut events);
    let hex = state.field.hex_mut(at);
    hex.unit = Some(match hex.unit {
        Some(other) => {
            let merged = Unit::new(other.strength + strength, other.ready);
            events.push(Event::UnitsMerged {
                at,
                strength: merged.strength,
                ready: merged.ready,
            });
            merged
        }
        None => Unit::new(strength, true),
    });
    Ok(events)
}

/// A unit stepping onto (or bought on) an own hex cuts a tree (+3 to that hex's
/// province) or clears a grave.
fn clear_on_entry(state: &mut State, at: Coord, events: &mut Vec<Event>) {
    let object = state.field.hex(at).object;
    if object.is_tree() {
        if let Some(p) = state.province_index_at(at) {
            state.provinces[p].money += TREE_CUT_REWARD;
        }
        events.push(Event::TreeCut {
            at,
            reward: TREE_CUT_REWARD,
        });
    } else if object == Object::Grave {
        events.push(Event::GraveCleared { at });
    } else {
        return;
    }
    state.field.hex_mut(at).object = Object::None;
}

/// `at` changes hands to `fraction` and `unit` moves in. Kills any defender,
/// destroys whatever stood there, splits the loser's province, and joins the hex
/// to the winner's neighbouring provinces and orphans.
pub(crate) fn capture(
    state: &mut State,
    at: Coord,
    fraction: u8,
    unit: Unit,
    events: &mut Vec<Event>,
) {
    let hex = state.field.hex(at);
    let old_fraction = hex.fraction;
    let old_object = hex.object;
    if let Some(defender) = hex.unit {
        events.push(Event::UnitKilled {
            at,
            strength: defender.strength,
            cause: DeathCause::Combat,
            grave: false,
        });
    }
    events.push(Event::HexCaptured {
        at,
        from_fraction: old_fraction,
        to_fraction: fraction,
    });
    {
        let hex = state.field.hex_mut(at);
        hex.fraction = fraction;
        hex.unit = Some(unit);
    }

    // Split the loser. The lost hex's object is still in place so the split can
    // tell whether the capital fell.
    if old_fraction != NEUTRAL_FRACTION
        && let Some(i) = state.province_index_at(at)
    {
        let old = state.provinces.remove(i);
        let before = snapshot_objects(state, &old.hexes);
        let fragments = split_province(&mut state.field, at, &old, &mut state.rng);
        report_object_changes(state, &before, events);
        state.provinces.extend(fragments);
    }

    if old_object != Object::None {
        state.field.hex_mut(at).object = Object::None;
        if old_object.is_building() {
            events.push(Event::BuildingDestroyed {
                at,
                object: old_object,
            });
        }
    }

    // Join the winner.
    let nearby: Vec<Coord> = state
        .field
        .adjacent(at)
        .map(|h| h.coord)
        .chain([at])
        .collect();
    let mut touched: Vec<Coord> = nearby
        .iter()
        .filter_map(|&c| find_province_by_hex(&state.provinces, c))
        .flat_map(|i| state.provinces[i].hexes.clone())
        .chain(nearby.iter().copied())
        .collect();
    touched.sort();
    touched.dedup();
    let before = snapshot_objects(state, &touched);
    if let Some(merged) = merge_provinces(&mut state.field, at, &state.provinces, &mut state.rng) {
        state
            .provinces
            .retain(|p| !p.hexes.iter().any(|&c| merged.contains(c)));
        state.provinces.push(merged);
    }
    report_object_changes(state, &before, events);
}

fn snapshot_objects(state: &State, coords: &[Coord]) -> Vec<(Coord, Object)> {
    coords
        .iter()
        .map(|&c| (c, state.field.hex(c).object))
        .collect()
}

/// Turn object changes made by province bookkeeping into events.
fn report_object_changes(state: &State, before: &[(Coord, Object)], events: &mut Vec<Event>) {
    for &(c, old) in before {
        let now = state.field.hex(c).object;
        if now == old {
            continue;
        }
        if now == Object::Town {
            events.push(Event::CapitalPlaced { at: c });
        } else if old.is_building() {
            events.push(Event::BuildingDestroyed { at: c, object: old });
        }
    }
}
