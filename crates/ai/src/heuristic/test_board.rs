//! Test-only board builder, copied from the core integration tests (`tests/rules.rs`).

use antiyoy_core::rules::NEUTRAL_FRACTION;
use antiyoy_core::{Coord, Field, Object, State, Unit, invariants, new_state};

pub const N: u8 = NEUTRAL_FRACTION;

pub fn c(i1: i32, i2: i32) -> Coord {
    Coord::new(i1, i2)
}

/// A `w × h` field of neutral land with the listed hexes owned.
pub struct Board {
    pub field: Field,
    q: u8,
}

impl Board {
    pub fn new(w: i32, h: i32) -> Self {
        Self {
            field: Field::filled(w, h, true, N),
            q: 2,
        }
    }
    pub fn own(mut self, fraction: u8, hexes: &[(i32, i32)]) -> Self {
        for &(a, b) in hexes {
            self.field.hex_mut(c(a, b)).fraction = fraction;
        }
        self
    }
    pub fn obj(mut self, at: (i32, i32), o: Object) -> Self {
        self.field.hex_mut(c(at.0, at.1)).object = o;
        self
    }
    pub fn unit(mut self, at: (i32, i32), strength: u8, ready: bool) -> Self {
        self.field.hex_mut(c(at.0, at.1)).unit = Some(Unit::new(strength, ready));
        self
    }
    pub fn state(self) -> State {
        let s = new_state(self.field, self.q, 1);
        invariants::check(&s).expect("test board is valid");
        s
    }
}

pub fn set_money(s: &mut State, at: Coord, money: i32) {
    let i = s.province_index_at(at).expect("province");
    s.provinces[i].money = money;
}

/// Human town (2,2) + (2,3); rival 1 owns (2,4) (2,5) (2,6), town at (2,6).
pub fn attack_board() -> State {
    Board::new(7, 7)
        .own(0, &[(2, 2), (2, 3)])
        .obj((2, 2), Object::Town)
        .own(1, &[(2, 4), (2, 5), (2, 6)])
        .obj((2, 6), Object::Town)
        .state()
}
