//! Hex grid (hex-grid.allium).
//!
//! Flat-top hexes in axial coordinates: `i1` = r (+r is north), `i2` = q.
//! World position (1 unit = hex circumradius): x = 1.5·q, north = √3·(r + q/2),
//! matching `android/.../gameplay/Hex.java`. The field is a full `width × height`
//! grid indexed `[i1][i2]`; cells not in the level are inactive (water), and
//! anything off the grid also counts as water.

use serde::{Deserialize, Serialize};

use crate::rules::NEUTRAL_FRACTION;

/// The six neighbour directions, in the order the TS port and Java original use.
/// Light Tent face `i` sits over neighbour `i`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Dir {
    N = 0,
    NE = 1,
    SE = 2,
    S = 3,
    SW = 4,
    NW = 5,
}

impl Dir {
    pub const ALL: [Dir; 6] = [Dir::N, Dir::NE, Dir::SE, Dir::S, Dir::SW, Dir::NW];

    /// (Δi1, Δi2) for this direction.
    pub const fn offset(self) -> (i32, i32) {
        match self {
            Dir::N => (1, 0),
            Dir::NE => (0, 1),
            Dir::SE => (-1, 1),
            Dir::S => (-1, 0),
            Dir::SW => (0, -1),
            Dir::NW => (1, -1),
        }
    }

    pub const fn index(self) -> usize {
        self as usize
    }

    pub const fn opposite(self) -> Dir {
        Dir::ALL[(self as usize + 3) % 6]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Coord {
    pub i1: i32,
    pub i2: i32,
}

impl Coord {
    pub const fn new(i1: i32, i2: i32) -> Self {
        Self { i1, i2 }
    }

    pub const fn step(self, dir: Dir) -> Coord {
        let (d1, d2) = dir.offset();
        Coord::new(self.i1 + d1, self.i2 + d2)
    }

    /// World-space centre: (east, north) in hex-circumradius units.
    pub fn world_position(self) -> (f32, f32) {
        let r = self.i1 as f32;
        let q = self.i2 as f32;
        (1.5 * q, 3f32.sqrt() * (r + q / 2.0))
    }

    /// Hex distance in axial coordinates.
    pub fn distance(self, other: Coord) -> u32 {
        let dr = self.i1 - other.i1;
        let dq = self.i2 - other.i2;
        ((dr.abs() + dq.abs() + (dr + dq).abs()) / 2) as u32
    }
}

/// What occupies a hex besides a unit. Serialised with the TS/JSON names.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Object {
    #[default]
    None,
    Pine,
    Palm,
    Town,
    Tower,
    Grave,
    Farm,
    StrongTower,
}

impl Object {
    pub fn is_tree(self) -> bool {
        matches!(self, Object::Pine | Object::Palm)
    }

    pub fn is_building(self) -> bool {
        matches!(
            self,
            Object::Town | Object::Tower | Object::Farm | Object::StrongTower
        )
    }

