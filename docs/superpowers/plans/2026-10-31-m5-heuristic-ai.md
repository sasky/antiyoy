# M5 — Heuristic AI (Java Generic chain, Easy to Balancer): Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Rival fractions play like Antiyoy's AI at five difficulties (Easy, Normal, Hard, Expert, Balancer; Master maps to Balancer), chosen per level, under the same simulation and invariant tests as the random AI, with the player able to watch what rivals did.

**Architecture:** The Java AI is imperative: it walks its provinces and units and acts as it goes. The port keeps that shape by planning a whole turn against a scratch copy of the state: every action goes through `antiyoy_core::apply` on the copy, so only legal commands are ever recorded, and the recorded list is then handed out one command at a time through the existing `Ai::next_command`. The difficulty chain becomes a `Brain` trait whose default methods are the Java base class; each difficulty overrides exactly the methods Java overrides. All board queries the AI needs are pure functions over `State` in one module with their own tests.

**Tech Stack:** Rust, `antiyoy-core` only (no new dependencies). Reference: `android/core/src/yio/tro/antiyoy/ai/{AbstractAi, ArtificialIntelligence, ArtificialIntelligenceGeneric, AiEasy, AiNormalGenericRules, AiHardGenericRules, AiExpertGenericRules, AiBalancerGenericRules, AiFactory}.java`, with `gameplay/{Province, Hex, FieldManager, MoveZoneDetection, MassMarchManager}.java` for the helpers.

**Spec:** `docs/superpowers/specs/2026-10-30-mvp-roadmap-design.md` (§7 M5, MVP-3, MVP-10) and `docs/decisions.md` (R5, R16).

**Depends on:** M4 Task 1 (`Command::BuyUnitAttack`). Tasks 1–5 only need core; Task 6 needs the M4 HUD (`"Rivals are moving"` hint).

## Global Constraints

- `antiyoy-ai` depends on `antiyoy-core` only. The AI reads `State` and issues `Command`s; it never mutates the real state or reaches into core internals (`pub(crate)` items). Legality comes from core (`check`, `legal_moves`, `legal_commands`, `apply` on the scratch copy), never from a re-implementation of a rule.
- Determinism: every random choice uses the AI's own `GameRng`, seeded from the game seed and the fraction; no `HashMap` iteration anywhere in the AI; the same seed replays the same game.
- Fidelity to the Java chain is the goal, Java's dead code is not: methods never called in Java are skipped and listed in the A-series decision. Where core's rules differ from Java (R5 purchases, R16 attacker-ignore in defence), core wins and the difference is logged.
- Budget (spec M5): planning one AI turn on the dev level takes under 100 ms in a release build; measured in the simulation and recorded in `docs/roadmap.md`.
- `cargo test -p antiyoy-core` stays under one second; the simulation runs in release.
- Shared checkout: `git status` before every commit, stage only the files the task names, never `git add -A`, repo identity, never push.

## Review Focus

