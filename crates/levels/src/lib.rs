//! Level loading (campaign.allium LoadMap) for the TS-port JSON format, plus the
//! bundled levels.
//!
//! Format: `{ name, description?, width, height, fractionsQuantity, difficulty,
//! fogOfWar, hexes: [{ i1, i2, fraction, object, unit?: { strength } }] }`.
//! Coordinates not listed are water. A later entry for the same cell replaces an
//! earlier one (as the TS loader does).

use antiyoy_core::{Coord, Field, Object, State, Unit, new_state};
use serde::{Deserialize, Serialize};

pub mod java;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LevelUnit {
    pub strength: u8,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LevelHex {
    pub i1: i32,
    pub i2: i32,
    pub fraction: u8,
    pub object: Object,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<LevelUnit>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Difficulty {
    Easy,
    Normal,
    Hard,
    Expert,
    Balancer,
    Master,
}

impl Difficulty {
    /// The Java `Difficulty` constant's number (Easy 0 .. Master 5).
    pub fn code(self) -> u8 {
        match self {
            Difficulty::Easy => 0,
            Difficulty::Normal => 1,
            Difficulty::Hard => 2,
            Difficulty::Expert => 3,
            Difficulty::Balancer => 4,
            Difficulty::Master => 5,
        }
    }
}

/// Starting money for the province that contains this hex (applied by `load_level`
/// after `new_state`; provinces not listed keep `STARTING_MONEY`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProvinceStart {
    pub i1: i32,
    pub i2: i32,
    pub money: i32,
}

/// Where a converted campaign level came from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LevelSource {
    pub java_index: u32,
    /// `"legacy"` or `"level_code"`.
    pub encoding: String,
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LevelData {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub width: i32,
    pub height: i32,
    pub fractions_quantity: u8,
    pub difficulty: Difficulty,
    pub fog_of_war: bool,
    pub hexes: Vec<LevelHex>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub provinces: Vec<ProvinceStart>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<LevelSource>,
}

impl LevelData {
    pub fn from_json(json: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(json)
    }
}

/// Build the initial state: hexes from the data (everything else water), units
/// not yet ready, provinces detected with starting money and capitals placed using
/// `seed`. The game is not started; call `antiyoy_core::start` to run turn 0's
/// turn-start phases.
pub fn load_level(data: &LevelData, seed: u64) -> State {
    let mut field = Field::water(data.width, data.height);
    for h in &data.hexes {
        let c = Coord::new(h.i1, h.i2);
        let Some(hex) = field.get_mut(c) else {
            continue;
        };
        hex.active = true;
        hex.fraction = h.fraction;
        hex.object = h.object;
        hex.unit = h.unit.as_ref().map(|u| Unit::new(u.strength, false));
    }
    new_state(field, data.fractions_quantity, seed)
}

/// Bundled campaign levels, by 1-based index.
pub fn bundled(index: u32) -> Option<LevelData> {
    let json = match index {
        1 => include_str!("../data/level-1.json"),
        _ => return None,
    };
    Some(LevelData::from_json(json).expect("bundled level parses"))
}

#[cfg(test)]
mod tests {
    //! Ported from the former TS port's level-loader.test.ts (same cases, same expectations).
    use super::*;
    use antiyoy_core::GameStatus;
    use antiyoy_core::rules::{NEUTRAL_FRACTION, STARTING_MONEY};

    fn hex(i1: i32, i2: i32, fraction: u8, object: Object, unit: Option<u8>) -> LevelHex {
        LevelHex {
            i1,
            i2,
            fraction,
            object,
            unit: unit.map(|strength| LevelUnit { strength }),
        }
    }

    fn test_level() -> LevelData {
        LevelData {
            name: "Test".into(),
            description: None,
            width: 5,
            height: 5,
            fractions_quantity: 2,
            difficulty: Difficulty::Easy,
            fog_of_war: false,
            hexes: vec![
                hex(1, 1, 0, Object::Town, None),
                hex(2, 1, 0, Object::None, None),
                hex(1, 2, 0, Object::None, None),
                hex(3, 3, 1, Object::Town, None),
                hex(4, 3, 1, Object::None, None),
                hex(2, 2, NEUTRAL_FRACTION, Object::None, None),
                hex(2, 1, 0, Object::None, Some(2)),
            ],
            provinces: Vec::new(),
            source: None,
        }
    }

