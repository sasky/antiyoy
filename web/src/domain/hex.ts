// Hex grid operations derived from hex-grid.allium
import type { Hex, ObjectType } from "./types";
import { NEUTRAL_FRACTION } from "./types";

export function createHex(
  index1: number,
  index2: number,
  active: boolean = true,
  fraction: number = NEUTRAL_FRACTION
): Hex {
  return {
    index1,
    index2,
    active,
    fraction,
    objectInside: "none",
    unit: null,
    blockFromExpanding: false,
  };
}

/** Get the 6 adjacent hexes for a hex in the offset grid. */
export function getAdjacentHexes(
  hex: Hex,
  field: (Hex | null)[][]
): Hex[] {
  const { index1: i, index2: j } = hex;
  const neighbours: Hex[] = [];
  const directions: [number, number][] = [
    [i + 1, j],     // 0: right
    [i, j + 1],     // 1: down-right
    [i - 1, j + 1], // 2: down-left
    [i - 1, j],     // 3: left
    [i, j - 1],     // 4: up-left
    [i + 1, j - 1], // 5: up-right
  ];
  for (const [ni, nj] of directions) {
    if (ni >= 0 && ni < field.length && nj >= 0 && nj < field[0].length) {
      const n = field[ni][nj];
      if (n) neighbours.push(n);
    }
  }
  return neighbours;
}

export function isFree(hex: Hex): boolean {
  return hex.active && hex.objectInside === "none" && hex.unit === null;
}

export function isNearWater(hex: Hex, field: (Hex | null)[][]): boolean {
  if (!hex.active) return false;
  return getAdjacentHexes(hex, field).some((n) => !n.active);
}

export function containsTree(hex: Hex): boolean {
  return hex.objectInside === "pine" || hex.objectInside === "palm";
}

export function containsBuilding(hex: Hex): boolean {
  return (
    hex.objectInside === "town" ||
    hex.objectInside === "tower" ||
    hex.objectInside === "farm" ||
    hex.objectInside === "strong_tower"
  );
}

export function containsTower(hex: Hex): boolean {
  return hex.objectInside === "tower" || hex.objectInside === "strong_tower";
}

export function getFriendlyNeighbours(
  hex: Hex,
  field: (Hex | null)[][]
): Hex[] {
  return getAdjacentHexes(hex, field).filter(
    (n) => n.active && n.fraction === hex.fraction
  );
}

export function getEnemyNeighbours(
  hex: Hex,
  field: (Hex | null)[][]
): Hex[] {
  return getAdjacentHexes(hex, field).filter(
    (n) =>
      n.active &&
      n.fraction !== hex.fraction &&
      n.fraction !== NEUTRAL_FRACTION
  );
}
