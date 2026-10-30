//! Every `invariant` block from web/specs/*.allium, as a runtime check, plus a few
//! consistency checks the state model relies on (marked "model").

use std::collections::HashSet;

use crate::hex::{Coord, Object};
use crate::province::flood_fill;
use crate::rules::{MAX_FRACTIONS, MAX_STRENGTH, MINIMUM_PROVINCE_SIZE, NEUTRAL_FRACTION};
use crate::state::State;

/// Returns every violated invariant, or `Ok` if all hold.
pub fn check(state: &State) -> Result<(), Vec<String>> {
    let mut v = Vec::new();
    let f = &state.field;

    // hex-grid: HexFractionRange
    for h in f.active_hexes() {
        if h.fraction >= MAX_FRACTIONS {
            v.push(format!(
                "HexFractionRange: {:?} has fraction {}",
                h.coord, h.fraction
            ));
        }
    }
    // hex-grid: HexCoordinatesUnique (the grid stores one hex per cell; check each
    // cell knows its own coordinate)
    let mut seen = HashSet::new();
    for h in f.iter() {
        if !seen.insert(h.coord) || f.get(h.coord).map(|g| g.coord) != Some(h.coord) {
            v.push(format!("HexCoordinatesUnique: {:?}", h.coord));
        }
    }
    // units: UnitStrengthRange; OneUnitPerHex holds by construction (Option<Unit>).
    for h in f.iter() {
        if let Some(u) = h.unit {
            if !(1..=MAX_STRENGTH).contains(&u.strength) {
                v.push(format!(
                    "UnitStrengthRange: {:?} strength {}",
                    h.coord, u.strength
                ));
            }
            // model: units stand only on owned land
            if !h.is_owned() {
                v.push(format!("model: unit on water/neutral hex {:?}", h.coord));
            }
        }
    }

    let mut owner: HashSet<Coord> = HashSet::new();
    for (i, p) in state.provinces.iter().enumerate() {
        // provinces: ProvinceMinimumSize
        if p.size() < MINIMUM_PROVINCE_SIZE {
            v.push(format!(
                "ProvinceMinimumSize: province {i} has {} hexes",
                p.size()
            ));
        }
        // model: hexes belong to the province's fraction, no neutral provinces, no overlap
        if p.fraction == NEUTRAL_FRACTION {
            v.push(format!("model: neutral province {i}"));
        }
        for &c in &p.hexes {
            match f.land(c) {
                Some(h) if h.fraction == p.fraction => {}
                _ => v.push(format!(
                    "model: province {i} holds {c:?} of another fraction/water"
                )),
            }
            if !owner.insert(c) {
                v.push(format!("model: {c:?} in two provinces"));
            }
        }
        if p.hexes.is_empty() {
            continue;
        }
        // provinces: ProvinceConnected
        let reach: HashSet<Coord> = flood_fill(f, p.hexes[0], &mut HashSet::new())
            .into_iter()
            .collect();
        if p.hexes.iter().any(|c| !reach.contains(c)) {
            v.push(format!("ProvinceConnected: province {i} is not connected"));
        }
        // provinces: ProvinceMaximal
        for &c in &p.hexes {
            for n in f.adjacent(c) {
                if n.active && n.fraction == p.fraction && !p.contains(n.coord) {
                    v.push(format!(
                        "ProvinceMaximal: {:?} next to province {i} but outside it",
                        n.coord
                    ));
                }
            }
        }
        // provinces: OneCapitalPerProvince
        let towns = p
            .hexes
            .iter()
            .filter(|&&c| f.hex(c).object == Object::Town)
            .count();
        if towns != 1 {
            v.push(format!(
                "OneCapitalPerProvince: province {i} has {towns} towns"
            ));
        }
        // model: money never stays negative after a command (bankruptcy resets it)
        if p.money < 0 {
            v.push(format!("model: province {i} has money {}", p.money));
        }
    }
    // model: every owned group of 2+ hexes is a province (detection is complete)
    let mut visited = HashSet::new();
    for h in f.active_hexes().filter(|h| !h.is_neutral()) {
        if visited.contains(&h.coord) {
            continue;
        }
        let group = flood_fill(f, h.coord, &mut visited);
        if group.len() >= MINIMUM_PROVINCE_SIZE && !owner.contains(&h.coord) {
            v.push(format!(
                "model: group at {:?} ({} hexes) has no province",
                h.coord,
                group.len()
            ));
        }
        // provinces: OrphanHex — no buildings on an owned hex outside any province
        if group.len() < MINIMUM_PROVINCE_SIZE && h.contains_building() {
            v.push(format!(
                "OrphanHex: building {:?} on orphan {:?}",
                h.object, h.coord
            ));
        }
    }

    if v.is_empty() { Ok(()) } else { Err(v) }
}
