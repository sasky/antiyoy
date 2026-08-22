// Tests derived from provinces.allium
// Covers: flood-fill, province detection, split, merge, capital, orphans

import { describe, test, expect } from "bun:test";
import { createHex } from "../src/domain/hex";
import {
  floodFill,
  detectProvinces,
  hasCapital,
  placeCapital,
  getCapital,
  findProvinceByHex,
  splitProvince,
  mergeProvinces,
  destroyBuildingsOnOrphan,
} from "../src/domain/province";
import { NEUTRAL_FRACTION } from "../src/domain/types";
import type { Hex, Province } from "../src/domain/types";

function createField(width: number, height: number): Hex[][] {
  const field: Hex[][] = [];
  for (let i = 0; i < width; i++) {
    field[i] = [];
    for (let j = 0; j < height; j++) {
      field[i][j] = createHex(i, j, true, NEUTRAL_FRACTION);
    }
  }
  return field;
}

describe("Province - Flood Fill", () => {
  test("fills connected same-fraction hexes", () => {
    const field = createField(5, 5);
    field[2][2].fraction = 0;
    field[3][2].fraction = 0;
    field[2][3].fraction = 0;

    const visited = new Set<Hex>();
    const result = floodFill(field[2][2], field, visited);
    expect(result.length).toBe(3);
  });

  test("stops at different fraction", () => {
    const field = createField(5, 5);
    field[2][2].fraction = 0;
    field[3][2].fraction = 1; // different fraction

    const visited = new Set<Hex>();
    const result = floodFill(field[2][2], field, visited);
    expect(result.length).toBe(1);
  });

  test("stops at inactive hexes", () => {
    const field = createField(5, 5);
    field[2][2].fraction = 0;
    field[3][2].fraction = 0;
    field[3][2].active = false; // water

    const visited = new Set<Hex>();
    const result = floodFill(field[2][2], field, visited);
    expect(result.length).toBe(1);
  });

  test("respects visited set", () => {
    const field = createField(5, 5);
    field[2][2].fraction = 0;
    field[3][2].fraction = 0;

    const visited = new Set<Hex>();
    visited.add(field[3][2]); // pre-visited

    const result = floodFill(field[2][2], field, visited);
    expect(result.length).toBe(1);
  });
});

describe("Province - Detection", () => {
  test("detects province of 2+ connected hexes", () => {
    const field = createField(5, 5);
    field[2][2].fraction = 0;
    field[3][2].fraction = 0;

    const provinces = detectProvinces(field);
    expect(provinces.length).toBe(1);
    expect(provinces[0].hexes.size).toBe(2);
  });

  test("single hex does not form province", () => {
    const field = createField(5, 5);
    field[2][2].fraction = 0;

    const provinces = detectProvinces(field);
    expect(provinces.length).toBe(0);
  });

  test("detects multiple provinces", () => {
    const field = createField(5, 5);
    // Province 1: fraction 0
    field[0][0].fraction = 0;
    field[1][0].fraction = 0;
    // Province 2: fraction 1
    field[4][4].fraction = 1;
    field[3][4].fraction = 1;

    const provinces = detectProvinces(field);
    expect(provinces.length).toBe(2);
  });

  test("disconnected same-fraction hexes form separate provinces", () => {
    const field = createField(5, 5);
    // Group A
    field[0][0].fraction = 0;
    field[1][0].fraction = 0;
    // Group B (disconnected from A)
    field[4][4].fraction = 0;
    field[3][4].fraction = 0;

    const provinces = detectProvinces(field);
    expect(provinces.length).toBe(2);
  });

  test("neutral hexes are ignored", () => {
    const field = createField(5, 5);
    // All neutral — no provinces
    const provinces = detectProvinces(field);
    expect(provinces.length).toBe(0);
  });

  test("each province gets starting money", () => {
    const field = createField(5, 5);
    field[2][2].fraction = 0;
    field[3][2].fraction = 0;

    const provinces = detectProvinces(field);
    expect(provinces[0].money).toBe(10);
  });

  test("each province gets a capital", () => {
    const field = createField(5, 5);
    field[2][2].fraction = 0;
    field[3][2].fraction = 0;

    const provinces = detectProvinces(field);
    expect(hasCapital(provinces[0])).toBe(true);
  });
});

describe("Province - Capital", () => {
  test("placeCapital sets town on free hex", () => {
    const h1 = createHex(0, 0, true, 0);
    const h2 = createHex(1, 0, true, 0);
    const p: Province = { hexes: new Set([h1, h2]), money: 10, fraction: 0 };

    placeCapital(p);
    const capital = getCapital(p);
    expect(capital).not.toBeNull();
    expect(capital!.objectInside).toBe("town");
  });

  test("hasCapital returns false when no town", () => {
    const h1 = createHex(0, 0, true, 0);
    const h2 = createHex(1, 0, true, 0);
    const p: Province = { hexes: new Set([h1, h2]), money: 10, fraction: 0 };
    expect(hasCapital(p)).toBe(false);
  });

  test("hasCapital returns true when town exists", () => {
    const h1 = createHex(0, 0, true, 0);
    h1.objectInside = "town";
    const h2 = createHex(1, 0, true, 0);
    const p: Province = { hexes: new Set([h1, h2]), money: 10, fraction: 0 };
    expect(hasCapital(p)).toBe(true);
  });
});

