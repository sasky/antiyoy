//! Rule constants for the Generic ruleset (knight always wins).
//! Values come from `specs/*.allium` config blocks and the former TS port's `types.ts`.

pub const FIELD_WIDTH: i32 = 85;
pub const FIELD_HEIGHT: i32 = 55;
pub const MAX_FRACTIONS: u8 = 11;
pub const NEUTRAL_FRACTION: u8 = 7;
/// The human player is always fraction 0.
pub const PLAYER_FRACTION: u8 = 0;

pub const PRICE_PER_STRENGTH: i32 = 10;
pub const MOVE_LIMIT: u32 = 4;
pub const MAX_STRENGTH: u8 = 4;

pub const PRICE_TOWER: i32 = 15;
pub const PRICE_STRONG_TOWER: i32 = 35;
pub const PRICE_FARM: i32 = 12;
pub const FARM_COST_INCREMENT: i32 = 2;
pub const PRICE_TREE: i32 = 10;

pub const FARM_INCOME: i32 = 4;
pub const TREE_CUT_REWARD: i32 = 3;
pub const TAX_TOWER: i32 = 1;
pub const TAX_STRONG_TOWER: i32 = 6;
pub const STARTING_MONEY: i32 = 10;
pub const MINIMUM_PROVINCE_SIZE: usize = 2;

pub const PALM_SPAWN_CHANCE: f64 = 0.3;
pub const PINE_SPAWN_CHANCE: f64 = 0.2;
pub const PINE_MIN_NEIGHBOURS: usize = 2;

pub const DEFENSE_TOWN: u8 = 1;
pub const DEFENSE_TOWER: u8 = 2;
pub const DEFENSE_STRONG_TOWER: u8 = 3;
pub const KNIGHT_ALWAYS_WINS: bool = true;

/// Unit upkeep by strength (Peasant, Spearman, Baron, Knight); 0 for anything else.
pub fn unit_tax(strength: u8) -> i32 {
    match strength {
        1 => 2,
        2 => 6,
        3 => 18,
        4 => 36,
        _ => 0,
    }
}

/// Purchase cost of a unit: strength × 10.
pub fn unit_price(strength: u8) -> i32 {
    strength as i32 * PRICE_PER_STRENGTH
}
