//! Provinces (provinces.allium): detection, capitals, split on loss, merge on gain.
//!
//! A province is a maximal connected group of 2+ land hexes of one non-neutral
//! fraction, with exactly one town (its capital) and a money pool. Provinces are
//! identified by any hex they contain; there are no stable ids.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::hex::{Coord, Field, Object};
use crate::rng::GameRng;
use crate::rules::{MINIMUM_PROVINCE_SIZE, NEUTRAL_FRACTION, STARTING_MONEY};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Province {
    pub fraction: u8,
    /// Sorted, so iteration order (and therefore RNG use) is deterministic.
    pub hexes: Vec<Coord>,
    pub money: i32,
}

impl Province {
    /// `_id` is accepted for readability at call sites that number provinces; unused.
    pub fn new(_id: u32, fraction: u8, mut hexes: Vec<Coord>, money: i32) -> Self {
        hexes.sort();
        hexes.dedup();
        Self {
            fraction,
            hexes,
            money,
        }
    }

    pub fn contains(&self, c: Coord) -> bool {
        self.hexes.binary_search(&c).is_ok()
    }

    pub fn size(&self) -> usize {
        self.hexes.len()
    }

    pub fn capital(&self, field: &Field) -> Option<Coord> {
        self.hexes
            .iter()
            .copied()
            .find(|&c| field.hex(c).object == Object::Town)
    }

    pub fn has_capital(&self, field: &Field) -> bool {
        self.capital(field).is_some()
    }
}

/// All land hexes connected to `start` through its own fraction. Marks them in
/// `visited` and skips anything already there.
pub fn flood_fill(field: &Field, start: Coord, visited: &mut HashSet<Coord>) -> Vec<Coord> {
    let fraction = field.hex(start).fraction;
    let mut result = Vec::new();
    let mut stack = vec![start];
    visited.insert(start);
    while let Some(cur) = stack.pop() {
        result.push(cur);
        for n in field.adjacent(cur) {
            if n.active && n.fraction == fraction && visited.insert(n.coord) {
                stack.push(n.coord);
            }
        }
    }
    result
}

/// Detect every province on the field, give each starting money, and place a
/// capital wherever one is missing. A lone hex forms no province and keeps whatever
/// stands on it (decision R20, Java `detectProvinces`).
pub fn detect_provinces(field: &mut Field, rng: &mut GameRng) -> Vec<Province> {
    let mut visited = HashSet::new();
    let mut provinces = Vec::new();
    let starts: Vec<Coord> = field
        .active_hexes()
        .filter(|h| !h.is_neutral())
        .map(|h| h.coord)
        .collect();
    for c in starts {
        if visited.contains(&c) {
            continue;
        }
        let group = flood_fill(field, c, &mut visited);
        if group.len() >= MINIMUM_PROVINCE_SIZE {
            let fraction = field.hex(c).fraction;
            provinces.push(Province::new(0, fraction, group, STARTING_MONEY));
        }
    }
    for p in &provinces {
        ensure_single_capital(field, p, None, rng);
    }
    provinces
}

/// Place a capital on a random hex of the province: a free hex if there is one,
/// else a hex without a unit, else any hex.
pub fn place_capital(field: &mut Field, p: &Province, rng: &mut GameRng) -> Coord {
    let pick = |pred: &dyn Fn(Coord) -> bool, rng: &mut GameRng| {
        let candidates: Vec<Coord> = p.hexes.iter().copied().filter(|&c| pred(c)).collect();
        (!candidates.is_empty()).then(|| candidates[rng.below(candidates.len())])
    };
    let at = pick(&|c| field.hex(c).is_free(), rng)
        .or_else(|| pick(&|c| field.hex(c).unit.is_none(), rng))
        .or_else(|| pick(&|_| true, rng))
        .expect("province with no hexes");
    field.hex_mut(at).object = Object::Town;
    at
}

