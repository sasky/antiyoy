//! Test-only board builder, copied from the core integration tests (`tests/rules.rs`).

use antiyoy_core::rules::NEUTRAL_FRACTION;
use antiyoy_core::{Command, Coord, Field, Object, State, Unit, apply, invariants, new_state};

use super::{Brain, HeuristicAi, MAX_STEPS};
use crate::Ai;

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
    /// Turn every neutral hex to water, so the owned hexes form islands.
    pub fn island(mut self) -> Self {
        for h in self.field.iter_mut() {
            if h.fraction == N {
                h.active = false;
            }
        }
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

/// Fraction 0 owns (3,3) and its six neighbours; town on (4,3). The centre (3,3) is
/// the first province hex whose predicted tower gain is >= 5 (it is 7; the ring's is 4).
pub const FLOWER: [(i32, i32); 7] = [(3, 3), (4, 3), (3, 4), (2, 4), (2, 3), (3, 2), (4, 2)];

pub fn flower() -> Board {
    Board::new(7, 7).own(0, &FLOWER).obj((4, 3), Object::Town)
}

pub fn in_flower(at: Coord) -> bool {
    FLOWER.iter().any(|&(a, b)| c(a, b) == at)
}

/// One whole turn of `brain` (seed 1) for the fraction whose turn it is, up to and
/// including `EndTurn`. Each command is applied to a copy in order, so every one
/// must be legal, and no planned command may have been dropped.
pub fn turn<B: Brain>(brain: B, state: &State) -> Vec<Command> {
    turn_seeded(brain, state, 1)
}

pub fn turn_seeded<B: Brain>(brain: B, state: &State, seed: u64) -> Vec<Command> {
    let mut ai = HeuristicAi::new(brain, state.game.current_turn, seed);
    let mut s = state.clone();
    let mut out = Vec::new();
    loop {
        let cmd = ai.next_command(&s);
        out.push(cmd);
        if cmd == Command::EndTurn {
            break;
        }
        apply(&mut s, cmd).expect("planned command applies in order");
        assert!(out.len() <= MAX_STEPS, "turn longer than the step cap");
    }
    assert_eq!(ai.skipped, 0, "a planned command was illegal");
    invariants::check(&s).expect("invariants hold after the turn");
    out
}

pub fn has(cmds: &[Command], pred: impl Fn(&Command) -> bool) -> bool {
    cmds.iter().any(pred)
}

/// Fraction 0 owns a 25-hex island (i1, i2 in 1..=5), town (1,1), a ready peasant
/// on (3,3) with nothing to attack and no tree to clear.
pub fn big_island() -> Board {
    let mut hexes = Vec::new();
    for a in 1..=5 {
        for b in 1..=5 {
            hexes.push((a, b));
        }
    }
    Board::new(7, 7)
        .own(0, &hexes)
        .obj((1, 1), Object::Town)
        .unit((3, 3), 1, true)
        .island()
}
