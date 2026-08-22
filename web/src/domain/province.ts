// Province operations derived from provinces.allium
import type { Hex, Province } from "./types";
import { STARTING_MONEY, NEUTRAL_FRACTION } from "./types";
import { getAdjacentHexes, containsBuilding } from "./hex";

/** Flood-fill to find all connected hexes of the same fraction. */
export function floodFill(
  start: Hex,
  field: (Hex | null)[][],
  visited: Set<Hex>
): Hex[] {
  const result: Hex[] = [];
  const queue: Hex[] = [start];
  visited.add(start);

  while (queue.length > 0) {
    const current = queue.pop()!;
    result.push(current);

    for (const neighbour of getAdjacentHexes(current, field)) {
      if (
        neighbour.active &&
        neighbour.fraction === start.fraction &&
        !visited.has(neighbour)
      ) {
        visited.add(neighbour);
        queue.push(neighbour);
      }
    }
  }

  return result;
}

/** Detect all provinces on the field. */
export function detectProvinces(field: (Hex | null)[][]): Province[] {
  const visited = new Set<Hex>();
  const provinces: Province[] = [];

  for (const row of field) {
    for (const hex of row) {
      if (!hex || !hex.active || hex.fraction === NEUTRAL_FRACTION || visited.has(hex)) {
        continue;
      }

      const connected = floodFill(hex, field, visited);

      if (connected.length >= 2) {
        const province: Province = {
          hexes: new Set(connected),
          money: STARTING_MONEY,
          fraction: hex.fraction,
        };
        provinces.push(province);
      }
    }
  }

  // Ensure each province has a capital
  for (const province of provinces) {
    if (!hasCapital(province)) {
      placeCapital(province);
    }
  }

  return provinces;
}

/** Check if province has a capital (town). */
export function hasCapital(province: Province): boolean {
  for (const hex of province.hexes) {
    if (hex.objectInside === "town") return true;
  }
  return false;
}

/** Place a capital on a random hex in the province. */
export function placeCapital(province: Province): void {
  for (const hex of province.hexes) {
    if (hex.objectInside === "none" && hex.unit === null) {
      hex.objectInside = "town";
      return;
    }
  }
  // If no free hex, place on any hex (overwrite)
  const first = province.hexes.values().next().value;
  if (first) first.objectInside = "town";
}

/** Get the capital hex of a province. */
export function getCapital(province: Province): Hex | null {
  for (const hex of province.hexes) {
    if (hex.objectInside === "town") return hex;
  }
  return null;
}

/** Find the province containing a given hex. */
export function findProvinceByHex(
  hex: Hex,
  provinces: Province[]
): Province | null {
  for (const p of provinces) {
    if (p.hexes.has(hex)) return p;
  }
  return null;
}

/**
 * Destroy buildings on an orphaned hex (single hex, no province).
 * Buildings are removed; the hex keeps its fraction.
 */
export function destroyBuildingsOnOrphan(hex: Hex): void {
  if (containsBuilding(hex)) {
    hex.objectInside = "none";
  }
}

/**
 * Split a province after a hex is lost.
 * Returns the new provinces created from the fragments.
 * The largest fragment inherits the old money (unless capital was destroyed).
 */
export function splitProvince(
  lostHex: Hex,
  oldProvince: Province,
  field: (Hex | null)[][]
): Province[] {
  const visited = new Set<Hex>();
  visited.add(lostHex); // exclude the lost hex from flood-fill

  const fragments: Province[] = [];

  for (const neighbour of getAdjacentHexes(lostHex, field)) {
    if (
      !neighbour.active ||
      neighbour.fraction !== oldProvince.fraction ||
      visited.has(neighbour)
    ) {
      continue;
    }

    const connected = floodFill(neighbour, field, visited);

    if (connected.length >= 2) {
      const fragment: Province = {
        hexes: new Set(connected),
        money: 0,
        fraction: oldProvince.fraction,
      };
      fragments.push(fragment);
    } else if (connected.length === 1) {
      // Orphan hex — destroy buildings
      destroyBuildingsOnOrphan(connected[0]);
    }
  }

  // Money distribution: largest fragment gets old money
  // (unless capital was on the lost hex — then money is lost)
  if (fragments.length > 0 && lostHex.objectInside !== "town") {
    let largest = fragments[0];
    for (const f of fragments) {
      if (f.hexes.size > largest.hexes.size) largest = f;
    }
    largest.money = oldProvince.money;
  }

  // Ensure each fragment has a capital
  for (const f of fragments) {
    if (!hasCapital(f)) {
      placeCapital(f);
    }
  }

  return fragments;
}

/**
 * Merge provinces that now touch through a gained hex.
 * Returns the merged province.
 */
export function mergeProvinces(
  gainedHex: Hex,
  provinces: Province[],
  field: (Hex | null)[][]
): Province | null {
  const touchingProvinces: Province[] = [];

  for (const neighbour of getAdjacentHexes(gainedHex, field)) {
    if (neighbour.active && neighbour.fraction === gainedHex.fraction) {
      const p = findProvinceByHex(neighbour, provinces);
      if (p && !touchingProvinces.includes(p)) {
        touchingProvinces.push(p);
      }
    }
  }

  if (touchingProvinces.length === 0) return null;

  // Merge all touching provinces + the gained hex
  const merged: Province = {
    hexes: new Set([gainedHex]),
    money: 0,
    fraction: gainedHex.fraction,
  };

  for (const p of touchingProvinces) {
    merged.money += p.money;
    for (const hex of p.hexes) {
      merged.hexes.add(hex);
    }
  }

  // Ensure capital
  if (!hasCapital(merged)) {
    placeCapital(merged);
  }

  return merged;
}