/// Make sure the province has exactly one town: keep `preferred` if it is a town in
/// the province, else the first existing town; clear the rest. Place one if none.
/// Returns the capital and whether it was newly placed.
pub fn ensure_single_capital(
    field: &mut Field,
    p: &Province,
    preferred: Option<Coord>,
    rng: &mut GameRng,
) -> (Coord, bool) {
    let towns: Vec<Coord> = p
        .hexes
        .iter()
        .copied()
        .filter(|&c| field.hex(c).object == Object::Town)
        .collect();
    let keep = preferred
        .filter(|c| towns.contains(c))
        .or_else(|| towns.first().copied());
    match keep {
        Some(k) => {
            for t in towns.into_iter().filter(|&t| t != k) {
                field.hex_mut(t).object = Object::None;
            }
            (k, false)
        }
        None => (place_capital(field, p, rng), true),
    }
}

/// Index of the province containing `c`.
pub fn find_province_by_hex(provinces: &[Province], c: Coord) -> Option<usize> {
    provinces.iter().position(|p| p.contains(c))
}

/// Buildings on a hex that has lost its province are destroyed; trees stay.
pub fn destroy_buildings_on_orphan(field: &mut Field, c: Coord) {
    let h = field.hex_mut(c);
    if h.contains_building() {
        h.object = Object::None;
    }
}

/// Split `old` after `lost` (one of its hexes) changed fraction. Call this before
/// clearing the lost hex's object: a town still standing there means the capital
/// fell and the money is lost; otherwise the largest fragment inherits it.
/// Fragments of one hex become orphans and lose their buildings.
pub fn split_province(
    field: &mut Field,
    lost: Coord,
    old: &Province,
    rng: &mut GameRng,
) -> Vec<Province> {
    let mut visited = HashSet::from([lost]);
    let mut fragments = Vec::new();
    let starts: Vec<Coord> = field.adjacent(lost).map(|h| h.coord).collect();
    for n in starts {
        let h = field.hex(n);
        if !h.active || h.fraction != old.fraction || visited.contains(&n) {
            continue;
        }
        let group = flood_fill(field, n, &mut visited);
        if group.len() >= MINIMUM_PROVINCE_SIZE {
            fragments.push(Province::new(0, old.fraction, group, 0));
        } else {
            destroy_buildings_on_orphan(field, group[0]);
        }
    }
    let capital_lost = field.hex(lost).object == Object::Town;
    if !capital_lost && let Some(largest) = largest_index(&fragments) {
        fragments[largest].money = old.money;
    }
    for f in &fragments {
        ensure_single_capital(field, f, None, rng);
    }
    fragments
}

/// The province `gained` now belongs to: it, every touching province of its new
/// fraction, and any orphan hexes of that fraction next to it, pooled together.
/// The capital of the largest touching province survives; other towns are cleared.
/// Returns `None` if the result would be a single hex.
pub fn merge_provinces(
    field: &mut Field,
    gained: Coord,
    provinces: &[Province],
    rng: &mut GameRng,
) -> Option<Province> {
    let fraction = field.hex(gained).fraction;
    if fraction == NEUTRAL_FRACTION {
        return None;
    }
    let mut touching: Vec<usize> = Vec::new();
    let mut hexes = vec![gained];
    for n in field.adjacent(gained) {
        if !(n.active && n.fraction == fraction) {
            continue;
        }
        match find_province_by_hex(provinces, n.coord) {
            Some(i) if !touching.contains(&i) => touching.push(i),
            Some(_) => {}
            None => hexes.push(n.coord), // orphan picked up by the join
        }
    }
    let mut money = 0;
    for &i in &touching {
        money += provinces[i].money;
        hexes.extend_from_slice(&provinces[i].hexes);
    }
    if hexes.len() < MINIMUM_PROVINCE_SIZE {
        return None;
    }
    let merged = Province::new(0, fraction, hexes, money);
    let preferred = largest_of(provinces, &touching).and_then(|i| provinces[i].capital(field));
    ensure_single_capital(field, &merged, preferred, rng);
    Some(merged)
}

