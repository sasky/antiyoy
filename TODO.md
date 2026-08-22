# Antiyoy TypeScript Port — Status & TODO

_Reconstructed 2026-08-22 from the code, specs, and tests in `web/` (the original
session's progress notes were lost — nothing was ever written to the repo, and the
old Claude session data from 30 March has been cleaned up)._

## What this project is

A TypeScript/web port of Antiyoy (the Java/libGDX Android game in `android/`).
The port lives in `web/`, runs on **Bun**, and follows a **spec-first** approach:
game rules are captured as Allium specs in `web/specs/`, then implemented as pure
domain modules in `web/src/domain/` with Bun tests in `web/tests/`.

- Ruleset: **Generic** (knight always wins, slay-style economy)
- Player is always fraction 0; fraction 7 is neutral; others are AI
- Run tests: `cd web && bun test` — **111 tests, all passing** (verified 2026-08-22)

## Done ✅

**Specs (9/9 core rule areas)** — `web/specs/*.allium`
hex-grid, units, provinces, combat, economy, buildings, trees, turns, campaign.

**Domain layer (partial)** — `web/src/domain/`

| Module | Covers | Tests |
|---|---|---|
| `types.ts` | All constants (costs, taxes, defense, spawn chances) + interfaces | — |
| `hex.ts` | Offset-grid adjacency, water detection, free/tree/building/tower checks, friendly/enemy neighbours | `hex.test.ts` |
| `province.ts` | Flood-fill detection, capital place/find, split on hex loss (money to largest fragment, orphan building destruction), merge on hex gain (money pooling) | `province.test.ts` |
| `combat.ts` | Defense number (max of own/adjacent units + buildings), `canUnitAttackHex` incl. knight-always-wins | `combat.test.ts` |
| `economy.ts` | Hex/province income, taxes, profit, farm counting, escalating farm cost | `economy.test.ts` |
| `level-loader.ts` | JSON level → field grid + provinces + game state | `level-loader.test.ts` |

**Level data** — `web/src/data/levels/level-1.json`
23×23, 223 hexes, 3 factions, easy, no fog (based on original Antiyoy level 71).

## Not started ❌ (specs exist, no implementation)

In rough dependency order:

1. **`units.ts`** — from `units.allium`
   - `reachable_hexes`: BFS up to `MOVE_LIMIT` (4) through friendly hexes, one enemy hex at path end only
   - `UnitMovesToHex`: attack validation via combat, tree cut / grave clear on arrival, `readyToMove` handling
   - Merging (combined strength ≤ 4; merged unit ready only if both were ready)
   - `PurchaseUnit` (cost = strength × 10, spawns ready to move)
2. **`buildings.ts`** — from `buildings.allium`
   - BuildTower (15) / BuildStrongTower (35) / BuildFarm (12 + 2·existing, must touch town or farm) / PlantTree (10, palm near water else pine) — all with requires-checks and money deduction
3. **`trees.ts`** — from `trees.allium`
   - Tree expansion phase: palm spread (30%, near water), pine spread (20%, ≥2 tree neighbours), `blockFromExpanding` for new spawns, unblock at end
   - Graves → trees (palm near water, else pine)
   - Inject RNG so it's testable
4. **`turns.ts`** — from `turns.allium` (the orchestration layer)
   - TurnStart phases: tree expansion (turn 0 only) → ready units → graves-to-trees → apply profit to province money → bankruptcy (money < 0 → 0, all units become graves) → alone-unit starvation (no friendly neighbours → grave)
   - EndTurn: unready units, win/lose check, `next_turn` skipping eliminated factions
   - **Capture wiring**: nothing currently calls `splitProvince`/`mergeProvinces` when a unit takes an enemy hex — that glue lives here (or in a `game.ts` engine module)
5. **Economy mutations** — `economy.ts` has only pure getters; the rules that change money (apply profit, tree-cut reward +3, bankruptcy) still need doing (probably as part of turns.ts)
6. **AI** — no spec and no code (specs explicitly exclude AI decisions). Needs a simple heuristic AI for fractions 1+ before level 1 is playable.
7. **Rendering / UI** — nothing exists. `package.json` points at `index.ts` which doesn't exist. Needs: canvas hex renderer, input (select/move/buy/build), end-turn button, money display.
8. **Campaign shell** — from `campaign.allium`: victory/defeat screens, retry, level select; author more levels (only level-1 exists).

## Known loose ends in existing code

- `level-loader.ts:74-79` — per-province starting money from level data is stubbed; every province just gets `STARTING_MONEY` (10)
- `types.ts` `Game` has no field/provinces reference — a top-level `GameState` shape is still to be decided
- No `units`/`turns`/`trees`/`buildings` tests (nothing to test yet)

## Housekeeping

- [ ] **`git init` + first commit** — the project is NOT under version control; this is how the progress got lost once already. (`~/Sasky/` → sasky account, cam@sasky.nz, per global git rules)
- [ ] Keep this TODO.md updated at the end of each session
