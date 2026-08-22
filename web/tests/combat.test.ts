// Tests derived from combat.allium
// Covers: defense calculation, adjacent projection, attack resolution, knight rule

import { describe, test, expect } from "bun:test";
import { createHex, getAdjacentHexes } from "../src/domain/hex";
import { buildingDefense, getDefenseNumber, canUnitAttackHex } from "../src/domain/combat";
import type { Hex, Unit } from "../src/domain/types";

function createField(width: number, height: number): Hex[][] {
  const field: Hex[][] = [];
  for (let i = 0; i < width; i++) {
    field[i] = [];
    for (let j = 0; j < height; j++) {
      field[i][j] = createHex(i, j, true, 0);
    }
  }
  return field;
}

function placeUnit(hex: Hex, strength: number): Unit {
  const unit: Unit = { currentHex: hex, strength, readyToMove: true };
  hex.unit = unit;
  return unit;
}

describe("Combat - Building Defense", () => {
  test("town has defense 1", () => {
    const hex = createHex(0, 0);
    hex.objectInside = "town";
    expect(buildingDefense(hex)).toBe(1);
  });

  test("tower has defense 2", () => {
    const hex = createHex(0, 0);
    hex.objectInside = "tower";
    expect(buildingDefense(hex)).toBe(2);
  });

  test("strong_tower has defense 3", () => {
    const hex = createHex(0, 0);
    hex.objectInside = "strong_tower";
    expect(buildingDefense(hex)).toBe(3);
  });

  test("empty hex has defense 0", () => {
    const hex = createHex(0, 0);
    expect(buildingDefense(hex)).toBe(0);
  });

  test("tree has defense 0", () => {
    const hex = createHex(0, 0);
    hex.objectInside = "pine";
    expect(buildingDefense(hex)).toBe(0);
  });
});

describe("Combat - Defense Number", () => {
  test("empty hex with no neighbours has defense 0", () => {
    const field = createField(5, 5);
    // Make all neighbours enemy so they don't contribute
    for (const n of getAdjacentHexes(field[2][2], field)) {
      n.fraction = 1;
    }
    expect(getDefenseNumber(field[2][2], field)).toBe(0);
  });

  test("hex with unit uses unit strength", () => {
    const field = createField(5, 5);
    for (const n of getAdjacentHexes(field[2][2], field)) {
      n.fraction = 1;
    }
    placeUnit(field[2][2], 3);
    expect(getDefenseNumber(field[2][2], field)).toBe(3);
  });

  test("hex with tower uses tower defense", () => {
    const field = createField(5, 5);
    for (const n of getAdjacentHexes(field[2][2], field)) {
      n.fraction = 1;
    }
    field[2][2].objectInside = "tower";
    expect(getDefenseNumber(field[2][2], field)).toBe(2);
  });

  test("takes max of unit and building", () => {
    const field = createField(5, 5);
    for (const n of getAdjacentHexes(field[2][2], field)) {
      n.fraction = 1;
    }
    field[2][2].objectInside = "town"; // defense 1
    placeUnit(field[2][2], 2); // defense 2
    expect(getDefenseNumber(field[2][2], field)).toBe(2);
  });

  test("adjacent friendly unit projects defense", () => {
    const field = createField(5, 5);
    // field[2][2] is empty, friendly neighbour field[3][2] has unit
    placeUnit(field[3][2], 3);
    expect(getDefenseNumber(field[2][2], field)).toBe(3);
  });

  test("adjacent friendly tower projects defense", () => {
    const field = createField(5, 5);
    field[3][2].objectInside = "strong_tower";
    expect(getDefenseNumber(field[2][2], field)).toBe(3);
  });

  test("adjacent enemy does NOT project defense", () => {
    const field = createField(5, 5);
    field[3][2].fraction = 1; // enemy
    placeUnit(field[3][2], 4);
    expect(getDefenseNumber(field[2][2], field)).toBe(0);
  });

  test("ignoreUnit excludes attacker from adjacent defense", () => {
    const field = createField(5, 5);
    const attacker = placeUnit(field[3][2], 3);
    // field[2][2] is the target, attacker is adjacent and friendly
    // Without ignore: defense = 3 (from adjacent attacker)
    // With ignore: defense = 0
    expect(getDefenseNumber(field[2][2], field, attacker)).toBe(0);
  });

  test("defense is max across all sources", () => {
    const field = createField(5, 5);
    field[2][2].objectInside = "town"; // 1
    placeUnit(field[3][2], 2); // adjacent unit: 2
    field[1][2].objectInside = "strong_tower"; // adjacent building: 3
    expect(getDefenseNumber(field[2][2], field)).toBe(3);
  });
});

describe("Combat - Attack Resolution", () => {
  test("strength 2 can attack defense 1", () => {
    const field = createField(5, 5);
    field[2][2].fraction = 1; // enemy target
    field[2][2].objectInside = "town"; // defense 1
    // Isolate from friendly projection
    for (const n of getAdjacentHexes(field[2][2], field)) {
      if (n !== field[2][2]) n.fraction = 0; // attacker's side
    }
    expect(canUnitAttackHex(2, field[2][2], field)).toBe(true);
  });

  test("strength 1 cannot attack defense 1", () => {
    const field = createField(5, 5);
    field[2][2].fraction = 1;
    field[2][2].objectInside = "town"; // defense 1
    for (const n of getAdjacentHexes(field[2][2], field)) {
      n.fraction = 1;
    }
    expect(canUnitAttackHex(1, field[2][2], field)).toBe(false);
  });

  test("strength 2 cannot attack defense 2", () => {
    const field = createField(5, 5);
    field[2][2].fraction = 1;
    field[2][2].objectInside = "tower"; // defense 2
    for (const n of getAdjacentHexes(field[2][2], field)) {
      n.fraction = 1;
    }
    expect(canUnitAttackHex(2, field[2][2], field)).toBe(false);
  });

  test("knight (strength 4) always wins regardless of defense", () => {
    const field = createField(5, 5);
    field[2][2].fraction = 1;
    field[2][2].objectInside = "strong_tower"; // defense 3
    placeUnit(field[2][2], 4); // defending knight: defense 4
    // Total defense = max(3, 4) = 4
    // Knight always wins in Generic ruleset
    expect(canUnitAttackHex(4, field[2][2], field)).toBe(true);
  });

  test("strength 3 cannot attack hex defended by knight", () => {
    const field = createField(5, 5);
    field[2][2].fraction = 1;
    for (const n of getAdjacentHexes(field[2][2], field)) {
      n.fraction = 1;
    }
    placeUnit(field[2][2], 4); // defending knight: defense 4
    expect(canUnitAttackHex(3, field[2][2], field)).toBe(false);
  });

  test("empty undefended hex can be attacked by peasant", () => {
    const field = createField(5, 5);
    field[2][2].fraction = 1; // enemy
    for (const n of getAdjacentHexes(field[2][2], field)) {
      n.fraction = 1;
    }
    expect(canUnitAttackHex(1, field[2][2], field)).toBe(true);
  });
});
