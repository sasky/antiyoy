# M7 — Polish and performance: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The game feels finished within the MVP's scope: every state change on the board is animated briefly, the build stays inside the M3 budget, the HUD passes the spec's accessibility bar, and a human can QA it in ten minutes from a written script.

**Architecture:** Core already returns a `Vec<Event>` from every applied command; the game crate starts keeping them (`BoardEvents`) and a new `fx` module turns each batch into short transform tweens on the pieces `sync_board` just spawned (slide, pop) plus a few transient entities (capture rings, collapse ghosts, growing tent faces) that despawn when done. Everything is driven by elapsed time, so render-on-demand (V6) keeps working: the redraw policy runs at 30 fps while any fx is alive and drops to low power otherwise. Performance is re-measured with the M3 tooling and the accessibility checks are code (contrast tests, a touch-target audit the headless check reads), not opinions.

**Tech Stack:** Rust stable, Bevy `=0.20.1` (`Transform` tweens, `StandardMaterial` per transient ring, Bevy UI for the turn banner), `pwa/check.mjs` (Playwright through Chrome), `pwa/sizes.sh`.

**Spec:** `docs/superpowers/specs/2026-10-30-mvp-roadmap-design.md` (§7 M7, MVP-6, §8) with `docs/asset-spec.md` §Unit states, §Light Tent, §HUD, §Layouts & input, and `docs/decisions.md` (V4, V6, V9) and the budget in `docs/roadmap.md` §Budget.

**Depends on:** M4 (`hud/` plugin, `HudSnapshot`, `UiCommand`, `Layout`, `theme.rs`, `PointerOverUi`), M5 (`step_rivals`, `AI_STEP`, `ANTIYOY_AI_INSTANT` / `?ai=instant`), M6 (`Screen { Title, Levels, Playing }`, `?level=N` / `ANTIYOY_LEVEL`). Names below are the ones those plans produce; if a name changed during their execution, use the shipped one and keep this plan's behaviour.

**Carried from M6:** three small items (a LEVELS exit on the game-over overlay, rebuilding the title and level select when the save or level list changes under them, one `level_difficulty`) are listed in `docs/roadmap.md`, M6 notes, "Carried to M7".