- **A province whose capital is gone or that has no free hex**: Java's `getCapital()` falls back to the first hex; the port must never index an empty list or unwrap a missing capital. Pinned in Task 2 (`capital_or_first` test) and Task 5 (simulation never panics across seeds).
- **A planned command that is no longer legal** (should not happen, since the plan is replayed on the same state; but a bug here would crash a rival turn): `next_command` re-checks each command and ends the turn instead of returning an illegal one. Pinned in Task 1.
- **Provinces that merge or split mid-turn**: indices shift while the AI iterates; the loops must re-read `state.provinces` each iteration and skip provinces that changed fraction. Pinned in Task 3 (province loop test with a capture that merges two provinces).
- **An AI turn that never ends** (Java's `while` loops are bounded by money; a port bug could loop): every loop is also bounded by a step counter, and `plan_turn` caps the plan at 400 commands plus `EndTurn`. Pinned in Task 1.
- **Pacing on the web with a long rival turn**: 11 fractions each taking dozens of actions would make the player wait; the game applies rival commands at a fixed cadence but collapses to instant after 60 commands per rival. Pinned in Task 6.

---

### Task 1: Difficulty, factory and the plan-per-turn harness

**Files:**
- Modify: `crates/ai/src/lib.rs`, `crates/levels/src/lib.rs:27-34` (`Difficulty` gains `Balancer`, `Master`)
- Create: `crates/ai/src/heuristic/mod.rs`, `crates/ai/src/heuristic/cx.rs`

**Interfaces:**
- Consumes: `antiyoy_core::{State, Command, GameRng, apply, check, legal_commands}`.
- Produces:
  - `antiyoy_ai::Difficulty { Easy, Normal, Hard, Expert, Balancer, Master }` with `pub fn from_code(code: u8) -> Option<Difficulty>` (0–5, the Java `Difficulty` constants) and `pub fn code(self) -> u8`. `antiyoy_levels::Difficulty` gains `Balancer`, `Master` (serde `snake_case`) and `pub fn code(self) -> u8` with the same numbering.
  - `pub fn make_ai(difficulty: Difficulty, fraction: u8, seed: u64) -> Box<dyn Ai + Send + Sync>`: `Master` → the Balancer brain (A-series decision). `Ai` gains the bounds `Send + Sync` on the trait (RandomAi already satisfies them).
  - `heuristic::cx::Cx { pub state: State, pub fraction: u8, pub rng: GameRng, pub out: Vec<Command>, pub units_built: u32 }` with `pub fn exec(&mut self, cmd: Command) -> bool` (applies to the scratch state; on `Ok` pushes `cmd` to `out` and returns true; never called with `EndTurn`), `pub fn steps(&self) -> usize` (= `out.len()`), `pub const MAX_STEPS: usize = 400`.
  - `heuristic::Brain` trait (methods defined in Task 3) with `fn make_move(&mut self, cx: &mut Cx)`.
  - `heuristic::HeuristicAi<B: Brain> { brain: B, fraction: u8, seed: u64, plan: VecDeque<Command>, turn_key: (u32, u8) }` with `pub fn new(brain: B, fraction: u8, seed: u64) -> Self` and `impl Ai`: on a new `(round, current_turn)` key, `plan_turn(&state)`: clone the state into a `Cx` with `GameRng::seeded(seed ^ (round as u64) << 8 ^ fraction as u64)`, call `brain.make_move(&mut cx)`, take `cx.out`, append `Command::EndTurn`; then pop commands one per call, returning `EndTurn` immediately if `check(state, cmd)` fails for a popped command (and log nothing: the AI crate has no logger; count it in `pub skipped: u32` for tests).
  - A `NullBrain` (test-only) whose `make_move` does nothing, and a `GreedyBrain` (test-only) that executes the first non-`EndTurn` legal command up to 500 times, to exercise the cap.

- [ ] **Step 1: Failing tests** (`crates/ai/src/lib.rs` and `heuristic/mod.rs` `#[cfg(test)]`)

`Difficulty::from_code(4) == Some(Difficulty::Balancer)`, `from_code(6) == None`, `Difficulty::Master.code() == 5`; `antiyoy_levels::Difficulty::Balancer.code() == 4` and `serde_json::from_str::<antiyoy_levels::Difficulty>("\"master\"")` parses. `HeuristicAi::new(NullBrain, 1, 1).next_command(&state_at_fraction_1) == Command::EndTurn`. With `GreedyBrain` on the dev level at fraction 1's turn: the number of non-`EndTurn` commands returned before `EndTurn` is at most `Cx::MAX_STEPS`, and every returned command passes `check` on a state that applies them in order. `skipped == 0` after that run.

- [ ] **Step 2: Run to fail, implement, run to pass**

Run: `cargo test -p antiyoy-ai --lib` and `cargo test -p antiyoy-levels` → PASS.

- [ ] **Step 3: Commit**

```bash
git add crates/ai/src/lib.rs crates/ai/src/heuristic/mod.rs crates/ai/src/heuristic/cx.rs crates/levels/src/lib.rs
git commit -m "ai: difficulty codes, factory, and the plan-per-turn harness over a scratch state"
```

### Task 2: Board queries the Java AI uses

**Files:**
- Create: `crates/ai/src/heuristic/query.rs`

**Interfaces:**
- Consumes: `antiyoy_core::{State, Field, Coord, Object, Unit, Province, legal_moves, MoveKind, combat::{defense_number, can_unit_attack_hex, building_defense}, economy::{province_profit, count_farms, current_farm_cost}, rules::{unit_tax, unit_price, PRICE_TOWER, PRICE_STRONG_TOWER, PRICE_FARM, FARM_COST_INCREMENT, TAX_STRONG_TOWER, NEUTRAL_FRACTION, MAX_FRACTIONS}}`.
- Produces (all `pub fn`, pure, over `&State` or `&Field`, deterministic order = sorted coordinates unless stated):
  - `provinces_of(state, fraction) -> Vec<usize>`; `capital_or_first(state, pi) -> Coord` (Java `getCapital`).
  - `ready_units(state, fraction) -> Vec<Coord>` (province by province, each province's hexes in order).
  - `unit_moves(state, from) -> Vec<Coord>` = targets of `legal_moves` with kind `Move` (own hexes without unit or building) and kind `Attack`; excludes `Merge` (Java `excludeFriendlyUnits/BuildingsFromMoveZone`); `unit_merges(state, from) -> Vec<Coord>` = kind `Merge`.
  - `attackable(state, moves: &[Coord], fraction) -> Vec<Coord>` (hexes in `moves` not of `fraction`).
  - `purchase_attack_targets(state, pi, strength) -> Vec<Coord>`: distinct active hexes adjacent to the province with a different fraction where `check(state, Command::BuyUnitAttack { from: capital_or_first, at, strength })` is `Ok` (Java `detectMoveZone(capital, strength)` with the near-infinite limit, filtered to enemy hexes).
  - `free_for_unit(hex) -> bool` (no unit, no building: Java `nothingBlocksWayForUnit`); `is_free(hex)` (no object, no unit).
  - `in_perimeter(state, c) -> bool` (an adjacent active hex of another fraction that belongs to a province); `defended_by_tower(field, c) -> bool`; `enemy_hexes_near(field, c) -> usize`; `friendly_hexes_near(field, c) -> usize`; `has_supportive_object_nearby(field, c, object) -> bool` (the hex itself or an adjacent same-fraction hex holds `object`).
  - `predicted_defense_gain_by_new_tower(field, c) -> i32` (Java: +1 if `c` is not tower-defended, +1 per adjacent same-fraction hex not tower-defended, −1 per adjacent hex that contains a tower).
  - `nearby_provinces_of_province(state, pi) -> Vec<usize>` and `nearby_provinces_of_hex(state, c) -> Vec<usize>` (Java's pattern: for each direction i, the adjacent hex, that hex's neighbour in direction i, and its neighbour in direction i+1; non-neutral, different fraction, in a province; deduplicated, in discovery order).
  - `army_strength(state, pi) -> i32`; `units_in_province(state, pi) -> usize`; `profit(state, pi) -> i32`; `extra_farm_cost(state, pi) -> i32` (= `FARM_COST_INCREMENT × farms`); `current_farm_price(state, pi) -> i32`; `can_ai_afford_unit(state, pi, strength, turns_to_survive) -> bool` (= `money + turns × (profit − unit_tax(strength)) >= 0`; Java default `turns = strength + 1`); `has_money_for_tower/strong_tower/farm(state, pi) -> bool`.
  - `is_hex_good_for_farm(state, c) -> bool`; `good_farm_hexes(state, pi) -> Vec<Coord>`.
  - `attack_allure(field, c, fraction) -> i32` (adjacent active hexes of `fraction`); `attack_allure_balancer(field, c, fraction) -> i32` (+5 per adjacent own town, ×2 when the target holds a farm); `hex_attractive_to_baron(state, attackable: &[Coord], strength) -> Option<Coord>` (first with a Tower; or a StrongTower when strength 4; else the first tower-defended).
  - `most_attractive_hex(state, attackable: &[Coord], fraction, strength, allure: fn(&Field, Coord, u8) -> i32) -> Option<Coord>` (baron rule first, then max allure, first wins ties).
  - `player_hex_count(state) -> [usize; MAX_FRACTIONS as usize]` (hexes in provinces per fraction, neutral excluded).
  - `units_nearby_balancer(field, c, fraction) -> usize` (Java's literal condition: adjacent own hexes containing both a unit and a tower; effectively zero, ported literally and logged).
  - `predict_defense_gain_with_unit(field, at, unit_from, strength) -> i32`, `is_hex_defended_by_something_else_expert(field, hex, unit_from) -> bool`, `is_hex_defended_by_something_else_balancer(field, hex, unit_from) -> bool` (Java: `defense_number(hex, ignore None) − defense_number(hex, ignore unit) < 2`, false when the unit contributes nothing), `unit_can_move_safely(field, unit_from, defended_fn) -> bool` (≤ 3 adjacent own perimeter hexes left undefended).
  - `march_step(state, from, target) -> Option<Coord>`: among `unit_moves` of kind Move onto own hexes that are empty or hold a tree, the one with the smallest BFS distance (through own hexes) to `target` (Java `MassMarchManager` for one unit).
  - `perimeter_hexes(state, pi) -> Vec<Coord>`.

- [ ] **Step 1: Failing tests**

Build boards with `Field::filled` + `new_state` as the core tests do (copy the small `Board` builder into `crates/ai/src/heuristic/test_board.rs` under `#[cfg(test)]`). Pin at least: `predicted_defense_gain_by_new_tower` on a 7-hex own cluster with no towers = 7 at the centre, and 7 − 1 − 6 after a tower is placed on a neighbour (the −1 for the tower hex, and each hex it defends no longer counts); `in_perimeter` true next to a rival province hex and false next to neutral land; `nearby_provinces_of_hex` finds a rival province two hexes away in a straight line and not one three away; `can_ai_afford_unit` with money 10, profit 2, strength 1 (tax 2) and turns 2 → true, strength 2 (tax 6) → false; `purchase_attack_targets` on the M4 `attack_board` returns `[(2,4)]` for strength 1 after the rival tower is removed and `[]` with it; `hex_attractive_to_baron` prefers the Tower hex; `most_attractive_hex` picks the hex with more own neighbours; `march_step` moves one hex toward a target four hexes away; `capital_or_first` on a province without a town returns its first hex.

- [ ] **Step 2: Run to fail, implement, run to pass**

Run: `cargo test -p antiyoy-ai --lib query` → PASS.

- [ ] **Step 3: Commit**

```bash
git add crates/ai/src/heuristic/query.rs crates/ai/src/heuristic/test_board.rs crates/ai/src/heuristic/mod.rs
git commit -m "ai: pure board queries from the Java AI (perimeter, defence gain, affordability, allure, march)"
```

### Task 3: The base brain and Easy, Normal, Hard

**Files:**
- Create: `crates/ai/src/heuristic/base.rs`, `crates/ai/src/heuristic/easy.rs`, `crates/ai/src/heuristic/normal.rs`, `crates/ai/src/heuristic/hard.rs`
- Modify: `crates/ai/src/heuristic/mod.rs` (`Brain` trait, exports), `crates/ai/src/lib.rs` (`make_ai` arms)

**Interfaces:**
- Consumes: Task 1 `Cx`, Task 2 queries.
- Produces the `Brain` trait. Every method has a default body in `base.rs` that is the Java `ArtificialIntelligence` + `ArtificialIntelligenceGeneric` behaviour; difficulties override only what Java overrides. Signatures (all take `&mut self, cx: &mut Cx`; `pi` is a province index into `cx.state.provinces`, re-validated by the caller):
  - `make_move(cx)`: default `move_units; spend_money_and_merge_units` (Easy, Normal).
  - `move_units(cx)`: for each coord in `ready_units` (snapshotted at the start): skip if the unit is gone or not ready; `moves = unit_moves`; skip if empty; `pi = province_index_at` else skip; `decide_about_unit(cx, unit, &moves, pi)`.
  - `decide_about_unit(cx, unit: Coord, moves: &[Coord], pi)`: Java base: if strength ≤ 2 and `clean_some_palms` → return; `attackable = attackable(moves)`; if any → move to `most_attractive_hex(.., attack_allure)`; else if not `clean_some_trees` and `in_perimeter(unit)` → `push_unit_to_better_defense`.
  - `clean_some_palms(cx, unit, moves, pi) -> bool`, `clean_some_trees(cx, unit, moves, pi) -> bool` (first own hex in `moves` holding a palm / any tree → `Move`).
  - `push_unit_to_better_defense(cx, unit, pi)`: first adjacent own free hex with `enemy_hexes_near == 0` → `Move`.
  - `spend_money_and_merge_units(cx)`: `for i in 0..` while `i < provinces.len()`: if `provinces[i].fraction == cx.fraction` → `spend_money(cx, i); merge_units(cx, i)`.
  - `spend_money(cx, pi)`: Generic default `try_to_build_towers; try_to_build_farms; try_to_build_units` (Easy overrides to skip farms).
  - `try_to_build_towers(cx, pi)`: while `has_money_for_tower` and `find_hex_that_needs_tower` is `Some(h)` → `exec(BuildTower { at: h })`, break if `exec` fails.
  - `find_hex_that_needs_tower(cx, pi) -> Option<Coord>`: first province hex where `need_tower_on_hex`.
  - `need_tower_on_hex(cx, c) -> bool`: active, free, `predicted_defense_gain_by_new_tower >= 5`.
  - `try_to_build_farms(cx, pi)`: return if `extra_farm_cost > 80`; while `has_money_for_farm`: return unless `is_ok_to_build_new_farm`; `h = find_good_hex_for_farm` else return; `exec(BuildFarm { at: h })`, break on failure.
  - `is_ok_to_build_new_farm(cx, pi) -> bool`: `money > 2 × current_farm_price` → true; else false when `find_hex_that_needs_tower` is `Some`; else true.
  - `find_good_hex_for_farm(cx, pi) -> Option<Coord>`: a uniformly random element of `good_farm_hexes` via `cx.rng.below`.
  - `try_to_build_units(cx, pi)`: Java base: `try_to_build_units_on_palms`; for strength 1..=4: break unless `can_ai_afford_unit(strength, strength + 1)`; while `can_province_build_unit(strength)`: break unless `try_to_attack_with_strength(strength)`; then kick-start: if `can_province_build_unit(1)` and `units_in_province <= 1` → `try_to_attack_with_strength(1)`.
  - `try_to_build_units_on_palms(cx, pi)`: return unless `can_ai_afford_unit(1, 2)`; while `can_province_build_unit(1)`: buy a peasant on every own palm hex where `BuyUnit { at, strength: 1 }` is legal; stop when none was bought.
  - `can_province_build_unit(cx, pi, strength) -> bool` (= money ≥ price; Java's build limit only applies with diplomacy, so always allowed otherwise).
  - `try_to_attack_with_strength(cx, pi, strength) -> bool`: `targets = purchase_attack_targets`; false if empty; `best = most_attractive_hex(targets, attack_allure)`; `exec(BuyUnitAttack { from: capital_or_first, at: best, strength })`.
  - `try_to_build_unit_inside_province(cx, pi, strength) -> bool`: first province hex with `free_for_unit` → `exec(BuyUnit { at, strength })`.
  - `merge_units(cx, pi)`: for each province hex with a ready unit: `try_to_merge_with_someone`.
  - `try_to_merge_with_someone(cx, unit, pi)`: first `unit_merges` target where `merge_conditions` → `exec(Move)`.
  - `merge_conditions(cx, pi, unit, target) -> bool`: target unit ready, merged strength ≤ 4 (core guarantees in `legal_moves`), `can_ai_afford_unit(merged, merged + 1)`.
  - `move_afk_units(cx)`: for each ready unit whose province has more than 20 hexes → `move_afk_unit`.
  - `move_afk_unit(cx, unit, pi)`: random element of `unit_moves` → `Move`.
  - `most_attractive_hex(cx, attackable, pi, strength) -> Option<Coord>` (delegates to the query with `attack_allure`).
  - `units_built` bookkeeping: `cx.units_built += 1` on every successful purchase.
  - `Easy`: `decide_about_unit` = `clean_some_trees` else a random move; `try_to_build_units` = palms skipped, for strength 1..=4 while affordable `try_to_build_unit_inside_province`, then the kick-start; `try_to_build_towers` does nothing; `spend_money` = towers (no-op) + units (no farms: Easy extends the non-Generic base); `merge_conditions` additionally requires both strengths 1; `merge_units` runs only with probability 0.25 per province.
  - `Normal`: `decide_about_unit` returns with probability 0.5 before the base; `try_to_build_units` = palms, then inside-province purchases per strength while affordable, then kick-start.
  - `Hard`: `make_move` adds `move_afk_units` at the end; `try_to_build_towers` builds a StrongTower instead when `has_money_for_strong_tower`, on the same hexes.

- [ ] **Step 1: Failing behaviour tests** (`crates/ai/src/heuristic/base.rs` and each difficulty file, `#[cfg(test)]`, using `test_board` and `HeuristicAi`)

Collect a whole turn with `fn turn(brain, state) -> Vec<Command>` (drive `next_command` until `EndTurn`). Pin: a lone peasant two hexes from a neutral hex and no towers → base brain's turn contains a `Move` onto a non-own hex (attack) and ends with `EndTurn`; a province with money 30, a free hex whose tower gain is ≥ 5 → the base brain's turn starts with `BuildTower` there, Easy's turn contains no `BuildTower`; Hard with money 40 on the same board → `BuildStrongTower`; Normal with seed 1 over 20 seeded runs skips roughly half the unit decisions (count turns whose first command is not a `Move` between 5 and 15 of 20); money 10 and one unit → the kick-start buys onto an enemy hex (`BuyUnitAttack`) when one is adjacent, else `BuyUnit` inside (Easy/Normal) and nothing for the base when no attack target exists; after a `BuyUnitAttack` that joins two own provinces, `spend_money_and_merge_units` continues without panicking (province list shrank mid-loop).

- [ ] **Step 2: Run to fail, implement, run to pass**

Run: `cargo test -p antiyoy-ai --lib heuristic` → PASS.

- [ ] **Step 3: Commit**

```bash
git add crates/ai/src/heuristic/ crates/ai/src/lib.rs
git commit -m "ai: port the Java AI base and Easy, Normal and Hard brains"
```

### Task 4: Expert and Balancer

**Files:**
- Create: `crates/ai/src/heuristic/expert.rs`, `crates/ai/src/heuristic/balancer.rs`
- Modify: `crates/ai/src/heuristic/mod.rs`, `crates/ai/src/lib.rs` (`make_ai` arms: Expert, Balancer, Master → Balancer)

**Interfaces:**
- `Expert` (Java `AiExpertGenericRules`) overrides: `make_move` = move, spend and merge, afk; `decide_about_unit` = palms first (strength ≤ 2), then `try_to_attack_something` when attackable, else trees, else perimeter push; `try_to_attack_something(cx, unit, pi, attackable)` = return unless `unit_can_move_safely(field, unit, is_hex_defended_by_something_else_expert)`, then move to `most_attractive_hex`; `move_afk_unit` = pick a random perimeter hex of the province (`perimeter_hexes`), `march_step` toward it, falling back to the base random move when no step exists; `try_to_build_units` = palms, then for strength 1..=4: break unless `can_ai_afford_unit(strength, strength + 1)`; if `can_province_build_unit` and `try_to_attack_with_strength` succeeded, restart from strength 1 (Java `i = 0`); then kick-start; `try_to_build_towers` = towers while `has_money_for_tower` and a hex needs one, then strong towers while `province_can_afford_strong_tower` and `find_hex_for_strong_tower` is `Some` (`BuildStrongTower` on a hex that currently holds a Tower: core rejects building on a non-free hex, so this upgrade needs `Command::BuildStrongTower` to accept replacing an own Tower — see Step 0); `find_hex_for_strong_tower` = first province hex holding a Tower where `needs_strong_tower_on_hex`; `needs_strong_tower_on_hex(cx, pi, c)` = some `nearby_provinces_of_hex(c)` has more than half this province's hex count; `province_can_afford_strong_tower` = `has_money_for_strong_tower` and `profit − TAX_STRONG_TOWER >= 5`; `need_tower_on_hex` threshold 4.
- `Balancer` (Java `AiBalancerGenericRules`, extends Expert) overrides: `make_move` = move, spend and merge, `check_to_kill_redundant_units`, afk; `check_to_kill_redundant_units(cx)`: for each own province, if every unit is ready and some unit has strength ≥ 3 → `kill_redundant_units(pi)`: while `money >= 10` and `profit >= 0`: strongest non-knight unit → `BuyUnit { at: its hex, strength: 1 }` (a merge), stop when none or `exec` fails; `is_ok_to_build_new_farm` = money > 2 × farm price → true; else false if any nearby province's army is more than twice ours; else false if a hex needs a tower; else true; `decide_about_unit` = palms (≤ 2), then trees, then attack via `try_to_attack_something`, else perimeter push; `push_unit_to_better_defense` = first adjacent own free hex with `predict_defense_gain_with_unit >= 3`; `try_to_attack_something` = safe-move check with the Balancer defended-fn, then `most_attractive_hex` with `attack_allure_balancer`, skipping when `None`; `try_to_build_units` = palms, `try_to_reinforce_units`, then per strength while `can_ai_afford_unit(strength, 5)` attack-purchases, then kick-start; `try_to_reinforce_units(cx, pi)`: for each own unit of strength < 4 whose `unit_moves` contain an enemy hex but whose `attackable` set is empty, and `can_ai_afford_unit(strength + 1, strength + 2)` → `BuyUnit { at: its hex, strength: 1 }`; `find_attackable_hexes` = the attackable set sorted by `units_nearby_balancer` descending, then by `player_hex_count` of the target's fraction descending (stable); `need_tower_on_hex` = active, free, `nearby_provinces_of_hex` non-empty, gain ≥ 3.
- Java dead code not ported: `hasSafePathToTown`, `predictDefenseLossWithoutUnit`, `checkToSwapUnitForTower`, `hexHasFriendlyBuildingNearby`, `provinceHasEnoughIncomeForUnit`'s commented variant.

- [ ] **Step 0: Core: upgrading a Tower to a StrongTower (Cam's call, see handoff)**

Source conflict. Java lets a strong tower replace an own Tower (`FieldManager.buildStrongTower` places over it; `SelectionManager.canBuildOnHex` allows the human to do it; the Expert AI's `findHexForStrongTower` only ever picks Tower hexes). `specs/buildings.allium` BuildStrongTower requires `hex.is_free`. Cam decides; the planner's recommendation is Java (the upgrade is a known Antiyoy move and the Expert and Balancer brains depend on it). If Cam agrees: amend `BuildStrongTower` to `requires: hex.is_free or hex.object_inside = tower`, change `buildings::check_build` so `StrongTower` accepts an own hex holding a `Tower` (still paying the full 35), add a spec-cited core test `upgrading_a_tower_to_a_strong_tower` (tower hex → `BuildStrongTower` succeeds, money −35, `invariants::check` ok; on a Farm hex it still fails with `HexNotFree`), log it as an R-series decision, and in M4's `intent::tray_targets` the FORTRESS item then also lights own Tower hexes. If Cam keeps the spec: Expert's strong-tower routine places strong towers only on free hexes that need a tower (same hex search as towers), logged in A5. Commit separately: `core: a strong tower may replace a tower (buildings.allium, decided by Cam)`.

- [ ] **Step 1: Failing behaviour tests**

Expert: a unit whose departure would leave four own perimeter hexes undefended does not attack (turn has no `Move` from it onto an enemy), while with one such hex it does; Expert with money 50, profit 12 and a Tower facing a large rival province → `BuildStrongTower` on that Tower's hex; Expert afk move on a 25-hex province moves one hex toward the perimeter. Balancer: `attack_allure_balancer` makes it attack the hex next to the enemy town over an otherwise equal hex; a province with all units ready, a baron, money 20 and profit ≥ 0 → `BuyUnit { strength: 1 }` on the baron (kill-redundant merge); a peasant facing enemies it cannot take gets reinforced (`BuyUnit { strength: 1 }` on its hex) when affordable; `need_tower_on_hex` false far from any rival province.

- [ ] **Step 2: Run to fail, implement, run to pass**

Run: `cargo test -p antiyoy-ai --lib` → PASS; `cargo test -p antiyoy-core` → PASS.

- [ ] **Step 3: Commit**

```bash
git add crates/ai/src/heuristic/ crates/ai/src/lib.rs
git commit -m "ai: port the Expert and Balancer brains; Master maps to Balancer"
```

### Task 5: Simulations, determinism, budget and the ladder report

**Files:**
- Modify: `crates/ai/tests/simulation.rs`
- Create: `crates/ai/tests/ladder.rs`

**Interfaces:**
- `simulation.rs` gains `fn play_with(ais: &mut [Box<dyn Ai + Send + Sync>], seed) -> Outcome` where `ais[f]` plays fraction `f` (fraction 0 included: in the simulation the human seat is also an AI), and three tests:
  - `heuristic_play_keeps_every_invariant`: for each `Difficulty` in `[Easy, Normal, Hard, Expert, Balancer]`, for seeds `[1, 2, 42]`, all three fractions on the dev level play 200 rounds with `invariants::check` after every command; asserts `commands > 100` and `captures > 0`; prints the outcome line.
  - `heuristic_same_seed_replays_identically`: Balancer × 3 fractions, seed 7, twice → equal states.
  - `ai_turn_planning_budget`: for Balancer on the dev level, measure `Instant::now()` around each `plan_turn` (expose `HeuristicAi::plan_len()` and time the first `next_command` call of each turn) over 50 turns; assert the maximum under 100 ms in release and print the maximum and mean. Skip the assertion (print only) when `cfg!(debug_assertions)`.
- `ladder.rs`: `#[test] #[ignore] fn difficulty_ladder_report()`: for each ordered pair of difficulties, 10 seeds, fraction 1 vs fraction 2 (fraction 0 on Easy as a bystander), 300 rounds; prints a win-rate matrix. Run by hand: `cargo test -p antiyoy-ai --release --test ladder -- --ignored --nocapture`. Non-gating.

- [ ] **Step 1: Write the tests, run in release**

Run: `cargo test -p antiyoy-ai --release --test simulation` → PASS with outcome lines; `cargo test -p antiyoy-ai --release --test ladder -- --ignored --nocapture` → a matrix where Balancer beats Easy in most seeds (report, do not assert).

- [ ] **Step 2: Record the numbers**

Write the planning time (max and mean) and one line per difficulty from the simulation output into `docs/roadmap.md` (budget table: `AI turn, dev level, release native`; and an `M5 notes` section with the ladder matrix).

- [ ] **Step 3: Commit**

```bash
git add crates/ai/tests/simulation.rs crates/ai/tests/ladder.rs docs/roadmap.md
git commit -m "ai: heuristic simulations under invariants, determinism, planning budget, ladder report"
```

### Task 6: Game integration — per-level difficulty, pacing, overrides, decisions

**Files:**
- Modify: `crates/game/src/board.rs` (`GameRes.ais`, rival-turn pacing), `crates/game/src/main.rs` (difficulty override), `crates/game/src/platform.rs` (`ai_override`, `ai_instant`), `pwa/check.mjs` (pass `?ai=instant`), `docs/decisions.md` (A1–A8), `CLAUDE.md` (env vars), `docs/roadmap.md` (M5 row)

**Interfaces:**
- `GameRes.ais: Vec<Box<dyn Ai + Send + Sync>>` indexed by fraction (`fractions_quantity` entries; the human's slot holds a `RandomAi` that is never used), built by `make_ai(difficulty, fraction, seed ^ fraction)` where `difficulty = Difficulty::from_code(level.difficulty.code())`, overridden by `Platform.ai_override: Option<Difficulty>` from `ANTIYOY_AI=easy|normal|hard|expert|balancer` (native) or `?ai=<name>` (web).
- Pacing: `apply_ui_commands` no longer runs rival turns to completion. A new system `step_rivals` (Update, after `apply_ui_commands`) runs while `!game.is_human_turn() && status == Playing`: it applies the current rival's next command when `time.elapsed_secs() − last_step >= AI_STEP` (`pub const AI_STEP: f32 = 0.12`), bumps `game.version`, requests a redraw, and counts commands per rival turn; after `60` commands in one rival turn it applies the rest of that turn instantly. With `Platform.ai_instant` (`ANTIYOY_AI_INSTANT=1` or `?ai=instant`, and always in `check.mjs`), every rival turn runs instantly as today. The guard of 500 commands per rival turn stays.
- The HUD already shows `"Rivals are moving"` while `human_turn` is false (M4).
- Decisions `docs/decisions.md`, new `## AI` section: A1 plan-per-turn over a scratch state; A2 legality from core (R16 attacker-ignore means a few hexes Java would not attack are attackable here and vice versa); A3 iteration order (provinces in `state.provinces` order, hexes sorted); A4 Master → Balancer until `AiMaster` is ported; A5 dead Java code skipped (list); A6 `unitsNearby` ported literally; A7 diplomacy branches dropped; A8 Expert's afk march = one `march_step` toward a random perimeter hex; A9 rival pacing 0.12 s per command, instant after 60.

- [ ] **Step 1: Implement and verify natively**

Run: `ANTIYOY_AI=balancer cargo run --release -p antiyoy-game` → rivals act one step at a time after END TURN, the board updates each step, and the turn returns to the human within a few seconds; `ANTIYOY_AI_INSTANT=1` → immediate as before. Play the dev level on `ANTIYOY_AI=normal` to a win (not trivial) and on `balancer` (a real fight); note the experience in `docs/roadmap.md` M5 notes.

- [ ] **Step 2: Web**

Run: `pwa/build.sh 2>&1 | tail -6`; `pwa/serve.sh & PLAYWRIGHT_DIR=/Users/cam/Sasky/astro node pwa/check.mjs pwa/dist-shots/m5/web` → `errors: []` on both backends; open `http://127.0.0.1:8080/?ai=balancer` and end a turn to watch the pacing.

- [ ] **Step 3: Final gates and commit**

Run: `cargo test` → pass; `cargo test -p antiyoy-ai --release --test simulation` → pass; `cargo clippy --workspace --all-targets` → clean; `cargo fmt --all -- --check` → clean. Set the M5 row in `docs/roadmap.md` to `done` with the commit hash.

```bash
git add crates/game/src/board.rs crates/game/src/main.rs crates/game/src/platform.rs pwa/check.mjs docs/decisions.md CLAUDE.md docs/roadmap.md
git commit -m "M5: heuristic AI per level difficulty, paced rival turns, A-series decisions"
```
