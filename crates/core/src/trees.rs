//! Natural tree spread and graves turning into trees (trees.allium).

use crate::command::Event;
use crate::hex::{Coord, Object};
use crate::rules::{PALM_SPAWN_CHANCE, PINE_MIN_NEIGHBOURS, PINE_SPAWN_CHANCE};
use crate::state::State;

/// One expansion step. Candidates are judged against the field as it stood at the
/// start of the phase (palms first, then pines, each in field order, rolling the RNG
/// only for hexes that meet every other condition), so a new tree never spreads in
/// the phase it appeared. Afterwards every blocked tree is unblocked.
pub fn expansion_phase(state: &mut State) -> Vec<Event> {
    let field = &state.field;
    let free: Vec<Coord> = field
        .active_hexes()
        .filter(|h| h.is_free())
        .map(|h| h.coord)
        .collect();
    let ready_nearby = |c: Coord, kind: Object| {
        field
            .adjacent(c)
            .any(|n| n.object == kind && !n.block_from_expanding)
    };

    let mut palms = Vec::new();
    for &c in &free {
        if field.is_near_water(c)
            && ready_nearby(c, Object::Palm)
            && state.rng.chance(PALM_SPAWN_CHANCE)
        {
            palms.push(c);
        }
    }
    let mut pines = Vec::new();
    for &c in &free {
        let trees_nearby = field.adjacent(c).filter(|n| n.contains_tree()).count();
        if trees_nearby >= PINE_MIN_NEIGHBOURS
            && ready_nearby(c, Object::Pine)
            && state.rng.chance(PINE_SPAWN_CHANCE)
        {
            pines.push(c);
        }
    }

    // A hex that qualifies for both gets a pine: Java spawns palms, then pines over them.
    palms.retain(|c| !pines.contains(c));
    let mut events = Vec::new();
    for (list, object) in [(palms, Object::Palm), (pines, Object::Pine)] {
        for c in list {
            let hex = state.field.hex_mut(c);
            hex.object = object;
            hex.block_from_expanding = true;
            events.push(Event::TreeSpawned { at: c, object });
        }
    }
    for hex in state.field.iter_mut() {
        if hex.contains_tree() {
            hex.block_from_expanding = false;
        }
    }
    events
}

/// Every grave on `fraction`'s hexes becomes a tree (palm by water, else pine), run at
/// that fraction's turn start (Java `FieldManager.transformGraves`; R12). Graves of other
/// fractions are left alone. Trees grown from graves are blocked from spreading until the
/// next expansion phase has run (Java).
pub fn graves_to_trees(state: &mut State, fraction: u8) -> Vec<Event> {
    let graves: Vec<Coord> = state
        .field
        .active_hexes()
        .filter(|h| h.object == Object::Grave && h.fraction == fraction)
        .map(|h| h.coord)
        .collect();
    graves
        .into_iter()
        .map(|c| {
            let object = crate::buildings::tree_for(state, c);
            let hex = state.field.hex_mut(c);
            hex.object = object;
            hex.block_from_expanding = true;
            Event::GraveBecameTree { at: c, object }
        })
        .collect()
}