**HUD decision (2026-10-31):** Cam kept Bevy UI (`docs/decisions.md` H13), so every task here builds on the Bevy UI HUD as M4 left it; no HTML-overlay variant applies. M4b already shipped the font subsets, the bundles without tonemapping lookup tables and the brotli sidecars, and `pwa/sizes.sh` now reports `first_load` (byte ceilings) and `all_in` (with fonts and icons; the 10 s ceiling, together with `check.mjs`'s `transferBytes`).

## Global Constraints

- Bevy pinned `=0.20.1`; check APIs in `~/.cargo/registry/src/*/bevy*-0.20.1` before use. No new dependencies without asking Cam.
- `antiyoy-core` is not touched by this milestone.
- Every animation lasts 120–250 ms (spec §7 M7; the only exception is the hold of the turn banner, Task 4, logged as a decision), is skipped or static under reduced motion (`Platform.reduced_motion`), and never requires continuous redraw after it ends (V6: idle means no `RequestRedraw` and the low-power update mode).
- Budget (`docs/roadmap.md`, confirmed by Cam 2026-10-31): first-load bytes ≤ 4,681,055 (WebGPU) / 5,260,946 (WebGL2); time to first frame ≤ 10 s in phone emulation at Fast 4G; AI turn on level 1 < 100 ms in a release native build; idle at 0 redraws; steady 30 fps while pulsing in phone emulation. Over budget is reported to Cam, never hidden.
- Accessibility (asset-spec §HUD, §Layouts & input): every touch target ≥ 44 css px on both axes; nothing hover-only; text contrast ≥ 4.5:1 for body and label text, ≥ 3:1 for text ≥ 24 px (WCAG 2.1 AA); disabled controls are exempt.
- Every timing or look not in the spec goes in `docs/decisions.md` as a V-series entry (next free numbers; V10 is taken); platform choices as D-series.
- Shared checkout: `git status` before every commit, stage only the files the task names, never `git add -A`, commit as the repo identity, never push.

## Review Focus

- **A burst of events** (an instant rival turn, or a human turn that captures a tower and kills a unit) must not leave hundreds of live fx entities or a frozen board: `plan` caps a batch at `MAX_FX = 48` (Task 1 test `a_batch_is_capped`), and every fx despawns at its end (Task 3 test `ring_despawns_and_frees_its_material`).
- **Undo mid-animation**: the board snaps to the restored state and no fx component outlives its piece; `attach_fx` only targets entities `BoardIndex::piece` returns this frame and `animate_fx` ignores missing entities (Task 2 native check "undo during a slide").
- **A skipped frame** (tab hidden, reactive stall): a tween evaluated at or past its end writes the exact final transform and removes itself, never a half-slid unit (Task 2 test `tween_past_end_is_final_and_removed`).
- **Reduced motion**: nothing moves between frames, the static ring marks ready units, the turn banner shows without fading, fps at rest ≤ 1 (Task 1 test `reduced_motion_keeps_only_the_banner`, Task 5 `SCENES=reduced` check).
- **Layout rebuild while the banner shows** (rotate during the first 600 ms of a turn): the HUD rebuild (M4 Task 8) recreates the banner from `HudSnapshot.turn_started`, so exactly one banner exists (Task 4 native check with rotation).

---

### Task 1: Event plumbing and the fx plan (pure logic)

**Files:**
- Create: `crates/game/src/fx.rs`
- Modify: `crates/game/src/board.rs` (`BoardEvents`, `BoardIndex::piece`, push events from `apply_ui_commands` and `step_rivals`), `crates/game/src/main.rs` (`mod fx`, `init_resource::<BoardEvents>()`)

**Interfaces:**
- Consumes: `antiyoy_core::Event` (all variants in `crates/core/src/command.rs`), `State`, `UndoStack::apply -> Result<Vec<Event>, RuleError>`, `GameRes { state, human, version }`.
- Produces:
  - `#[derive(Resource, Default)] pub struct BoardEvents(pub Vec<Event>)` in `board.rs`: `apply_ui_commands` appends the events of every accepted `UiCommand::Command` (nothing for `Undo`, `Restart` or the M6 screen commands); `step_rivals` appends the events of every rival command it applies. Drained by `fx::attach_fx` (Task 2) once per frame.
  - `impl BoardIndex { pub fn piece(&self, c: Coord) -> Option<Entity> }`.
  - `fx.rs` constants (seconds): `SLIDE: f32 = 0.16`, `POP: f32 = 0.20`, `MERGE: f32 = 0.15`, `RING: f32 = 0.25`, `COLLAPSE: f32 = 0.12`, `FACE: f32 = 0.20`, `BANNER_FADE: f32 = 0.25`, `BANNER_HOLD: f32 = 0.10` (banner total 0.60); `MAX_FX: usize = 48`.
  - `pub fn progress(now: f32, start: f32, dur: f32) -> f32` (clamped to 0..=1; `dur <= 0.0` → 1.0), `pub fn ease_out(x: f32) -> f32` (cubic, moved here from `board.rs`), `pub fn ease_in(x: f32) -> f32` (= `1 − ease_out(1 − x)`).
  - `#[derive(Clone, Copy, Debug, PartialEq)] pub enum Fx { Slide { at: Coord, from: Coord }, Pop { at: Coord, from_scale: f32, dur: f32 }, Ring { at: Coord, fraction: Option<u8>, r0: f32, r1: f32 }, Collapse { at: Coord, model: &'static str, fraction: Option<u8> }, TurnBanner }`.
  - `pub fn plan(events: &[Event], state: &State, human: u8, reduced_motion: bool) -> Vec<Fx>`, in event order, truncated to `MAX_FX`:
    - `UnitMoved { from, to }` → `Slide { at: to, from }`.
    - `UnitsMerged { at, .. }` → `Pop { at, from_scale: 0.85, dur: MERGE }`.
    - `UnitPurchased { at, .. }`, `Built { at, .. }`, `TreeSpawned { at, .. }`, `GraveBecameTree { at, .. }`, `CapitalPlaced { at }` → `Pop { at, from_scale: 0.0, dur: POP }`.
    - `UnitKilled { at, strength, grave, .. }` → `Collapse { at, model: <the unit model name for strength, from the unit dimension table in models.rs>, fraction }`, followed by `Pop { at, from_scale: 0.0, dur: POP }` when `grave` is true (the grave that replaces the unit grows in while the ghost shrinks); `fraction` is `fraction` is `from_fraction` of a `HexCaptured` at the same `at` in this batch, else the `fraction` of a `TurnStarted` in this batch (starvation deaths), else `None`.
    - `BuildingDestroyed { at, object }` → `Collapse { at, model: <building model name for object>, fraction }` with `fraction` found as above.
    - `HexCaptured { at, to_fraction, .. }` → `Ring { at, fraction: Some(to_fraction), r0: 0.60, r1: 1.00 }`.
    - `TreeCut { at, .. }`, `GraveCleared { at }` → `Ring { at, fraction: None, r0: 0.30, r1: 0.60 }`.
    - `TurnStarted { fraction, .. }` with `fraction == human` → `TurnBanner`, then one `Ring { at: capital, fraction: Some(human), r0: 0.60, r1: 1.20 }` per province of `human` in `state.provinces` order that has a capital.
    - `Income`, `Bankrupt`, `TurnEnded`, `GameOver` → nothing.
    - `reduced_motion` → only `TurnBanner` entries survive.

- [ ] **Step 1: Write the failing tests** (`fx.rs` `#[cfg(test)]`; build states with `Field::filled` as `tent.rs` does, or `antiyoy_levels::load_level(&bundled(1), 1)`)

```rust
#[test] fn progress_clamps_and_handles_zero_duration() { assert_eq!(progress(1.0, 0.0, 0.0), 1.0); assert_eq!(progress(0.0, 0.0, 1.0), 0.0); assert_eq!(progress(2.0, 0.0, 1.0), 1.0); assert!((progress(0.5, 0.0, 1.0) - 0.5).abs() < 1e-6); }
#[test] fn a_move_slides_the_arriving_piece() { /* UnitMoved{from a, to b} → [Slide{at: b, from: a}] */ }
#[test] fn a_capture_rings_the_hex_and_collapses_what_died() { /* [UnitMoved, UnitKilled{at: b, strength: 2}, HexCaptured{at: b, from_fraction: 1, to_fraction: 0}] → Slide, Collapse{model: "unit_2_spearman", fraction: Some(1)}, Ring{fraction: Some(0), r0: 0.6, r1: 1.0} in that order */ }
#[test] fn a_death_that_leaves_a_grave_pops_the_grave() { /* UnitKilled{at, strength: 1, grave: true} → [Collapse{..}, Pop{at, from_scale: 0.0, dur: POP}]; grave: false → [Collapse] only */ }
#[test] fn starvation_deaths_take_the_turn_fraction() { /* [TurnStarted{fraction: 1}, UnitKilled{at, strength: 1}] → Collapse fraction Some(1) */ }
#[test] fn the_humans_turn_start_banners_and_rings_each_capital() { /* TurnStarted{fraction: human} on a state with two human provinces → [TurnBanner, Ring, Ring] */ }
#[test] fn rivals_turn_start_is_silent() { /* TurnStarted{fraction: 1}, human 0 → [] */ }
#[test] fn reduced_motion_keeps_only_the_banner() { /* mixed batch, reduced_motion = true → every entry is TurnBanner */ }
#[test] fn a_batch_is_capped() { /* 100 UnitMoved events → len == MAX_FX */ }
#[test] fn all_durations_are_within_the_spec_range() { for d in [SLIDE, POP, MERGE, RING, COLLAPSE, FACE, BANNER_FADE] { assert!((0.12..=0.25).contains(&d), "{d}"); } }
```

- [ ] **Step 2: Run to verify they fail**

Run: `cargo test -p antiyoy-game fx::` → compile error (module missing).

- [ ] **Step 3: Implement `fx.rs` (constants, `progress`, easings, `Fx`, `plan`), `BoardEvents`, `BoardIndex::piece`, and the two push sites**

`apply_ui_commands`: `Ok(events) => { g.version += 1; board_events.0.extend(events); … }`. `step_rivals` (M5): extend with the events of each applied rival command. `board.rs` keeps using `ease_out` through `use crate::fx::ease_out`.

- [ ] **Step 4: Run to verify they pass**

Run: `cargo test -p antiyoy-game` → all pass; `cargo clippy -p antiyoy-game --all-targets` → clean.

- [ ] **Step 5: Commit**

```bash
git add crates/game/src/fx.rs crates/game/src/board.rs crates/game/src/main.rs
git commit -m "game: keep board events and plan fx from them (pure logic)"
```

### Task 2: Piece tweens: slide and pop, redraw integration, fx screenshot switch

**Files:**
- Modify: `crates/game/src/fx.rs` (components, `attach_fx`, `animate_fx`), `crates/game/src/board.rs` (`redraw_policy`, `log_frame_rate`), `crates/game/src/main.rs` (system order, `ANTIYOY_FX_SHOT` in `mod dev`), `CLAUDE.md` (env var line)

**Interfaces:**
- Consumes: `BoardEvents`, `fx::plan`, `BoardIndex::piece`, `board::world(c) -> Vec3`, `Platform.reduced_motion`, `Time`.
- Produces:
  - `#[derive(Component)] pub struct Slide { pub from: Vec3, pub home: Vec3, pub start: f32 }`: `animate_fx` sets `translation.x/z` to `from.lerp(home, ease_out(progress(now, start, SLIDE)))` (y untouched: `animate_units` owns the lift); at progress 1 it writes `home` exactly and removes the component.
  - `#[derive(Component)] pub struct Pop { pub from_scale: f32, pub start: f32, pub dur: f32 }`: `scale = Vec3::splat(lerp(from_scale, 1.0, ease_out(p)))` with a floor of `0.001` (never a zero scale); at p = 1 scale `ONE` and remove.
  - `#[derive(Component)] pub struct Transient { pub start: f32, pub dur: f32 }` marker for entities Task 3 spawns (rings, ghosts); `animate_fx` despawns them at p = 1.
  - `pub fn fx_alive(slides: Query<(), With<Slide>>, pops: Query<(), With<Pop>>, transients: Query<(), With<Transient>>) -> bool` used by `redraw_policy` (reactive 30 fps while `pulsing || fx_alive || banner live`, with an explicit `RequestRedraw` while fx are alive, as the lift does today).
  - `pub fn attach_fx(mut events: ResMut<BoardEvents>, game: Res<GameRes>, index: Res<BoardIndex>, platform: Res<Platform>, time: Res<Time>, mut commands: Commands, …)`: drains `BoardEvents`, calls `plan(&events, &game.state, game.human, platform.reduced_motion)`, and for `Slide`/`Pop` inserts the component on `index.piece(at)` when it exists (a missing piece is skipped silently). `Ring`, `Collapse` and `TurnBanner` are handled in Tasks 3 and 4; until then they are ignored. Logs one `fx: <n> from <m> events` line at `debug!` level.
  - System order in `main.rs` `Update` chain: `… apply_ui_commands, step_rivals, sync_board, fx::attach_fx, animate_units, fx::animate_fx, apply_rig, …`.
  - `log_frame_rate` line becomes `frames: {fps:.1} fps over {s:.1}s (pulsing: {p}, fx: {n})` where `p` is the same value `redraw_policy` uses (reduced motion → false) and `n` the live fx count; `check.mjs` parses the prefix as before.
  - Dev switch (native only, `mod dev`): `ANTIYOY_FX_SHOT=slide|capture|turn` writes one `UiCommand` at frame 35 so the existing `ANTIYOY_SCREENSHOT` capture at frame 40 lands mid-animation (5 frames ≈ 83 ms at 60 Hz): `slide` = the first `Command::Move` in `legal_commands(&state)` whose target is the human's own hex; `capture` = the first `Move` onto a hex of another fraction, else the first `BuyUnitAttack`; `turn` = `Command::EndTurn` (pair it with `ANTIYOY_AI_INSTANT=1`; the frame moves to 25 so the shot is ~250 ms after the human's turn starts). If none is legal, log `fx shot: no <kind> available` and take the screenshot anyway.

