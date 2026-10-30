//! Whole-game state. Serde-serialisable; cloning it is the undo snapshot.

use serde::{Deserialize, Serialize};

use crate::hex::{Coord, Field};
use crate::province::{Province, find_province_by_hex};
use crate::rng::GameRng;
use crate::rules::NEUTRAL_FRACTION;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GameStatus {
    Playing,
    Won,
    Lost,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Game {
    /// Fraction whose turn it is (0 = the human player).
    pub current_turn: u8,
    pub fractions_quantity: u8,
    pub status: GameStatus,
    /// Completed rounds; goes up each time play wraps back round to the first fraction.
    pub round: u32,
}

impl Game {
    pub fn new(fractions_quantity: u8) -> Self {
        Self {
            current_turn: 0,
            fractions_quantity,
            status: GameStatus::Playing,
            round: 0,
        }
    }

    pub fn is_player_turn(&self) -> bool {
        self.current_turn == crate::rules::PLAYER_FRACTION
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct State {
    pub field: Field,
    pub provinces: Vec<Province>,
    pub game: Game,
    pub rng: GameRng,
}

impl State {
    pub fn province_index_at(&self, c: Coord) -> Option<usize> {
        find_province_by_hex(&self.provinces, c)
    }

    pub fn province_at(&self, c: Coord) -> Option<&Province> {
        self.province_index_at(c).map(|i| &self.provinces[i])
    }

    pub fn has_province(&self, fraction: u8) -> bool {
        self.provinces.iter().any(|p| p.fraction == fraction)
    }

    /// Fractions that still hold at least one province (never neutral).
    pub fn alive_fractions(&self) -> Vec<u8> {
        let mut v: Vec<u8> = self
            .provinces
            .iter()
            .map(|p| p.fraction)
            .filter(|&f| f != NEUTRAL_FRACTION)
            .collect();
        v.sort();
        v.dedup();
        v
    }

    /// Hexes holding a ready unit of `fraction`.
    pub fn ready_units(&self, fraction: u8) -> impl Iterator<Item = Coord> + '_ {
        self.field
            .active_hexes()
            .filter(move |h| h.fraction == fraction && h.unit.is_some_and(|u| u.ready))
            .map(|h| h.coord)
    }

    /// The renderer/HUD flag: does the current fraction still have a unit that can act?
    pub fn any_unit_ready(&self) -> bool {
        self.ready_units(self.game.current_turn).next().is_some()
    }
}
