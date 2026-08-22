// Tests derived from economy.allium
// Covers: hex income, hex tax, province profit, farm cost escalation, bankruptcy

import { describe, test, expect } from "bun:test";
import { createHex } from "../src/domain/hex";
import {
  getHexIncome,
  getHexTax,
  getUnitTax,
  getProvinceIncome,
  getProvinceTaxes,
  getProvinceProfit,
  countFarms,
  getCurrentFarmCost,
} from "../src/domain/economy";
import type { Hex, Province, Unit } from "../src/domain/types";

function makeProvince(hexes: Hex[], money: number = 10): Province {
  return { hexes: new Set(hexes), money, fraction: 0 };
}

function placeUnit(hex: Hex, strength: number): Unit {
  const unit: Unit = { currentHex: hex, strength, readyToMove: true };
  hex.unit = unit;
  return unit;
}

describe("Economy - Hex Income", () => {
  test("empty hex yields 1", () => {
    expect(getHexIncome(createHex(0, 0))).toBe(1);
  });

  test("pine tree yields 0", () => {
    const hex = createHex(0, 0);
    hex.objectInside = "pine";
    expect(getHexIncome(hex)).toBe(0);
  });

  test("palm tree yields 0", () => {
    const hex = createHex(0, 0);
    hex.objectInside = "palm";
    expect(getHexIncome(hex)).toBe(0);
  });

  test("farm yields 5 (4 farm + 1 base)", () => {
    const hex = createHex(0, 0);
    hex.objectInside = "farm";
    expect(getHexIncome(hex)).toBe(5);
  });

  test("tower yields 1 (base income, not a tree)", () => {
    const hex = createHex(0, 0);
    hex.objectInside = "tower";
    expect(getHexIncome(hex)).toBe(1);
  });

  test("town yields 1 (base income)", () => {
    const hex = createHex(0, 0);
    hex.objectInside = "town";
    expect(getHexIncome(hex)).toBe(1);
  });
});

describe("Economy - Hex Tax", () => {
  test("empty hex: no tax", () => {
    expect(getHexTax(createHex(0, 0))).toBe(0);
  });

  test("tower: tax 1", () => {
    const hex = createHex(0, 0);
    hex.objectInside = "tower";
    expect(getHexTax(hex)).toBe(1);
  });

  test("strong_tower: tax 6", () => {
    const hex = createHex(0, 0);
    hex.objectInside = "strong_tower";
    expect(getHexTax(hex)).toBe(6);
  });

  test("hex with peasant: tax 2", () => {
    const hex = createHex(0, 0);
    placeUnit(hex, 1);
    expect(getHexTax(hex)).toBe(2);
  });

  test("hex with spearman: tax 6", () => {
    const hex = createHex(0, 0);
    placeUnit(hex, 2);
    expect(getHexTax(hex)).toBe(6);
  });

  test("hex with baron: tax 18", () => {
    const hex = createHex(0, 0);
    placeUnit(hex, 3);
    expect(getHexTax(hex)).toBe(18);
  });

  test("hex with knight: tax 36", () => {
    const hex = createHex(0, 0);
    placeUnit(hex, 4);
    expect(getHexTax(hex)).toBe(36);
  });

  test("farm has no tax", () => {
    const hex = createHex(0, 0);
    hex.objectInside = "farm";
    expect(getHexTax(hex)).toBe(0);
  });
});

describe("Economy - Unit Tax", () => {
  test("strength 1 = 2", () => expect(getUnitTax(1)).toBe(2));
  test("strength 2 = 6", () => expect(getUnitTax(2)).toBe(6));
  test("strength 3 = 18", () => expect(getUnitTax(3)).toBe(18));
  test("strength 4 = 36", () => expect(getUnitTax(4)).toBe(36));
  test("invalid strength = 0", () => expect(getUnitTax(0)).toBe(0));
});

describe("Economy - Province Income/Tax/Profit", () => {
  test("province with 3 empty hexes has income 3", () => {
    const hexes = [createHex(0, 0), createHex(1, 0), createHex(2, 0)];
    const p = makeProvince(hexes);
    expect(getProvinceIncome(p)).toBe(3);
  });

  test("province with farm has income 6 (1 + 5)", () => {
    const h1 = createHex(0, 0);
    const h2 = createHex(1, 0);
    h2.objectInside = "farm";
    expect(getProvinceIncome(makeProvince([h1, h2]))).toBe(6);
  });

  test("province with tree has reduced income", () => {
    const h1 = createHex(0, 0);
    const h2 = createHex(1, 0);
    h2.objectInside = "pine";
    expect(getProvinceIncome(makeProvince([h1, h2]))).toBe(1); // 1 + 0
  });

  test("province taxes from tower", () => {
    const h1 = createHex(0, 0);
    const h2 = createHex(1, 0);
    h2.objectInside = "tower";
    expect(getProvinceTaxes(makeProvince([h1, h2]))).toBe(1);
  });

  test("province taxes from unit", () => {
    const h1 = createHex(0, 0);
    const h2 = createHex(1, 0);
    placeUnit(h2, 2); // spearman
    expect(getProvinceTaxes(makeProvince([h1, h2]))).toBe(6);
  });

  test("profit = income - taxes", () => {
    const h1 = createHex(0, 0); // income 1
    const h2 = createHex(1, 0); // income 1
    const h3 = createHex(2, 0);
    h3.objectInside = "farm"; // income 5
    placeUnit(h1, 1); // tax 2
    const p = makeProvince([h1, h2, h3]);
    // Income: 1 + 1 + 5 = 7, Tax: 2, Profit: 5
    expect(getProvinceProfit(p)).toBe(5);
  });

  test("negative profit (expenses > income)", () => {
    const h1 = createHex(0, 0);
    const h2 = createHex(1, 0);
    placeUnit(h1, 4); // knight: tax 36
    // Income: 2, Tax: 36, Profit: -34
    expect(getProvinceProfit(makeProvince([h1, h2]))).toBe(-34);
  });
});

describe("Economy - Farm Cost Escalation", () => {
  test("0 farms: cost 12", () => {
    const p = makeProvince([createHex(0, 0), createHex(1, 0)]);
    expect(getCurrentFarmCost(p)).toBe(12);
  });

  test("1 farm: cost 14", () => {
    const h1 = createHex(0, 0);
    h1.objectInside = "farm";
    const p = makeProvince([h1, createHex(1, 0)]);
    expect(getCurrentFarmCost(p)).toBe(14);
  });

  test("3 farms: cost 18", () => {
    const hexes = [createHex(0, 0), createHex(1, 0), createHex(2, 0), createHex(3, 0)];
    hexes[0].objectInside = "farm";
    hexes[1].objectInside = "farm";
    hexes[2].objectInside = "farm";
    const p = makeProvince(hexes);
    expect(getCurrentFarmCost(p)).toBe(18); // 12 + 3*2
  });

  test("countFarms counts correctly", () => {
    const hexes = [createHex(0, 0), createHex(1, 0), createHex(2, 0)];
    hexes[0].objectInside = "farm";
    hexes[2].objectInside = "farm";
    expect(countFarms(makeProvince(hexes))).toBe(2);
  });
});