- [ ] **Step 1: Write the failing tests** (`fx.rs` `#[cfg(test)]`, headless `App::new().add_plugins(MinimalPlugins)`; step time deterministically with `app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(n)))` followed by `app.update()`, so each update advances `Time` by exactly `n` ms)

```rust
#[test] fn slide_is_eased_and_lands_home() { /* entity with Transform at home + Slide{from: home − X·2, start: 0}; after 0.08 s: x strictly between from and home and nearer home than the linear midpoint (ease-out); after 0.20 s: translation == home and no Slide component */ }
#[test] fn tween_past_end_is_final_and_removed() { /* Pop{from_scale: 0.0, dur: POP} evaluated first at t = 5.0 s → scale ONE, component gone */ }
#[test] fn pop_never_reaches_zero_scale() { /* at t = start → scale == 0.001 on every axis */ }
```

- [ ] **Step 2: Run to verify they fail** — `cargo test -p antiyoy-game fx::` → fail (types missing).

- [ ] **Step 3: Implement the components, `attach_fx`, `animate_fx`, the redraw and log changes, the system order, the dev switch, the CLAUDE.md line**

- [ ] **Step 4: Run tests and the native checks**

`cargo test -p antiyoy-game` → pass. `ANTIYOY_FX_SHOT=slide ANTIYOY_SCREENSHOT=pwa/dist-shots/m7/slide-mid.png ANTIYOY_SIZE=1440x900 cargo run --release -p antiyoy-game` → the moved unit is drawn between two hexes, log has `fx: 1 from 1 events`. "Undo during a slide": run natively, move a unit and press Z within 100 ms → the unit is back on its origin hex, no panic, log shows `fx: 0`. `ANTIYOY_REDUCED_MOTION=1 ANTIYOY_FX_SHOT=slide … slide-reduced.png` → the unit sits on its destination hex. With nothing selected and all human units spent, the `frames:` line reads `… (pulsing: false, fx: 0)` and the fps value is below 1 (note: the END TURN pulse in the HUD counts as pulsing while the human's turn has no ready unit; Task 5 pins that).

- [ ] **Step 5: Commit**

```bash
git add crates/game/src/fx.rs crates/game/src/board.rs crates/game/src/main.rs CLAUDE.md
git commit -m "game: unit slide and pop tweens driven by board events; redraw while fx run"
```

### Task 3: Transient fx: capture rings, collapse ghosts, tent faces growing and folding

**Files:**
- Modify: `crates/game/src/fx.rs` (`attach_fx` handles `Ring` and `Collapse`; face fx), `crates/game/src/board.rs` (`BoardIndex.tents`, `TentFace` component, `FaceChanges` resource filled by `sync_board`), `crates/game/src/tent.rs` (nothing new unless a helper is needed)

**Interfaces:**
- Consumes: `models::spawn_model(commands, lib, mats, assets, name, tint, transform, variant_fn) -> Entity`, `ModelLibrary::get(name).parts`, `MatKey::{ReadyRing, TentFace, TentFaceFort}`, `Variant::Spent`, `tent::{face_states, face_angle, FaceState}`, `palette::fraction_color`.
- Produces:
  - `Ring { at, fraction, r0, r1 }` → a transient entity: the `fx_ready_ring` mesh (unit radius; scale `(r, 1, r)` as `animate_units` does) at `world(at)` with its **own** `StandardMaterial` (`unlit: true`, `alpha_mode: Blend`, `base_color` = `fraction_color(f)` or white), `Transient { start, dur: RING }` and `RingFx { r0, r1, material: Handle<StandardMaterial> }`; `animate_fx` sets radius `lerp(r0, r1, ease_out(p))` and alpha `0.8 × (1 − p)`, and on despawn calls `assets.remove(&material)`.
  - `Collapse { at, model, fraction }` → a ghost: `spawn_model(.., model, fraction, Transform at world(at), |_| Some(Variant::Spent))` plus `Transient { start, dur: COLLAPSE }` and `#[derive(Component)] pub struct Ghost;`; `animate_fx` sets `scale = splat(max(0.001, 1 − ease_in(p)))`, despawn at the end. Shared `Spent` materials are never mutated.
  - Tent faces: `sync_board` records, when it rebuilds a tent, the previous and new `[FaceState; 6]` for that tower (`BoardIndex.tents: HashMap<Coord, [FaceState; 6]>`) and pushes into `#[derive(Resource, Default)] pub struct FaceChanges(pub Vec<FaceChange>)`, `pub struct FaceChange { pub tower: Coord, pub face: usize, pub fort: bool, pub now_active: bool }` for every face whose `Active`-ness changed; each face child spawned by `spawn_tent` carries `#[derive(Component)] pub struct TentFace { pub tower: Coord, pub face: usize }`. `attach_fx` drains `FaceChanges` after `BoardEvents`: `now_active` → insert `Pop { from_scale: 0.0, dur: FACE }` on the matching `TentFace` entity (the face mesh pivots at the apex, so it grows down from the crystal); `!now_active` → spawn a ghost of that single face (mesh `tent_face` / `tent_face_fort`, material `TentFace`/`TentFaceFort` `Normal`, the same transform `spawn_tent` gives face `i`) with `Transient { dur: COLLAPSE }` and `Ghost`. Reduced motion → `FaceChanges` is cleared without fx.
  - A newly built tower or fortress pops (Task 1) and its active faces grow at the same time (both from `Built`).

- [ ] **Step 1: Write the failing tests**

```rust
#[test] fn ring_despawns_and_frees_its_material() { /* headless app with Assets<StandardMaterial>; spawn via the Ring path at t = 0; at t = 0.10 s alpha ≈ 0.8 × 0.6 and radius between r0 and r1; at t = 0.30 s the entity is despawned and assets.get(&handle).is_none() */ }
#[test] fn ghost_shrinks_to_nothing_then_despawns() { /* Collapse ghost: at 0.06 s scale strictly between 0.001 and 1; at 0.20 s gone */ }
#[test] fn face_changes_are_recorded_only_when_activeness_flips() { /* pure: given old [Active, Offline{1}, None, Active, Active, Active] and new [Active, Active, None, Offline{2}, Active, Active] → changes for faces 1 (now_active) and 3 (!now_active) only */ }
```

- [ ] **Step 2: Run to verify they fail**, **Step 3: Implement**, **Step 4: Run to verify they pass** — `cargo test -p antiyoy-game` → pass; `cargo clippy -p antiyoy-game --all-targets` → clean.

- [ ] **Step 5: Native check and screenshots**

`ANTIYOY_FX_SHOT=capture ANTIYOY_SCREENSHOT=pwa/dist-shots/m7/capture-mid.png ANTIYOY_SIZE=1440x900 cargo run --release -p antiyoy-game` → the captured hex has a ring in the captor's colour mid-expansion, the dead unit (if any) is a dim shrinking ghost, the attacker is mid-slide. Build a tower next to rival land in a normal run → its faces grow from the apex; capture a hex next to a rival tower → that face folds. `frames:` shows `fx: 0` within half a second of each.

- [ ] **Step 6: Commit**

```bash
git add crates/game/src/fx.rs crates/game/src/board.rs crates/game/src/tent.rs
git commit -m "game: capture rings, collapse ghosts and tent faces that grow and fold"
```

### Task 4: End-turn transition: capital rings and the YOUR TURN banner

**Files:**
- Create: `crates/game/src/hud/banner.rs`
- Modify: `crates/game/src/fx.rs` (`TurnBanner` → `HudSnapshot.turn_started`), `crates/game/src/board.rs` (`HudSnapshot.turn_started: Option<f32>`, `redraw_policy` counts a live banner), `crates/game/src/hud/mod.rs` (spawn the banner under `HudRoot`), `docs/decisions.md` (V-series: fx timings and the turn transition)

**Interfaces:**
- Consumes: `HudSnapshot`, `HudRoot`, `theme::{GLASS_FILL, GLASS_BORDER, ACCENT, R_PILL}`, fonts from M4 (`Michroma`), `Layout`.
- Produces:
  - `HudSnapshot.turn_started: Option<f32>`: set by `attach_fx` to `time.elapsed_secs()` when the plan contains `TurnBanner`; cleared by `hud::banner::update_banner` once `now − t ≥ 2 × BANNER_FADE + BANNER_HOLD` (0.60 s).
  - `hud/banner.rs`: `#[derive(Component)] pub struct TurnBanner;` a pill (`R_PILL`, `GLASS_FILL` + `GLASS_BORDER`, padding 12×24, text `YOUR TURN` in Michroma 18 (phone 14) in `ACCENT`, letter spacing +0.16em) centred horizontally at 18% of the window height, `Display::None` unless live; `pub fn spawn_banner(commands: &mut Commands, root: Entity, fonts…)` called from the HUD root builder so the M4 layout rebuild recreates it; `pub fn update_banner(hud: ResMut<HudSnapshot>, time: Res<Time>, platform: Res<Platform>, q: Query<(&mut Node, &mut BackgroundColor, &Children), With<TurnBanner>>, text: Query<&mut TextColor>)`: alpha = `ease_out(p_in)` for the first `BANNER_FADE`, 1 during `BANNER_HOLD`, `1 − ease_out(p_out)` for the last `BANNER_FADE`; reduced motion → alpha 1 for the whole 0.60 s; applies the alpha to the fill, border and text colours.
  - `redraw_policy`: a live banner counts as fx (reactive 30 fps + `RequestRedraw`).
  - Decisions: one V entry for the fx table (slide 160 ms ease-out, pop 200 ms from 0, merge pop 150 ms from 0.85, rings 250 ms r0→r1 alpha 0.8→0, collapse 120 ms ease-in, face grow 200 ms from the apex) and one for the turn transition (banner 250 + 100 + 250 ms, why the hold exceeds the 250 ms rule: readability of a 9-letter word; capital rings in the player colour; rival turns stay silent beyond M4's "Rivals are moving" chip; undo is never animated).

- [ ] **Step 1: Implement**

- [ ] **Step 2: Native checks and screenshots**

`ANTIYOY_AI_INSTANT=1 ANTIYOY_FX_SHOT=turn ANTIYOY_SCREENSHOT=pwa/dist-shots/m7/turn-banner.png ANTIYOY_SIZE=1440x900 cargo run --release -p antiyoy-game` → banner visible near full alpha, rings around the human capitals mid-expansion. Same with `ANTIYOY_SIZE=390x844 ANTIYOY_PHONE=1` → `turn-banner-phone.png`, banner at 14 px and inside the margins. Rotate the native window from portrait to landscape during the banner (resize) → one banner, no duplicate (`Query<&TurnBanner>` count logged at `debug!`). `ANTIYOY_REDUCED_MOTION=1 …` → banner solid, no rings.

- [ ] **Step 3: Commit**

```bash
git add crates/game/src/hud/banner.rs crates/game/src/hud/mod.rs crates/game/src/fx.rs crates/game/src/board.rs docs/decisions.md
git commit -m "game: YOUR TURN banner and capital rings at the human's turn start; fx decisions"
```

### Task 5: Performance against the budget

**Files:**
- Modify: `pwa/check.mjs` (`SCENES`, fps assertions), `crates/game/src/board.rs` (`redraw_policy` treats the END TURN pulse as pulsing; only if M4 did not), `crates/game/Cargo.toml` (feature pruning, only if over budget), `docs/roadmap.md` (§Budget: an `M7` column and notes), `docs/decisions.md` (D-series if a feature is dropped), `CLAUDE.md` (`SCENES`)

**Interfaces:**
- Produces:
  - `check.mjs` env `SCENES="board title reduced"` (default `board`): `board` loads `?level=1` (M6 deep link; the level starts with ready units, so the rings pulse), `title` loads the plain URL (M6 title screen, no board), `reduced` loads `?level=1&reduced-motion`. Per run it keeps the `frames:` samples whose window is ≥ 4 s and asserts on the last two: `board` → `pulsing: true` and fps in 24–36 (both backends, both viewports); `title` and `reduced` → fps ≤ 1 (the M3 `WAIT_MS` 12000 gives two 5 s windows; the low-power mode logs one sample per 30 s wait, so for these two scenes the assertion is "no `frames:` sample reports more than 1 fps"). Any violation goes into `errors`. Results gain `scene` and `fps`.
  - `redraw_policy` pulsing = `!reduced_motion && (ready rings exist || (human_turn && !any_unit_ready))` so the END TURN pulse (M4) gets its 30 fps and stops under reduced motion; idle therefore means: title and level-select screens, the game-over overlay, rival turns between paced steps, and reduced-motion play.

- [ ] **Step 1: Build and measure size and first load**

Run: `pwa/build.sh 2>&1 | tail -6 && pwa/sizes.sh` and `pwa/serve.sh & PLAYWRIGHT_DIR=/Users/cam/Sasky/astro THROTTLE=fast4g VIEWPORTS=phone node pwa/check.mjs pwa/dist-shots/m7/throttled`. Compare `first_load` per bundle with 4,681,055 / 5,260,946 B and `firstFrameMs` with 10,000 ms. Write both into the `M7` column of the roadmap budget table.

- [ ] **Step 2: If either number is over budget, prune features and re-measure**

Trial order, one at a time, WebGPU bundle only, each measured with `pwa/sizes.sh` and a clean `check.mjs` run (the LUT drop and the font subsets were done in M4b and are not trials here; judge `first_load` against the byte ceilings and `all_in` plus `transferBytes` against the 10 s ceiling): (a) `wasm-opt` flags: add `--strip-producers --strip-target-features` to `pwa/build.sh`. `bevy_post_process` stays: Bloom lives there. Keep what passes the check, record every trial's raw/brotli bytes in a D-series decision, rebuild both bundles. If still over budget, stop and report the numbers to Cam in the roadmap (exit criterion: "budget met or Cam has signed off on the overage").

- [ ] **Step 3: Frame rate and idle**

Add `SCENES` to `check.mjs`. Run: `PLAYWRIGHT_DIR=/Users/cam/Sasky/astro SCENES="board title reduced" node pwa/check.mjs pwa/dist-shots/m7/web` → `errors: []` everywhere; `board` fps 24–36 at `phone`, `title` and `reduced` ≤ 1. In Chrome device mode (390×844, CPU 4× slowdown) with the Performance panel: 10 s on the board with units ready → frame rate holds near 30 with no long tasks > 50 ms; write the observed range into the roadmap notes. Natively: end the turn with all units spent → the `frames:` line shows `pulsing: true` (END TURN pulse) and ~30 fps; with `ANTIYOY_REDUCED_MOTION=1` the same state logs below 1 fps.

- [ ] **Step 4: AI turn time**

Run M5's budget test (`cargo test -p antiyoy-ai --release --test simulation -- --nocapture`, the test M5 Task 5 named for the `< 100 ms` budget) and copy the worst per-turn time per difficulty into the roadmap budget row `AI turn, level 1, release native`.

- [ ] **Step 5: Commit**

```bash
git add pwa/check.mjs crates/game/src/board.rs crates/game/Cargo.toml pwa/build.sh docs/roadmap.md docs/decisions.md CLAUDE.md
git commit -m "pwa: scene-aware headless check with fps assertions; M7 budget numbers"
```

### Task 6: Accessibility pass

**Files:**
- Modify: `crates/game/src/hud/theme.rs` (`contrast`, `over`, tests), `crates/game/src/hud/mod.rs` (`audit_touch_targets`, `Name`s on buttons), `pwa/check.mjs` (`hud: touch target` → error), `docs/decisions.md` (V-series: contrast results and the disabled-state exemption; hover audit), any `hud/*.rs` whose colours or sizes fail

**Interfaces:**
- Produces:
  - `theme.rs`: `pub fn over(fg: Color, bg: Color) -> Color` (sRGB alpha composite of `fg` over an opaque `bg`), `pub fn relative_luminance(c: Color) -> f32` and `pub fn contrast(a: Color, b: Color) -> f32` (WCAG 2.1: `(L1 + 0.05) / (L2 + 0.05)`, both colours composited over `palette::VOID` first when translucent).
  - `hud/mod.rs`: every `Button` spawned by the HUD carries `Name::new("<widget>")`; `pub fn audit_touch_targets(layout: Res<CurrentLayout>, mut last: Local<Option<Layout>>, mut frames: Local<u8>, q: Query<(&Name, &ComputedNode), With<Button>>)` runs on every frame for the 3 frames after a layout change and logs `warn!("hud: touch target {name} {w:.0}x{h:.0} < 44")` for any button whose logical size (`ComputedNode::size() × inverse_scale_factor`) is below 44 on either axis; `check.mjs` adds any `hud: touch target` console line to `errors`.

- [ ] **Step 1: Write the failing tests** (`theme.rs` `#[cfg(test)]`; `TEXT`, `LABEL`, `HINT_TEXT` are whatever M4 named the body, label and hint text colours)

```rust
#[test] fn contrast_of_black_on_white_is_21() { assert!((contrast(Color::BLACK, Color::WHITE) - 21.0).abs() < 0.05); }
#[test] fn body_text_on_glass_over_the_void_meets_aa() { assert!(contrast(TEXT, over(GLASS_FILL, palette::srgb(palette::VOID))) >= 4.5); }
#[test] fn labels_on_the_phone_fill_meet_aa() { assert!(contrast(LABEL, over(PHONE_FILL, palette::srgb(palette::VOID))) >= 4.5); }
#[test] fn end_turn_text_on_accent_meets_aa() { assert!(contrast(END_TURN_TEXT, ACCENT) >= 4.5); }
#[test] fn hint_text_on_glass_meets_aa() { assert!(contrast(HINT_TEXT, over(GLASS_FILL, palette::srgb(palette::VOID))) >= 4.5); }
#[test] fn accent_on_glass_meets_large_text_aa() { assert!(contrast(ACCENT, over(GLASS_FILL, palette::srgb(palette::VOID))) >= 3.0); }
```

- [ ] **Step 2: Run to verify they fail**, **Step 3: Implement `over`, `relative_luminance`, `contrast`; fix any colour that fails** (change the text colour, never the spec's glass fill or border; log the change as a V decision), **Step 4: Run to verify they pass**.

- [ ] **Step 5: Touch-target audit**

Implement `audit_touch_targets` and the `Name`s; run natively at `1440x900`, `390x844 ANTIYOY_PHONE=1` and `844x390 ANTIYOY_PHONE=1` → no `hud: touch target` line; if one appears, enlarge the node's `min_width`/`min_height` to 44 (the spec's chip 44 on phones is exactly the floor). Add the `check.mjs` error rule.

- [ ] **Step 6: Hover-only and reduced-motion audit**

`grep -n Hovered crates/game/src/hud crates/game/src/camera.rs`: for each use, name the equivalent that does not need hover (desktop tooltips repeat visible labels; hex info is long-press on touch; `PointerOverUi` is a gate, not an affordance). Fix anything that is hover-only. List every animation and its reduced-motion behaviour (ready pulse → static ring; END TURN pulse → static outline; lift → instant; slide, pop, merge, ring, collapse, face → none; banner → solid; `keep_focus_above_sheet` pan → instant if M4 animated it) and verify natively with `ANTIYOY_REDUCED_MOTION=1`. Record both lists in one V-series decision together with the contrast results and the disabled-state exemption (40% opacity "can't afford" controls are disabled and exempt under WCAG 2.1).

- [ ] **Step 7: Commit**

```bash
git add crates/game/src/hud/theme.rs crates/game/src/hud/mod.rs pwa/check.mjs docs/decisions.md
git commit -m "hud: contrast tests, touch-target audit, hover and reduced-motion audit"
```

### Task 7: QA checklist, screenshots, close M7

**Files:**
- Create: `docs/qa-checklist.md`
- Modify: `docs/roadmap.md` (M7 row, notes, overage list if any), `CLAUDE.md` (`docs/qa-checklist.md` in the docs row)

- [ ] **Step 1: Write `docs/qa-checklist.md`**

A table per section, columns `Step | Expected`, about 30 steps in all, timed to ten minutes:
- Desktop (Chrome 1440×900, `pwa/serve.sh`): title shows the build id; CAMPAIGN → grid, level 1 unlocked; play level 1: select a unit (lift), move (slide), merge (pop), UNIT → picker → buy on own land (pop), buy onto an enemy hex (slide + ring), TOWER next to rival land (pop, faces grow), capture next to a rival tower (its face folds), Z undoes instantly, END TURN → "Rivals are moving" and paced moves → YOUR TURN banner and capital rings; hover a hex → info chip; keys E, Z, 1–4, T, F, Esc; menu → RESTART confirm; win → VICTORY → NEXT.
- Phone emulation (device mode 390×844, then rotate): the tray is icon-only; UNIT opens the bottom sheet and the focus hex stays above it; long-press shows hex info; every button is at least 44 px (DevTools ruler on one chip); margins clear the safe area; rotate mid-turn keeps the selection.
- Reduced motion (`?reduced-motion`): static rings, no slides or pops, banner solid, END TURN outline static; DevTools Performance shows no continuous frames at rest.
- Performance spot check: `frames:` console lines read ~30 fps on the board and < 1 fps on the title.

- [ ] **Step 2: Run the script once on desktop and once in phone emulation**

Fix anything small it finds (log the decision); anything larger goes into the roadmap's open items for Cam.

- [ ] **Step 3: Screenshots**

`pwa/dist-shots/m7/`: `slide-mid.png`, `capture-mid.png`, `turn-banner.png`, `turn-banner-phone.png`, `slide-reduced.png` (Tasks 2–4) and the `web/` set from Task 5.

- [ ] **Step 4: Roadmap and docs**

Set the M7 row to `done` with the final commit hash; fill the `M7` column of the budget table; if any number is over budget, add an `Over budget` subsection naming it and what pruning was tried (Task 5 Step 2) for Cam to sign off. Add `docs/qa-checklist.md` to the CLAUDE.md docs row.

- [ ] **Step 5: Final gates and commit**

Run: `cargo test` → pass; `cargo test -p antiyoy-game` → pass; `cargo clippy --workspace --all-targets` → clean; `cargo fmt --all -- --check` → clean; `pwa/build.sh && PLAYWRIGHT_DIR=/Users/cam/Sasky/astro SCENES="board title reduced" node pwa/check.mjs pwa/dist-shots/m7/web` → `errors: []` on both backends.

```bash
git add docs/qa-checklist.md docs/roadmap.md CLAUDE.md
git commit -m "M7: polish and performance — fx, budget numbers, accessibility pass, QA script"
```
