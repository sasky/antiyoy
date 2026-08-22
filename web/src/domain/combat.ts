// Combat operations derived from combat.allium
import type { Hex, Unit } from "./types";
import {
  DEFENSE_TOWN,
  DEFENSE_TOWER,
  DEFENSE_STRONG_TOWER,
} from "./types";
import { getAdjacentHexes } from "./hex";

/** Get the defense value of a building on a hex. */
export function buildingDefense(hex: Hex): number {
  switch (hex.objectInside) {
    case "town":
      return DEFENSE_TOWN;
    case "tower":
      return DEFENSE_TOWER;
    case "strong_tower":
      return DEFENSE_STRONG_TOWER;
    default:
      return 0;
  }
}

/**
 * Calculate the defense number of a hex.
 * Defense = max of:
 *   - own unit strength
 *   - own building defense
 *   - adjacent friendly unit strength (excluding ignoreUnit)
 *   - adjacent friendly building defense
 */
export function getDefenseNumber(
  hex: Hex,
  field: (Hex | null)[][],
  ignoreUnit: Unit | null = null
): number {
  let defense = buildingDefense(hex);

  if (hex.unit && hex.unit !== ignoreUnit) {
    defense = Math.max(defense, hex.unit.strength);
  }

  const adjacent = getAdjacentHexes(hex, field);
  for (const n of adjacent) {
    if (n.active && n.fraction === hex.fraction) {
      defense = Math.max(defense, buildingDefense(n));
      if (n.unit && n.unit !== ignoreUnit) {
        defense = Math.max(defense, n.unit.strength);
      }
    }
  }

  return defense;
}

/**
 * Can a unit attack a hex? (Generic ruleset)
 * Strength > defense, OR Knight (strength 4) always wins.
 */
export function canUnitAttackHex(
  unitStrength: number,
  hex: Hex,
  field: (Hex | null)[][],
  attackingUnit: Unit | null = null
): boolean {
  if (unitStrength === 4) return true; // Knight always wins in Generic
  return unitStrength > getDefenseNumber(hex, field, attackingUnit);
}