fn largest_index(ps: &[Province]) -> Option<usize> {
    // First of the largest, matching the TS/Java "strictly greater replaces" scan.
    (0..ps.len()).reduce(|best, i| {
        if ps[i].size() > ps[best].size() {
            i
        } else {
            best
        }
    })
}

fn largest_of(ps: &[Province], idx: &[usize]) -> Option<usize> {
    idx.iter().copied().reduce(|best, i| {
        if ps[i].size() > ps[best].size() {
            i
        } else {
            best
        }
    })
}

#[cfg(test)]
mod tests {
    //! Ported from the former TS port's province.test.ts (same cases, same expectations).
    use super::*;

    fn create_field(w: i32, h: i32) -> Field {
        Field::filled(w, h, true, NEUTRAL_FRACTION)
    }
    fn c(i1: i32, i2: i32) -> Coord {
        Coord::new(i1, i2)
    }
    fn set(f: &mut Field, at: &[(i32, i32)], fraction: u8) {
        for &(a, b) in at {
            f.hex_mut(c(a, b)).fraction = fraction;
        }
    }
    fn rng() -> GameRng {
        GameRng::seeded(1)
    }

    // Flood fill
    #[test]
    fn fills_connected_same_fraction_hexes() {
        let mut f = create_field(5, 5);
        set(&mut f, &[(2, 2), (3, 2), (2, 3)], 0);
        assert_eq!(flood_fill(&f, c(2, 2), &mut HashSet::new()).len(), 3);
    }

    #[test]
    fn stops_at_different_fraction() {
        let mut f = create_field(5, 5);
        set(&mut f, &[(2, 2)], 0);
        set(&mut f, &[(3, 2)], 1);
        assert_eq!(flood_fill(&f, c(2, 2), &mut HashSet::new()).len(), 1);
    }

    #[test]
    fn stops_at_inactive_hexes() {
        let mut f = create_field(5, 5);
        set(&mut f, &[(2, 2), (3, 2)], 0);
        f.hex_mut(c(3, 2)).active = false;
        assert_eq!(flood_fill(&f, c(2, 2), &mut HashSet::new()).len(), 1);
    }

    #[test]
    fn respects_visited_set() {
        let mut f = create_field(5, 5);
        set(&mut f, &[(2, 2), (3, 2)], 0);
        let mut visited = HashSet::from([c(3, 2)]);
        assert_eq!(flood_fill(&f, c(2, 2), &mut visited).len(), 1);
    }

    // Detection
    #[test]
    fn detects_province_of_2_plus_connected_hexes() {
        let mut f = create_field(5, 5);
        set(&mut f, &[(2, 2), (3, 2)], 0);
        let ps = detect_provinces(&mut f, &mut rng());
        assert_eq!(ps.len(), 1);
        assert_eq!(ps[0].size(), 2);
    }

    #[test]
    fn single_hex_does_not_form_province() {
        let mut f = create_field(5, 5);
        set(&mut f, &[(2, 2)], 0);
        assert!(detect_provinces(&mut f, &mut rng()).is_empty());
    }

    #[test]
    fn detects_multiple_provinces() {
        let mut f = create_field(5, 5);
        set(&mut f, &[(0, 0), (1, 0)], 0);
        set(&mut f, &[(4, 4), (3, 4)], 1);
        assert_eq!(detect_provinces(&mut f, &mut rng()).len(), 2);
    }

    #[test]
    fn disconnected_same_fraction_hexes_form_separate_provinces() {
        let mut f = create_field(5, 5);
        set(&mut f, &[(0, 0), (1, 0), (4, 4), (3, 4)], 0);
        assert_eq!(detect_provinces(&mut f, &mut rng()).len(), 2);
    }

    #[test]
    fn neutral_hexes_are_ignored() {
        let mut f = create_field(5, 5);
        assert!(detect_provinces(&mut f, &mut rng()).is_empty());
    }

    #[test]
    fn each_province_gets_starting_money() {
        let mut f = create_field(5, 5);
        set(&mut f, &[(2, 2), (3, 2)], 0);
        assert_eq!(detect_provinces(&mut f, &mut rng())[0].money, 10);
    }

