// Domain types derived from Allium specs
// These are the interfaces the domain layer must implement.

export const FIELD_WIDTH = 85;
export const FIELD_HEIGHT = 55;
export const MAX_FRACTIONS = 11;
export const NEUTRAL_FRACTION = 7;

// Unit costs and taxes (Generic ruleset)
export const PRICE_PER_STRENGTH = 10;
export const MOVE_LIMIT = 4;
export const MAX_STRENGTH = 4;
export const PRICE_TOWER = 15;
export const PRICE_STRONG_TOWER = 35;
export const PRICE_FARM = 12;
export const PRICE_TREE = 10;
export const FARM_COST_INCREMENT = 2;
export const FARM_INCOME = 4;
export const TREE_CUT_REWARD = 3;
export const TAX_TOWER = 1;
export const TAX_STRONG_TOWER = 6;
export const STARTING_MONEY = 10;

export const UNIT_TAX: Record<number, number> = {
  1: 2,   // Peasant
  2: 6,   // Spearman
  3: 18,  // Baron
  4: 36,  // Knight
};

// Palm spawn 30%, Pine spawn 20%
export const PALM_SPAWN_CHANCE = 0.3;
export const PINE_SPAWN_CHANCE = 0.2;
export const PINE_MIN_NEIGHBOURS = 2;

// Defense values
export const DEFENSE_TOWN = 1;
export const DEFENSE_TOWER = 2;
export const DEFENSE_STRONG_TOWER = 3;

export type ObjectType =
  | "none"
  | "pine"
  | "palm"
  | "town"
  | "tower"
  | "grave"
  | "farm"
  | "strong_tower";

export type Difficulty = "easy" | "normal" | "hard" | "expert";
export type GameStatus = "playing" | "won" | "lost";

export interface Hex {
  index1: number;
  index2: number;
  active: boolean;
  fraction: number;
  objectInside: ObjectType;
  unit: Unit | null;
  blockFromExpanding: boolean;
}

export interface Unit {
  currentHex: Hex;
  strength: number; // 1-4
  readyToMove: boolean;
}

export interface Province {
  hexes: Set<Hex>;
  money: number;
  fraction: number;
}

export interface Game {
  currentTurn: number;
  fractionsQuantity: number;
  status: GameStatus;
}

export interface CampaignLevel {
  index: number;
  fractionsQuantity: number;
  difficulty: Difficulty;
  fogOfWar: boolean;
}
