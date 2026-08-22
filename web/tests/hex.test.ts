// Tests derived from hex-grid.allium
// Covers: adjacency, water detection, derived properties, coordinate invariants

import { describe, test, expect } from "bun:test";
import {
  createHex,
  getAdjacentHexes,
  isFree,
  isNearWater,
  containsTree,
  containsBuilding,
  containsTower,
  getFriendlyNeighbours,
  getEnemyNeighbours,
} from "../src/domain/hex";
import { NEUTRAL_FRACTION } from "../src/domain/types";
import type { Hex } from "../src/domain/types";

// Helper: create a small field grid
function createField(width: number, height: number): Hex[][] {
  const field: Hex[][] = [];
  for (let i = 0; i < width; i++) {
    field[i] = [];
    for (let j = 0; j < height; j++) {
      field[i][j] = createHex(i, j);
    }
  }
  return field;
}

describe("Hex - Adjacency", () => {
  test("center hex has 6 neighbours", () => {
    const field = createField(5, 5);
    const center = field[2][2];
    const adj = getAdjacentHexes(center, field);
    expect(adj.length).toBe(6);
  });

  test("corner hex (0,0) has 2 neighbours", () => {
    const field = createField(5, 5);
    const corner = field[0][0];
    const adj = getAdjacentHexes(corner, field);
    // (0,0): direction 0=(1,0), 1=(0,1), 2=(-1,1)invalid, 3=(-1,0)invalid, 4=(0,-1)invalid, 5=(1,-1)invalid
    expect(adj.length).toBe(2);
  });

  test("edge hex has fewer than 6 neighbours", () => {
    const field = createField(5, 5);
    const edge = field[0][2]; // left edge
    const adj = getAdjacentHexes(edge, field);
    expect(adj.length).toBeLessThan(6);
  });

  test("adjacency directions are correct", () => {
    const field = createField(5, 5);
    const hex = field[2][2];
    const adj = getAdjacentHexes(hex, field);
    const coords = adj.map((h) => [h.index1, h.index2]);

    // Expected: (3,2), (2,3), (1,3), (1,2), (2,1), (3,1)
    expect(coords).toContainEqual([3, 2]); // dir 0: right
    expect(coords).toContainEqual([2, 3]); // dir 1: down-right
    expect(coords).toContainEqual([1, 3]); // dir 2: down-left
    expect(coords).toContainEqual([1, 2]); // dir 3: left
    expect(coords).toContainEqual([2, 1]); // dir 4: up-left
    expect(coords).toContainEqual([3, 1]); // dir 5: up-right
  });

  test("adjacency is symmetric", () => {
    const field = createField(5, 5);
    const a = field[2][2];
    const b = field[3][2]; // a's right neighbour

    const adjA = getAdjacentHexes(a, field);
    const adjB = getAdjacentHexes(b, field);

    expect(adjA).toContain(b);
    expect(adjB).toContain(a);
  });
});

describe("Hex - Water Detection", () => {
  test("hex adjacent to inactive hex is near water", () => {
    const field = createField(5, 5);
    field[3][2].active = false; // make one neighbour water
    expect(isNearWater(field[2][2], field)).toBe(true);
  });

  test("hex with all active neighbours is not near water", () => {
    const field = createField(5, 5);
    expect(isNearWater(field[2][2], field)).toBe(false);
  });

  test("inactive hex is not near water (it IS water)", () => {
    const field = createField(5, 5);
    field[2][2].active = false;
    expect(isNearWater(field[2][2], field)).toBe(false);
  });
});

describe("Hex - Derived Properties", () => {
  test("isFree: active, no object, no unit", () => {
    const hex = createHex(0, 0);
    expect(isFree(hex)).toBe(true);
  });

  test("isFree: false when has object", () => {
    const hex = createHex(0, 0);
    hex.objectInside = "pine";
    expect(isFree(hex)).toBe(false);
  });

  test("isFree: false when has unit", () => {
    const hex = createHex(0, 0);
    hex.unit = { currentHex: hex, strength: 1, readyToMove: true };
    expect(isFree(hex)).toBe(false);
  });

  test("isFree: false when inactive", () => {
    const hex = createHex(0, 0, false);
    expect(isFree(hex)).toBe(false);
  });

  test("containsTree: pine", () => {
    const hex = createHex(0, 0);
    hex.objectInside = "pine";
    expect(containsTree(hex)).toBe(true);
  });

  test("containsTree: palm", () => {
    const hex = createHex(0, 0);
    hex.objectInside = "palm";
    expect(containsTree(hex)).toBe(true);
  });

  test("containsTree: tower is not a tree", () => {
    const hex = createHex(0, 0);
    hex.objectInside = "tower";
    expect(containsTree(hex)).toBe(false);
  });

  test("containsBuilding: town, tower, farm, strong_tower", () => {
    const buildings = ["town", "tower", "farm", "strong_tower"] as const;
    for (const b of buildings) {
      const hex = createHex(0, 0);
      hex.objectInside = b;
      expect(containsBuilding(hex)).toBe(true);
    }
  });

  test("containsBuilding: tree is not a building", () => {
    const hex = createHex(0, 0);
    hex.objectInside = "pine";
    expect(containsBuilding(hex)).toBe(false);
  });

  test("containsTower: tower and strong_tower", () => {
    const hex = createHex(0, 0);
    hex.objectInside = "tower";
    expect(containsTower(hex)).toBe(true);
    hex.objectInside = "strong_tower";
    expect(containsTower(hex)).toBe(true);
    hex.objectInside = "town";
    expect(containsTower(hex)).toBe(false);
  });
});

describe("Hex - Neighbour Queries", () => {
  test("getFriendlyNeighbours returns same-fraction active hexes", () => {
    const field = createField(5, 5);
    field[2][2].fraction = 0;
    field[3][2].fraction = 0; // friendly
    field[1][2].fraction = 1; // enemy
    field[2][3].fraction = NEUTRAL_FRACTION; // neutral

    const friendly = getFriendlyNeighbours(field[2][2], field);
    expect(friendly.length).toBe(1);
    expect(friendly[0]).toBe(field[3][2]);
  });

  test("getEnemyNeighbours excludes neutrals", () => {
    const field = createField(5, 5);
    field[2][2].fraction = 0;
    field[3][2].fraction = 1; // enemy
    field[1][2].fraction = NEUTRAL_FRACTION; // neutral — not enemy

    const enemies = getEnemyNeighbours(field[2][2], field);
    expect(enemies.length).toBe(1);
    expect(enemies[0]).toBe(field[3][2]);
  });
});

describe("Hex - Invariants", () => {
  test("hex fraction is within valid range", () => {
    const hex = createHex(0, 0);
    expect(hex.fraction).toBeGreaterThanOrEqual(0);
    expect(hex.fraction).toBeLessThan(11);
  });

  test("default hex is neutral", () => {
    const hex = createHex(0, 0);
    expect(hex.fraction).toBe(NEUTRAL_FRACTION);
  });
});
