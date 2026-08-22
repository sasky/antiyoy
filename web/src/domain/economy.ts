// Economy operations derived from economy.allium
import type { Hex, Province, Unit } from "./types";
import {
  FARM_INCOME,
  TREE_CUT_REWARD,
  TAX_TOWER,
  TAX_STRONG_TOWER,
  UNIT_TAX,
} from "./types";
import { containsTree } from "./hex";

/** Income from a single hex. Trees yield 0, farms yield 5, others yield 1. */
export function getHexIncome(hex: Hex): number {
  if (containsTree(hex)) return 0;
  if (hex.objectInside === "farm") return FARM_INCOME + 1; // 4 + 1 base
  return 1;
}

/** Tax from a single hex (unit upkeep + tower upkeep). */
export function getHexTax(hex: Hex): number {
  if (hex.unit) return getUnitTax(hex.unit.strength);
  if (hex.objectInside === "tower") return TAX_TOWER;
  if (hex.objectInside === "strong_tower") return TAX_STRONG_TOWER;
  return 0;
}

/** Unit upkeep by strength. */
export function getUnitTax(strength: number): number {
  return UNIT_TAX[strength] ?? 0;
}

/** Province income = sum of hex incomes. */
export function getProvinceIncome(province: Province): number {
  let income = 0;
  for (const hex of province.hexes) {
    income += getHexIncome(hex);
  }
  return income;
}

/** Province taxes = sum of hex taxes. */
export function getProvinceTaxes(province: Province): number {
  let taxes = 0;
  for (const hex of province.hexes) {
    taxes += getHexTax(hex);
  }
  return taxes;
}

/** Province profit = income - taxes. */
export function getProvinceProfit(province: Province): number {
  return getProvinceIncome(province) - getProvinceTaxes(province);
}

/** Count farms in a province. */
export function countFarms(province: Province): number {
  let count = 0;
  for (const hex of province.hexes) {
    if (hex.objectInside === "farm") count++;
  }
  return count;
}

/** Current farm cost = base + 2 * existing farms. */
export function getCurrentFarmCost(province: Province): number {
  return 12 + countFarms(province) * 2;
}