    pub fn is_tower(self) -> bool {
        matches!(self, Object::Tower | Object::StrongTower)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Unit {
    /// 1 = Peasant, 2 = Spearman, 3 = Baron, 4 = Knight.
    pub strength: u8,
    pub ready: bool,
}

impl Unit {
    pub fn new(strength: u8, ready: bool) -> Self {
        Self { strength, ready }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hex {
    pub coord: Coord,
    pub active: bool,
    pub fraction: u8,
    pub object: Object,
    pub unit: Option<Unit>,
    pub block_from_expanding: bool,
}

impl Hex {
    pub fn new(coord: Coord, active: bool, fraction: u8) -> Self {
        Self {
            coord,
            active,
            fraction,
            object: Object::None,
            unit: None,
            block_from_expanding: false,
        }
    }

    pub fn is_neutral(&self) -> bool {
        self.fraction == NEUTRAL_FRACTION
    }

    pub fn is_owned(&self) -> bool {
        self.active && !self.is_neutral()
    }

    pub fn is_free(&self) -> bool {
        self.active && self.object == Object::None && self.unit.is_none()
    }

    pub fn contains_tree(&self) -> bool {
        self.object.is_tree()
    }

    pub fn contains_building(&self) -> bool {
        self.object.is_building()
    }

    pub fn contains_tower(&self) -> bool {
        self.object.is_tower()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Field {
    /// Extent of `i1`.
    pub width: i32,
    /// Extent of `i2`.
    pub height: i32,
    hexes: Vec<Hex>,
}

impl Field {
    /// A grid where every cell has the given `active` flag and fraction.
    pub fn filled(width: i32, height: i32, active: bool, fraction: u8) -> Self {
        let mut hexes = Vec::with_capacity((width * height) as usize);
        for i1 in 0..width {
            for i2 in 0..height {
                hexes.push(Hex::new(Coord::new(i1, i2), active, fraction));
            }
        }
        Self {
            width,
            height,
            hexes,
        }
    }

    /// All-water grid (the level loader's starting point).
    pub fn water(width: i32, height: i32) -> Self {
        Self::filled(width, height, false, NEUTRAL_FRACTION)
    }

    pub fn in_bounds(&self, c: Coord) -> bool {
        c.i1 >= 0 && c.i1 < self.width && c.i2 >= 0 && c.i2 < self.height
    }

    fn idx(&self, c: Coord) -> usize {
        (c.i1 * self.height + c.i2) as usize
    }

    pub fn get(&self, c: Coord) -> Option<&Hex> {
        self.in_bounds(c).then(|| &self.hexes[self.idx(c)])
    }

    pub fn get_mut(&mut self, c: Coord) -> Option<&mut Hex> {
        if self.in_bounds(c) {
            let i = self.idx(c);
            Some(&mut self.hexes[i])
        } else {
            None
        }
    }

    /// Panics if out of bounds; use for coordinates already known to be on the grid.
    pub fn hex(&self, c: Coord) -> &Hex {
        self.get(c)
            .unwrap_or_else(|| panic!("hex {c:?} out of bounds"))
    }

    pub fn hex_mut(&mut self, c: Coord) -> &mut Hex {
        self.get_mut(c)
            .unwrap_or_else(|| panic!("hex {c:?} out of bounds"))
    }

    /// Active (land) hex at `c`, if any.
    pub fn land(&self, c: Coord) -> Option<&Hex> {
        self.get(c).filter(|h| h.active)
    }

    pub fn iter(&self) -> impl Iterator<Item = &Hex> {
        self.hexes.iter()
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut Hex> {
        self.hexes.iter_mut()
    }

    pub fn active_hexes(&self) -> impl Iterator<Item = &Hex> {
        self.hexes.iter().filter(|h| h.active)
    }

    /// In-bounds neighbours of `c` (active or not), in `Dir` order.
    pub fn adjacent(&self, c: Coord) -> impl Iterator<Item = &Hex> + '_ {
        Dir::ALL
            .into_iter()
            .filter_map(move |d| self.get(c.step(d)))
    }

    /// Neighbour in one direction, if on the grid.
    pub fn neighbour(&self, c: Coord, dir: Dir) -> Option<&Hex> {
        self.get(c.step(dir))
    }

    /// Land neighbours with the same fraction as `c`.
    pub fn friendly_neighbours(&self, c: Coord) -> impl Iterator<Item = &Hex> + '_ {
        let fraction = self.hex(c).fraction;
        self.adjacent(c)
            .filter(move |n| n.active && n.fraction == fraction)
    }

    /// Land neighbours owned by another non-neutral fraction.
    pub fn enemy_neighbours(&self, c: Coord) -> impl Iterator<Item = &Hex> + '_ {
        let fraction = self.hex(c).fraction;
        self.adjacent(c)
            .filter(move |n| n.active && n.fraction != fraction && n.fraction != NEUTRAL_FRACTION)
    }

    /// A land hex is near water if any of its six neighbours is water or off the grid
    /// (Java treats off-grid as an inactive "null hex"). Water itself is never near water.
    pub fn is_near_water(&self, c: Coord) -> bool {
        match self.get(c) {
            Some(h) if h.active => Dir::ALL.into_iter().any(|d| self.land(c.step(d)).is_none()),
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    //! Ported from the former TS port's hex.test.ts (same cases, same expectations).
    use super::*;

    fn create_field(w: i32, h: i32) -> Field {
        Field::filled(w, h, true, NEUTRAL_FRACTION)
    }

    fn coords<'a>(it: impl Iterator<Item = &'a Hex>) -> Vec<(i32, i32)> {
        it.map(|h| (h.coord.i1, h.coord.i2)).collect()
    }

    // Adjacency
    #[test]
    fn center_hex_has_6_neighbours() {
        let f = create_field(5, 5);
        assert_eq!(f.adjacent(Coord::new(2, 2)).count(), 6);
    }

    #[test]
    fn corner_hex_0_0_has_2_neighbours() {
        let f = create_field(5, 5);
        assert_eq!(f.adjacent(Coord::new(0, 0)).count(), 2);
    }

    #[test]
    fn edge_hex_has_fewer_than_6_neighbours() {
        let f = create_field(5, 5);
        assert!(f.adjacent(Coord::new(0, 2)).count() < 6);
    }

    #[test]
    fn adjacency_directions_are_correct() {
        let f = create_field(5, 5);
        // Exactly the TS expectation, and in Dir order N, NE, SE, S, SW, NW.
        assert_eq!(
            coords(f.adjacent(Coord::new(2, 2))),
            vec![(3, 2), (2, 3), (1, 3), (1, 2), (2, 1), (3, 1)]
        );
    }

    #[test]
    fn adjacency_is_symmetric() {
        let f = create_field(5, 5);
        let a = Coord::new(2, 2);
        let b = Coord::new(3, 2);
        assert!(f.adjacent(a).any(|h| h.coord == b));
        assert!(f.adjacent(b).any(|h| h.coord == a));
    }

    // Water detection
    #[test]
    fn hex_adjacent_to_inactive_hex_is_near_water() {
        let mut f = create_field(5, 5);
        f.hex_mut(Coord::new(3, 2)).active = false;
        assert!(f.is_near_water(Coord::new(2, 2)));
    }

    #[test]
    fn hex_with_all_active_neighbours_is_not_near_water() {
        let f = create_field(5, 5);
        assert!(!f.is_near_water(Coord::new(2, 2)));
    }

    #[test]
    fn inactive_hex_is_not_near_water() {
        let mut f = create_field(5, 5);
        f.hex_mut(Coord::new(2, 2)).active = false;
        assert!(!f.is_near_water(Coord::new(2, 2)));
    }

    // Derived properties
    fn hex() -> Hex {
        Hex::new(Coord::new(0, 0), true, NEUTRAL_FRACTION)
    }

    #[test]
    fn is_free_active_no_object_no_unit() {
        assert!(hex().is_free());
    }

    #[test]
    fn is_free_false_when_has_object() {
        let mut h = hex();
        h.object = Object::Pine;
        assert!(!h.is_free());
    }

    #[test]
    fn is_free_false_when_has_unit() {
        let mut h = hex();
        h.unit = Some(Unit::new(1, true));
        assert!(!h.is_free());
    }

    #[test]
    fn is_free_false_when_inactive() {
        let h = Hex::new(Coord::new(0, 0), false, NEUTRAL_FRACTION);
        assert!(!h.is_free());
    }

    #[test]
    fn contains_tree_pine() {
        let mut h = hex();
        h.object = Object::Pine;
        assert!(h.contains_tree());
    }

    #[test]
    fn contains_tree_palm() {
        let mut h = hex();
        h.object = Object::Palm;
        assert!(h.contains_tree());
    }

    #[test]
    fn contains_tree_tower_is_not_a_tree() {
        let mut h = hex();
        h.object = Object::Tower;
        assert!(!h.contains_tree());
    }

    #[test]
    fn contains_building_town_tower_farm_strong_tower() {
        for b in [
            Object::Town,
            Object::Tower,
            Object::Farm,
            Object::StrongTower,
        ] {
            let mut h = hex();
            h.object = b;
            assert!(h.contains_building(), "{b:?}");
        }
    }

    #[test]
    fn contains_building_tree_is_not_a_building() {
        let mut h = hex();
        h.object = Object::Pine;
        assert!(!h.contains_building());
    }

    #[test]
    fn contains_tower_tower_and_strong_tower() {
        let mut h = hex();
        h.object = Object::Tower;
        assert!(h.contains_tower());
        h.object = Object::StrongTower;
        assert!(h.contains_tower());
        h.object = Object::Town;
        assert!(!h.contains_tower());
    }

    // Neighbour queries
    #[test]
    fn friendly_neighbours_returns_same_fraction_active_hexes() {
        let mut f = create_field(5, 5);
        f.hex_mut(Coord::new(2, 2)).fraction = 0;
        f.hex_mut(Coord::new(3, 2)).fraction = 0;
        f.hex_mut(Coord::new(1, 2)).fraction = 1;
        f.hex_mut(Coord::new(2, 3)).fraction = NEUTRAL_FRACTION;
        assert_eq!(
            coords(f.friendly_neighbours(Coord::new(2, 2))),
            vec![(3, 2)]
        );
    }

    #[test]
    fn enemy_neighbours_excludes_neutrals() {
        let mut f = create_field(5, 5);
        f.hex_mut(Coord::new(2, 2)).fraction = 0;
        f.hex_mut(Coord::new(3, 2)).fraction = 1;
        f.hex_mut(Coord::new(1, 2)).fraction = NEUTRAL_FRACTION;
        assert_eq!(coords(f.enemy_neighbours(Coord::new(2, 2))), vec![(3, 2)]);
    }

    // Invariants
    #[test]
    fn hex_fraction_is_within_valid_range() {
        assert!(hex().fraction < crate::rules::MAX_FRACTIONS);
    }

    #[test]
    fn default_hex_is_neutral() {
        assert_eq!(hex().fraction, NEUTRAL_FRACTION);
    }

    // Grid mapping (kickoff "Hex grid" section)
    #[test]
    fn world_position_matches_spec_mapping() {
        let (x, n) = Coord::new(0, 2).world_position();
        assert!((x - 3.0).abs() < 1e-6 && (n - 3f32.sqrt()).abs() < 1e-6);
        // N neighbour is due north at distance √3 (two apothems).
        let (x0, n0) = Coord::new(5, 5).world_position();
        let (x1, n1) = Coord::new(5, 5).step(Dir::N).world_position();
        assert!((x1 - x0).abs() < 1e-6 && (n1 - n0 - 3f32.sqrt()).abs() < 1e-5);
        // NE neighbour is east and north.
        let (x2, n2) = Coord::new(5, 5).step(Dir::NE).world_position();
        assert!(x2 > x0 && n2 > n0);
    }

    #[test]
    fn off_grid_counts_as_water() {
        let f = create_field(3, 3);
        assert!(f.is_near_water(Coord::new(0, 0)));
        assert!(!f.is_near_water(Coord::new(1, 1)));
    }

    #[test]
    fn opposite_directions() {
        for d in Dir::ALL {
            let c = Coord::new(4, 4);
            assert_eq!(c.step(d).step(d.opposite()), c);
            assert_eq!(c.distance(c.step(d)), 1);
        }
    }
}
