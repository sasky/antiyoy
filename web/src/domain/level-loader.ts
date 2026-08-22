// Level loader derived from campaign.allium
// Loads static JSON map files into game state
import type { Hex, Unit, Province, Game, ObjectType } from "./types";
import { NEUTRAL_FRACTION, STARTING_MONEY } from "./types";
import { createHex } from "./hex";
import { detectProvinces } from "./province";

export interface LevelHexData {
  i1: number;
  i2: number;
  fraction: number;
  object: string;
  unit?: { strength: number };
}

export interface LevelData {
  name: string;
  description?: string;
  width: number;
  height: number;
  fractionsQuantity: number;
  difficulty: string;
  fogOfWar: boolean;
  hexes: LevelHexData[];
}

export interface LoadedLevel {
  field: (Hex | null)[][];
  provinces: Province[];
  game: Game;
  width: number;
  height: number;
}

/**
 * Load a level from JSON data.
 * Active hexes come from the JSON. All other grid positions are water (null).
 */
export function loadLevel(data: LevelData): LoadedLevel {
  const { width, height } = data;

  // Create field grid — all null (water) initially
  const field: (Hex | null)[][] = [];
  for (let i = 0; i < width; i++) {
    field[i] = [];
    for (let j = 0; j < height; j++) {
      field[i][j] = null;
    }
  }

  // Place active hexes from level data
  for (const hexData of data.hexes) {
    const { i1, i2, fraction, object: obj } = hexData;
    if (i1 < 0 || i1 >= width || i2 < 0 || i2 >= height) continue;

    const hex = createHex(i1, i2, true, fraction);
    hex.objectInside = obj as ObjectType;

    if (hexData.unit) {
      const unit: Unit = {
        currentHex: hex,
        strength: hexData.unit.strength,
        readyToMove: false,
      };
      hex.unit = unit;
    }

    field[i1][i2] = hex;
  }

  // Detect provinces
  const provinces = detectProvinces(field);

  // Apply starting money from level data
  // Group hex money by province (use first hex's money value)
  // For now, all provinces start with STARTING_MONEY
  for (const p of provinces) {
    p.money = STARTING_MONEY;
  }

  const game: Game = {
    currentTurn: 0,
    fractionsQuantity: data.fractionsQuantity,
    status: "playing",
  };

  return { field, provinces, game, width, height };
}
