// Tests derived from campaign.allium — level loading
// Covers: JSON parsing, hex placement, province detection, game state init

import { describe, test, expect } from "bun:test";
import { loadLevel } from "../src/domain/level-loader";
import type { LevelData } from "../src/domain/level-loader";
import { NEUTRAL_FRACTION, STARTING_MONEY } from "../src/domain/types";
import level1Data from "../src/data/levels/level-1.json";

// Minimal test level: 2 factions, small grid
const testLevel: LevelData = {
  name: "Test",
  width: 5,
  height: 5,
  fractionsQuantity: 2,
  difficulty: "easy",
  fogOfWar: false,
  hexes: [
    // Player province (fraction 0): 3 connected hexes
    { i1: 1, i2: 1, fraction: 0, object: "town" },
    { i1: 2, i2: 1, fraction: 0, object: "none" },
    { i1: 1, i2: 2, fraction: 0, object: "none" },
    // Enemy province (fraction 1): 2 connected hexes
    { i1: 3, i2: 3, fraction: 1, object: "town" },
    { i1: 4, i2: 3, fraction: 1, object: "none" },
    // Neutral hex
    { i1: 2, i2: 2, fraction: NEUTRAL_FRACTION, object: "none" },
    // Hex with unit
    { i1: 2, i2: 1, fraction: 0, object: "none", unit: { strength: 2 } },
  ],
};

describe("Level Loader - Basic", () => {
  test("creates field grid of correct size", () => {
    const result = loadLevel(testLevel);
    expect(result.field.length).toBe(5);
    expect(result.field[0].length).toBe(5);
  });

  test("active hexes are placed at correct coordinates", () => {
    const result = loadLevel(testLevel);
    expect(result.field[1][1]).not.toBeNull();
    expect(result.field[1][1]!.fraction).toBe(0);
    expect(result.field[1][1]!.objectInside).toBe("town");
  });

  test("unspecified coordinates are water (null)", () => {
    const result = loadLevel(testLevel);
    expect(result.field[0][0]).toBeNull();
    expect(result.field[4][4]).toBeNull();
  });

  test("units are placed on hexes", () => {
    const result = loadLevel(testLevel);
    const hex = result.field[2][1];
    expect(hex).not.toBeNull();
    expect(hex!.unit).not.toBeNull();
    expect(hex!.unit!.strength).toBe(2);
  });

  test("game state initialized correctly", () => {
    const result = loadLevel(testLevel);
    expect(result.game.currentTurn).toBe(0);
    expect(result.game.fractionsQuantity).toBe(2);
    expect(result.game.status).toBe("playing");
  });
});

describe("Level Loader - Province Detection", () => {
  test("detects player province", () => {
    const result = loadLevel(testLevel);
    const playerProvinces = result.provinces.filter((p) => p.fraction === 0);
    expect(playerProvinces.length).toBeGreaterThanOrEqual(1);
  });

  test("detects enemy province", () => {
    const result = loadLevel(testLevel);
    const enemyProvinces = result.provinces.filter((p) => p.fraction === 1);
    expect(enemyProvinces.length).toBeGreaterThanOrEqual(1);
  });

  test("neutral hexes do not form provinces", () => {
    const result = loadLevel(testLevel);
    const neutralProvinces = result.provinces.filter(
      (p) => p.fraction === NEUTRAL_FRACTION
    );
    expect(neutralProvinces.length).toBe(0);
  });

  test("provinces have starting money", () => {
    const result = loadLevel(testLevel);
    for (const p of result.provinces) {
      expect(p.money).toBe(STARTING_MONEY);
    }
  });
});

describe("Level Loader - Level 1 (from original Antiyoy level 71)", () => {
  test("loads without error", () => {
    const result = loadLevel(level1Data as LevelData);
    expect(result).toBeDefined();
  });

  test("has correct grid dimensions", () => {
    const result = loadLevel(level1Data as LevelData);
    expect(result.width).toBe(23);
    expect(result.height).toBe(23);
  });

  test("has 3 factions", () => {
    const result = loadLevel(level1Data as LevelData);
    expect(result.game.fractionsQuantity).toBe(3);
  });

  test("has player provinces (fraction 0)", () => {
    const result = loadLevel(level1Data as LevelData);
    const playerProvinces = result.provinces.filter((p) => p.fraction === 0);
    expect(playerProvinces.length).toBeGreaterThanOrEqual(1);
  });

  test("has enemy provinces (fraction 1)", () => {
    const result = loadLevel(level1Data as LevelData);
    const enemy1 = result.provinces.filter((p) => p.fraction === 1);
    expect(enemy1.length).toBeGreaterThanOrEqual(1);
  });

  test("has enemy provinces (fraction 2)", () => {
    const result = loadLevel(level1Data as LevelData);
    const enemy2 = result.provinces.filter((p) => p.fraction === 2);
    expect(enemy2.length).toBeGreaterThanOrEqual(1);
  });

  test("total active hexes matches level data", () => {
    const data = level1Data as LevelData;
    const result = loadLevel(data);
    let activeCount = 0;
    for (const row of result.field) {
      for (const hex of row) {
        if (hex !== null) activeCount++;
      }
    }
    expect(activeCount).toBe(data.hexes.length);
  });

  test("game starts in playing state", () => {
    const result = loadLevel(level1Data as LevelData);
    expect(result.game.status).toBe("playing");
    expect(result.game.currentTurn).toBe(0);
  });
});