describe("Province - Split", () => {
  test("losing a bridge hex splits into two provinces", () => {
    // Layout: A - B - C (linear chain)
    // If B is lost, A and C become separate (both orphans since < 2)
    const field = createField(5, 5);
    field[1][2].fraction = 0;
    field[2][2].fraction = 0; // bridge
    field[3][2].fraction = 0;

    const oldProvince: Province = {
      hexes: new Set([field[1][2], field[2][2], field[3][2]]),
      money: 20,
      fraction: 0,
    };

    // Lose the bridge hex
    field[2][2].fraction = 1;
    const fragments = splitProvince(field[2][2], oldProvince, field);

    // Each side has only 1 hex — they become orphans, not provinces
    expect(fragments.length).toBe(0);
  });

  test("losing edge hex keeps province intact", () => {
    // Layout: A - B - C (lose C)
    const field = createField(5, 5);
    field[1][2].fraction = 0;
    field[2][2].fraction = 0;
    field[3][2].fraction = 0;

    const oldProvince: Province = {
      hexes: new Set([field[1][2], field[2][2], field[3][2]]),
      money: 30,
      fraction: 0,
    };

    field[3][2].fraction = 1; // lose edge hex
    const fragments = splitProvince(field[3][2], oldProvince, field);

    expect(fragments.length).toBe(1);
    expect(fragments[0].hexes.size).toBe(2);
  });

  test("largest fragment inherits money", () => {
    const field = createField(5, 5);
    // Big group: 3 hexes
    field[0][0].fraction = 0;
    field[1][0].fraction = 0;
    field[0][1].fraction = 0;
    // Bridge to small group
    field[2][2].fraction = 0; // this will be lost
    // Small group: 2 hexes
    field[3][2].fraction = 0;
    field[4][2].fraction = 0;

    const allHexes = [field[0][0], field[1][0], field[0][1], field[2][2], field[3][2], field[4][2]];
    const oldProvince: Province = {
      hexes: new Set(allHexes),
      money: 50,
      fraction: 0,
    };

    field[2][2].fraction = 1;
    const fragments = splitProvince(field[2][2], oldProvince, field);

    // Find largest fragment
    const largest = fragments.reduce((a, b) =>
      a.hexes.size > b.hexes.size ? a : b
    );
    expect(largest.money).toBe(50);
  });
});

describe("Province - Merge", () => {
  test("gaining hex between two provinces merges them", () => {
    const field = createField(5, 5);
    // Province A
    field[1][2].fraction = 0;
    field[1][2].objectInside = "town";
    const h1 = field[1][2];
    // Province B
    field[3][2].fraction = 0;
    field[3][2].objectInside = "town";
    const h2 = field[3][2];

    const pA: Province = { hexes: new Set([h1, createField(5,5)[0][2]]), money: 15, fraction: 0 };
    // Need real adjacency - use a simpler test
    const provA: Province = { hexes: new Set([field[1][2]]), money: 15, fraction: 0 };
    const provB: Province = { hexes: new Set([field[3][2]]), money: 25, fraction: 0 };
    const provinces = [provA, provB];

    // Gain the bridge hex
    field[2][2].fraction = 0;
    const merged = mergeProvinces(field[2][2], provinces, field);

    expect(merged).not.toBeNull();
    expect(merged!.money).toBe(40); // 15 + 25
    expect(merged!.hexes.has(field[2][2])).toBe(true);
  });
});

describe("Province - Orphan Hex", () => {
  test("building destroyed on orphan hex", () => {
    const hex = createHex(0, 0, true, 0);
    hex.objectInside = "tower";
    destroyBuildingsOnOrphan(hex);
    expect(hex.objectInside).toBe("none");
  });

  test("tree not destroyed on orphan hex", () => {
    const hex = createHex(0, 0, true, 0);
    hex.objectInside = "pine";
    destroyBuildingsOnOrphan(hex);
    expect(hex.objectInside).toBe("pine"); // trees aren't buildings
  });
});

describe("Province - findProvinceByHex", () => {
  test("finds province containing hex", () => {
    const h1 = createHex(0, 0, true, 0);
    const h2 = createHex(1, 0, true, 0);
    const p: Province = { hexes: new Set([h1, h2]), money: 10, fraction: 0 };

    expect(findProvinceByHex(h1, [p])).toBe(p);
  });

  test("returns null for hex not in any province", () => {
    const h1 = createHex(0, 0, true, 0);
    const h2 = createHex(1, 0, true, 0);
    const h3 = createHex(2, 0, true, 0);
    const p: Province = { hexes: new Set([h1, h2]), money: 10, fraction: 0 };

    expect(findProvinceByHex(h3, [p])).toBeNull();
  });
});