    #[test]
    fn each_province_gets_a_capital() {
        let mut f = create_field(5, 5);
        set(&mut f, &[(2, 2), (3, 2)], 0);
        let ps = detect_provinces(&mut f, &mut rng());
        assert!(ps[0].has_capital(&f));
    }

    // Capital
    fn two_hex_province(f: &mut Field) -> Province {
        set(f, &[(0, 0), (1, 0)], 0);
        Province::new(0, 0, vec![c(0, 0), c(1, 0)], 10)
    }

    #[test]
    fn place_capital_sets_town_on_free_hex() {
        let mut f = create_field(5, 5);
        let p = two_hex_province(&mut f);
        place_capital(&mut f, &p, &mut rng());
        let cap = p.capital(&f).expect("capital");
        assert_eq!(f.hex(cap).object, Object::Town);
    }

    #[test]
    fn has_capital_false_when_no_town() {
        let mut f = create_field(5, 5);
        let p = two_hex_province(&mut f);
        assert!(!p.has_capital(&f));
    }

    #[test]
    fn has_capital_true_when_town_exists() {
        let mut f = create_field(5, 5);
        let p = two_hex_province(&mut f);
        f.hex_mut(c(0, 0)).object = Object::Town;
        assert!(p.has_capital(&f));
    }

    // Split
    #[test]
    fn losing_a_bridge_hex_leaves_two_orphans() {
        let mut f = create_field(5, 5);
        set(&mut f, &[(1, 2), (2, 2), (3, 2)], 0);
        let old = Province::new(0, 0, vec![c(1, 2), c(2, 2), c(3, 2)], 20);
        f.hex_mut(c(2, 2)).fraction = 1;
        assert!(split_province(&mut f, c(2, 2), &old, &mut rng()).is_empty());
    }

    #[test]
    fn losing_edge_hex_keeps_province_intact() {
        let mut f = create_field(5, 5);
        set(&mut f, &[(1, 2), (2, 2), (3, 2)], 0);
        let old = Province::new(0, 0, vec![c(1, 2), c(2, 2), c(3, 2)], 30);
        f.hex_mut(c(3, 2)).fraction = 1;
        let frags = split_province(&mut f, c(3, 2), &old, &mut rng());
        assert_eq!(frags.len(), 1);
        assert_eq!(frags[0].size(), 2);
    }

    #[test]
    fn largest_fragment_inherits_money() {
        let mut f = create_field(5, 5);
        let all = [(0, 0), (1, 0), (0, 1), (2, 2), (3, 2), (4, 2)];
        set(&mut f, &all, 0);
        let old = Province::new(0, 0, all.iter().map(|&(a, b)| c(a, b)).collect(), 50);
        f.hex_mut(c(2, 2)).fraction = 1;
        let frags = split_province(&mut f, c(2, 2), &old, &mut rng());
        let largest = frags.iter().max_by_key(|p| p.size()).unwrap();
        assert_eq!(largest.money, 50);
    }

    // Merge
    #[test]
    fn gaining_hex_between_two_provinces_merges_them() {
        let mut f = create_field(5, 5);
        set(&mut f, &[(1, 2), (3, 2)], 0);
        f.hex_mut(c(1, 2)).object = Object::Town;
        f.hex_mut(c(3, 2)).object = Object::Town;
        let pa = Province::new(0, 0, vec![c(1, 2)], 15);
        let pb = Province::new(1, 0, vec![c(3, 2)], 25);
        f.hex_mut(c(2, 2)).fraction = 0;
        let merged = merge_provinces(&mut f, c(2, 2), &[pa, pb], &mut rng()).expect("merged");
        assert_eq!(merged.money, 40);
        assert!(merged.contains(c(2, 2)));
    }

    // Orphan hex
    #[test]
    fn building_destroyed_on_orphan_hex() {
        let mut f = Field::filled(1, 1, true, 0);
        f.hex_mut(c(0, 0)).object = Object::Tower;
        destroy_buildings_on_orphan(&mut f, c(0, 0));
        assert_eq!(f.hex(c(0, 0)).object, Object::None);
    }