    fn level1() -> (LevelData, State) {
        let data = bundled(1).unwrap();
        let state = load_level(&data, 1);
        (data, state)
    }

    // Basic
    #[test]
    fn creates_field_grid_of_correct_size() {
        let s = load_level(&test_level(), 1);
        assert_eq!((s.field.width, s.field.height), (5, 5));
    }

    #[test]
    fn active_hexes_are_placed_at_correct_coordinates() {
        let s = load_level(&test_level(), 1);
        let h = s.field.land(Coord::new(1, 1)).expect("land");
        assert_eq!(h.fraction, 0);
        assert_eq!(h.object, Object::Town);
    }

    #[test]
    fn unspecified_coordinates_are_water() {
        let s = load_level(&test_level(), 1);
        assert!(s.field.land(Coord::new(0, 0)).is_none());
        assert!(s.field.land(Coord::new(4, 4)).is_none());
    }

    #[test]
    fn units_are_placed_on_hexes() {
        let s = load_level(&test_level(), 1);
        let u = s.field.hex(Coord::new(2, 1)).unit.expect("unit");
        assert_eq!(u.strength, 2);
    }

    #[test]
    fn game_state_initialized_correctly() {
        let s = load_level(&test_level(), 1);
        assert_eq!(s.game.current_turn, 0);
        assert_eq!(s.game.fractions_quantity, 2);
        assert_eq!(s.game.status, GameStatus::Playing);
    }

    // Province detection
    #[test]
    fn detects_player_province() {
        let s = load_level(&test_level(), 1);
        assert!(s.provinces.iter().any(|p| p.fraction == 0));
    }

    #[test]
    fn detects_enemy_province() {
        let s = load_level(&test_level(), 1);
        assert!(s.provinces.iter().any(|p| p.fraction == 1));
    }

    #[test]
    fn neutral_hexes_do_not_form_provinces() {
        let s = load_level(&test_level(), 1);
        assert!(!s.provinces.iter().any(|p| p.fraction == NEUTRAL_FRACTION));
    }

    #[test]
    fn provinces_have_starting_money() {
        let s = load_level(&test_level(), 1);
        assert!(s.provinces.iter().all(|p| p.money == STARTING_MONEY));
    }

    // Level 1
    #[test]
    fn level1_loads_without_error() {
        level1();
    }

    #[test]
    fn level1_has_correct_grid_dimensions() {
        let (_, s) = level1();
        assert_eq!((s.field.width, s.field.height), (23, 23));
    }

    #[test]
    fn level1_has_3_factions() {
        assert_eq!(level1().1.game.fractions_quantity, 3);
    }

    #[test]
    fn level1_has_player_provinces() {
        assert!(level1().1.provinces.iter().any(|p| p.fraction == 0));
    }

    #[test]
    fn level1_has_enemy_provinces_fraction_1() {
        assert!(level1().1.provinces.iter().any(|p| p.fraction == 1));
    }

    #[test]
    fn level1_has_enemy_provinces_fraction_2() {
        assert!(level1().1.provinces.iter().any(|p| p.fraction == 2));
    }

    #[test]
    fn level1_total_active_hexes_matches_level_data() {
        let (d, s) = level1();
        assert_eq!(s.field.active_hexes().count(), d.hexes.len());
    }

    #[test]
    fn level1_game_starts_in_playing_state() {
        let (_, s) = level1();
        assert_eq!(s.game.status, GameStatus::Playing);
        assert_eq!(s.game.current_turn, 0);
    }

    // Extras
    #[test]
    fn level1_satisfies_every_invariant() {
        let (_, s) = level1();
        antiyoy_core::invariants::check(&s).unwrap();
    }

    #[test]
    fn round_trips_through_json() {
        let d = bundled(1).unwrap();
        let back = LevelData::from_json(&serde_json::to_string(&d).unwrap()).unwrap();
        assert_eq!(d, back);
    }

    #[test]
    fn difficulty_codes_and_serde() {
        assert_eq!(Difficulty::Balancer.code(), 4);
        assert_eq!(Difficulty::Easy.code(), 0);
        assert_eq!(
            serde_json::from_str::<Difficulty>("\"master\"").unwrap(),
            Difficulty::Master
        );
    }
}
