//! Every `invariant` block from specs/*.allium, as a runtime check, plus a few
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
    // model: the field holds width × height hexes (a corrupt save may not); every check
    // below indexes it, so a wrong size is the only message
    let cells = usize::try_from(f.width)
        .ok()
        .zip(usize::try_from(f.height).ok())
        .and_then(|(w, h)| w.checked_mul(h));
    let held = f.iter().count();
    if cells != Some(held) {
        return Err(vec![format!(
            "model: field holds {held} hexes, not {} × {}",
            f.width, f.height
        )]);
    }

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
    // cell knows its own coordinate). A hex off its cell (a corrupt save) ends the
    // check here: the checks below seed flood fills on `h.coord`, which would panic.
    let mut seen = HashSet::new();
    let mut misplaced = false;
    for h in f.iter() {
        if !seen.insert(h.coord) || f.get(h.coord).map(|g| g.coord) != Some(h.coord) {
            v.push(format!("HexCoordinatesUnique: {:?}", h.coord));
            misplaced = true;
        }
    }
    if misplaced {
        return Err(v);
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
        // model: every province hex lies on the board (a corrupt save may not); the
        // connectivity and town checks below index the field, so they skip a province
        // with one off it
        let mut on_board = true;
        for &c in &p.hexes {
            if !f.in_bounds(c) {
                v.push(format!("model: {c:?} is off the board"));
                on_board = false;
                continue;
            }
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
        // model: money never stays negative after a command (bankruptcy resets it)
        if p.money < 0 {
            v.push(format!("model: province {i} has money {}", p.money));
        }
        if p.hexes.is_empty() || !on_board {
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
    }
    // provinces: no lone-hex check (the former OrphanHex rule, decision R20). A building
    // authored on a lone hex stays; only a split clears the hex it leaves alone
    // (`split_province`), and the state alone cannot tell the two apart.

    if v.is_empty() { Ok(()) } else { Err(v) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hex::Field;
    use crate::{new_state, start};

    /// A started two-fraction state: fraction 0 holds the left half of a 6 × 4 field,
    /// fraction 1 the right (each province gets a capital from `detect_provinces`).
    fn started() -> State {
        let mut field = Field::filled(6, 4, true, NEUTRAL_FRACTION);
        for h in field.iter_mut() {
            h.fraction = if h.coord.i1 < 3 { 0 } else { 1 };
        }
        let mut s = new_state(field, 2, 1);
        start(&mut s);
        check(&s).expect("the test state is valid");
        s
    }

    /// A corrupt save can hold a province hex off the board (M4 final review): `check`
    /// names it ("model: … is off the board") and skips that province's town and
    /// connectivity checks, which index the field, instead of panicking.
    #[test]
    fn check_rejects_out_of_range_coordinates() {
        let mut s = started();
        let off = Coord::new(s.field.width + 3, -2);
        // The province's first hex: the flood-fill seed of `ProvinceConnected`.
        s.provinces[0].hexes[0] = off;
        let errors = check(&s).expect_err("an off-board hex is invalid");
        let want = format!("model: {off:?} is off the board");
        assert!(errors.contains(&want), "{errors:?}");
    }

    /// A corrupt save can hold a hex whose own `coord` is off the board (M6 final
    /// review): `check` names it (`HexCoordinatesUnique`) and stops there, before the
    /// ownership flood fill seeds on that coordinate and panics.
    #[test]
    fn check_rejects_a_hex_whose_coord_is_not_its_cell() {
        let json = serde_json::to_string(&started()).unwrap();
        let mut s: State = serde_json::from_str(&json).unwrap();
        let off = Coord::new(99, 99);
        s.field.iter_mut().next().unwrap().coord = off;
        let errors = check(&s).expect_err("a hex off its cell is invalid");
        let want = format!("HexCoordinatesUnique: {off:?}");
        assert!(errors.contains(&want), "{errors:?}");
    }

    /// A corrupt save can also hold a field whose hex list does not match its size:
    /// `check` refuses it with one message before it indexes anything (a negative or
    /// overflowing size included).
    #[test]
    fn check_rejects_a_field_of_the_wrong_size() {
        let s = started();
        for (width, height) in [(7, 4), (6, 3), (-6, -4), (6, -4), (i32::MAX, 3)] {
            let mut bad = s.clone();
            bad.field.width = width;
            bad.field.height = height;
            let errors = check(&bad).expect_err("a field of the wrong size is invalid");
            let want = format!("model: field holds 24 hexes, not {width} × {height}");
            assert_eq!(errors, [want]);
        }
    }
}