    #[test]
    fn tree_not_destroyed_on_orphan_hex() {
        let mut f = Field::filled(1, 1, true, 0);
        f.hex_mut(c(0, 0)).object = Object::Pine;
        destroy_buildings_on_orphan(&mut f, c(0, 0));
        assert_eq!(f.hex(c(0, 0)).object, Object::Pine);
    }

    // findProvinceByHex
    #[test]
    fn finds_province_containing_hex() {
        let p = Province::new(0, 0, vec![c(0, 0), c(1, 0)], 10);
        assert_eq!(find_province_by_hex(&[p], c(0, 0)), Some(0));
    }

    #[test]
    fn returns_none_for_hex_not_in_any_province() {
        let p = Province::new(0, 0, vec![c(0, 0), c(1, 0)], 10);
        assert_eq!(find_province_by_hex(&[p], c(2, 0)), None);
    }

    // Spec-derived extras
    #[test]
    fn losing_the_capital_loses_the_money_and_fragments_get_new_capitals() {
        // (0,2)-(1,2) | town (2,2) | (3,2)-(4,2): a straight line split in the middle.
        let mut f = create_field(5, 5);
        let all = [(0, 2), (1, 2), (2, 2), (3, 2), (4, 2)];
        set(&mut f, &all, 0);
        f.hex_mut(c(2, 2)).object = Object::Town;
        let old = Province::new(0, 0, all.iter().map(|&(a, b)| c(a, b)).collect(), 50);
        f.hex_mut(c(2, 2)).fraction = 1;
        let frags = split_province(&mut f, c(2, 2), &old, &mut rng());
        assert_eq!(frags.len(), 2);
        for p in &frags {
            assert_eq!(p.money, 0);
            assert!(p.has_capital(&f));
        }
    }

    #[test]
    fn orphan_left_by_split_loses_its_tower() {
        let mut f = create_field(5, 5);
        set(&mut f, &[(1, 2), (2, 2), (3, 2)], 0);
        f.hex_mut(c(1, 2)).object = Object::Tower;
        let old = Province::new(0, 0, vec![c(1, 2), c(2, 2), c(3, 2)], 20);
        f.hex_mut(c(2, 2)).fraction = 1;
        split_province(&mut f, c(2, 2), &old, &mut rng());
        assert_eq!(f.hex(c(1, 2)).object, Object::None);
    }

    #[test]
    fn merge_keeps_one_capital_from_the_largest_province() {
        let mut f = create_field(5, 5);
        set(&mut f, &[(0, 2), (1, 2), (3, 2)], 0);
        f.hex_mut(c(0, 2)).object = Object::Town;
        f.hex_mut(c(3, 2)).object = Object::Town;
        let big = Province::new(0, 0, vec![c(0, 2), c(1, 2)], 5);
        let small = Province::new(0, 0, vec![c(3, 2)], 7);
        f.hex_mut(c(2, 2)).fraction = 0;
        let merged = merge_provinces(&mut f, c(2, 2), &[small, big], &mut rng()).unwrap();
        assert_eq!(merged.capital(&f), Some(c(0, 2)));
        assert_eq!(f.hex(c(3, 2)).object, Object::None);
        assert_eq!(merged.money, 12);
    }

    #[test]
    fn merge_picks_up_adjacent_orphans() {
        let mut f = create_field(5, 5);
        set(&mut f, &[(0, 2), (1, 2), (3, 2)], 0); // (3,2) is an orphan
        f.hex_mut(c(0, 2)).object = Object::Town;
        let p = Province::new(0, 0, vec![c(0, 2), c(1, 2)], 5);
        f.hex_mut(c(2, 2)).fraction = 0;
        let merged = merge_provinces(&mut f, c(2, 2), &[p], &mut rng()).unwrap();
        assert_eq!(merged.size(), 4);
        assert!(merged.contains(c(3, 2)));
    }
}
