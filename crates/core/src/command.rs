//! The single entry point: `apply(&mut State, Command) -> Result<Vec<Event>, RuleError>`.
//! The renderer, HUD, AI and any future multiplayer all go through it. A rejected
//! command leaves the state untouched.

use serde::{Deserialize, Serialize};

use crate::hex::{Coord, Object};
use crate::state::{GameStatus, State};
use crate::{buildings, turns, units};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Command {
    /// Move the unit at `from` to `to`: a plain move, a merge onto a friendly unit,
    /// or an attack on a rival/neutral hex, depending on the target.
    Move {
        from: Coord,
        to: Coord,
    },
    /// Buy a unit of `strength` (1–4) on `at`, paid from the province containing `at`.
    BuyUnit {
        at: Coord,
        strength: u8,
    },
    /// Buy a unit of `strength` (1–4) from the province containing `from` and place it
    /// on the adjacent enemy or neutral hex `at`, capturing it (Java `buildUnitByAttack`).
    /// The unit arrives spent.
    BuyUnitAttack {
        from: Coord,
        at: Coord,
        strength: u8,
    },
    BuildTower {
        at: Coord,
    },
    /// The spec's "strong tower"; the design docs call it a fortress.
    BuildStrongTower {
        at: Coord,
    },
    BuildFarm {
        at: Coord,
    },
    PlantTree {
        at: Coord,
    },
    EndTurn,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DeathCause {
    Combat,
    Bankruptcy,
    Starvation,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Event {
    UnitMoved {
        from: Coord,
        to: Coord,
    },
    UnitsMerged {
        at: Coord,
        strength: u8,
        ready: bool,
    },
    UnitPurchased {
        at: Coord,
        strength: u8,
        cost: i32,
    },
    /// A unit died; `grave` says whether it left a grave behind.
    UnitKilled {
        at: Coord,
        strength: u8,
        cause: DeathCause,
        grave: bool,
    },
    HexCaptured {
        at: Coord,
        from_fraction: u8,
        to_fraction: u8,
    },
    /// A building on `at` was destroyed (by capture or by being orphaned).
    BuildingDestroyed {
        at: Coord,
        object: Object,
    },
    CapitalPlaced {
        at: Coord,
    },
    TreeCut {
        at: Coord,
        reward: i32,
    },
    GraveCleared {
        at: Coord,
    },
    Built {
        at: Coord,
        object: Object,
        cost: i32,
    },
    TreeSpawned {
        at: Coord,
        object: Object,
    },
    GraveBecameTree {
        at: Coord,
        object: Object,
    },
    Income {
        capital: Option<Coord>,
        profit: i32,
        money: i32,
    },
    Bankrupt {
        capital: Option<Coord>,
    },
    TurnEnded {
        fraction: u8,
    },
    TurnStarted {
        fraction: u8,
        round: u32,
    },
    GameOver {
        status: GameStatus,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RuleError {
    GameOver,
    OffMap(Coord),
    Water(Coord),
    NoUnit(Coord),
    NotYourUnit(Coord),
    NotYourHex(Coord),
    /// A purchase-attack target that already belongs to the current fraction.
    NotAnEnemyHex(Coord),
    NoProvince(Coord),
    UnitNotReady(Coord),
    SameHex,
    Unreachable {
        from: Coord,
        to: Coord,
    },
    BuildingInTheWay(Coord),
    MergeTooStrong {
        strength: u8,
    },
    TooWeak {
        strength: u8,
        defense: u8,
    },
    InvalidStrength(u8),
    HexNotFree(Coord),
    FarmNeedsTownOrFarm(Coord),
    NotEnoughMoney {
        cost: i32,
        money: i32,
    },
}

impl std::fmt::Display for RuleError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for RuleError {}

pub fn apply(state: &mut State, cmd: Command) -> Result<Vec<Event>, RuleError> {
    if state.game.status != GameStatus::Playing {
        return Err(RuleError::GameOver);
    }
    match cmd {
        Command::Move { from, to } => units::move_unit(state, from, to),
        Command::BuyUnit { at, strength } => units::buy_unit(state, at, strength),
        Command::BuyUnitAttack { from, at, strength } => {
            units::buy_unit_attack(state, from, at, strength)
        }
        Command::BuildTower { at } => buildings::build(state, at, Object::Tower),
        Command::BuildStrongTower { at } => buildings::build(state, at, Object::StrongTower),
        Command::BuildFarm { at } => buildings::build(state, at, Object::Farm),
        Command::PlantTree { at } => buildings::plant_tree(state, at),
        Command::EndTurn => Ok(turns::end_turn(state)),
    }
}

/// Validate a command without applying it.
pub fn check(state: &State, cmd: Command) -> Result<(), RuleError> {
    if state.game.status != GameStatus::Playing {
        return Err(RuleError::GameOver);
    }
    match cmd {
        Command::Move { from, to } => units::check_move(state, from, to).map(drop),
        Command::BuyUnit { at, strength } => units::check_buy(state, at, strength).map(drop),
        Command::BuyUnitAttack { from, at, strength } => {
            units::check_buy_attack(state, from, at, strength).map(drop)
        }
        Command::BuildTower { at } => buildings::check_build(state, at, Object::Tower).map(drop),
        Command::BuildStrongTower { at } => {
            buildings::check_build(state, at, Object::StrongTower).map(drop)
        }
        Command::BuildFarm { at } => buildings::check_build(state, at, Object::Farm).map(drop),
        Command::PlantTree { at } => buildings::check_plant(state, at).map(drop),
        Command::EndTurn => Ok(()),
    }
}

/// Every command the current fraction could issue right now (EndTurn last).
pub fn legal_commands(state: &State) -> Vec<Command> {
    if state.game.status != GameStatus::Playing {
        return Vec::new();
    }
    let fraction = state.game.current_turn;
    let mut cmds = Vec::new();
    let ready: Vec<Coord> = state.ready_units(fraction).collect();
    for from in ready {
        cmds.extend(
            units::legal_moves(state, from)
                .into_iter()
                .map(|(to, _)| Command::Move { from, to }),
        );
    }
    for p in state.provinces.iter().filter(|p| p.fraction == fraction) {
        for &at in &p.hexes {
            let candidates = [
                Command::BuyUnit { at, strength: 1 },
                Command::BuyUnit { at, strength: 2 },
                Command::BuyUnit { at, strength: 3 },
                Command::BuyUnit { at, strength: 4 },
                Command::BuildTower { at },
                Command::BuildStrongTower { at },
                Command::BuildFarm { at },
                Command::PlantTree { at },
            ];
            cmds.extend(candidates.into_iter().filter(|&c| check(state, c).is_ok()));
        }
    }
    for p in state.provinces.iter().filter(|p| p.fraction == fraction) {
        let from = p.capital(&state.field).unwrap_or(p.hexes[0]);
        let mut targets: Vec<Coord> = p
            .hexes
            .iter()
            .flat_map(|&h| state.field.adjacent(h))
            .filter(|n| n.active && n.fraction != fraction)
            .map(|n| n.coord)
            .collect();
        targets.sort();
        targets.dedup();
        for at in targets {
            for strength in 1..=4 {
                let c = Command::BuyUnitAttack { from, at, strength };
                if check(state, c).is_ok() {
                    cmds.push(c);
                }
            }
        }
    }
    cmds.push(Command::EndTurn);
    cmds
}

/// Look up a land hex owned by the fraction whose turn it is, inside one of its
/// provinces; returns the province index.
pub(crate) fn own_province_hex(state: &State, at: Coord) -> Result<usize, RuleError> {
    let hex = state.field.get(at).ok_or(RuleError::OffMap(at))?;
    if !hex.active {
        return Err(RuleError::Water(at));
    }
    if hex.fraction != state.game.current_turn {
        return Err(RuleError::NotYourHex(at));
    }
    state.province_index_at(at).ok_or(RuleError::NoProvince(at))
}

pub(crate) fn pay(state: &mut State, province: usize, cost: i32) -> Result<(), RuleError> {
    let money = state.provinces[province].money;
    if money < cost {
        return Err(RuleError::NotEnoughMoney { cost, money });
    }
    state.provinces[province].money -= cost;
    Ok(())
}
