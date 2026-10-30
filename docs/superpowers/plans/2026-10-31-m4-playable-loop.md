# M4 — Playable loop (HUD, recruit and build, autosave): Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Level 1 (the dev level) can be played to a win or loss with fingers only, on desktop and in phone emulation, and survives a reload.

**Architecture:** The rule change (buying a unit onto an enemy hex) lands in `antiyoy-core` first, with its spec and tests. In the game crate, all board-side interaction logic (province selection, placement mode, targets, hints, hex info) is pure Rust in a new `intent.rs` and the existing `Selection`/`HudSnapshot`/`UiCommand` seam; the HUD is a separate Bevy UI plugin under `crates/game/src/hud/` that only reads `HudSnapshot` and writes `UiCommand`, so an HTML pivot would replace one directory. Saves go through a `Storage` trait with a browser and a native backend.

**Tech Stack:** Rust stable, Bevy `=0.20.1` with `bevy_ui`, `bevy_ui_render`, `bevy_text`, `bevy_picking`, `ui_picking`, `bevy_ui_widgets` (headless `Button`/`Activate`), `serde` + `serde_json` (workspace), `web-sys` `Storage`; Playwright through Chrome for icon rasterisation and the headless check; fonts Michroma and Saira (OFL).

**Spec:** `docs/superpowers/specs/2026-10-30-mvp-roadmap-design.md` (§7 M4, MVP-2, MVP-10, MVP-11) with `docs/asset-spec.md` §HUD and §Layouts & input, and `docs/decisions.md` (R5, R6, V4).

**Depends on:** M3 complete (final commit `3c1637c`): the 2D presenter camera in `crates/game/src/present.rs`, `log_window`, the `pwa/check.mjs` extensions.

**Carried over from M3 (read before Task 2):**
- There are two cameras. The 3D camera (`Camera3d`, the `CameraRig`) renders the board into an offscreen image; a 2D camera at order 1 presents that image on the window and is Bevy UI's default camera, so the HUD lands on the 2D one. Every camera query this plan adds must filter `With<Camera3d>` (board picking, `pan_pixels`) or `With<Camera2d>` (nothing in M4 should need this); an unfiltered `Query<&Camera>` or `Single<&Camera>` now matches two entities and panics or picks the wrong one.
- V9: the default zoom follows the window size until the player zooms (`camera.rs`, `follow_window_zoom`). The bottom sheet pans the board (`CameraRig::pan_pixels`); it must not touch the zoom, or it would count as the player's zoom and stop the follow.
- `pwa/check.mjs`: `DPR=3` runs only the `phone-dpr3` viewport, `THROTTLE=fast4g` blocks service workers; the rotate step already exists, Task 8 adds the layout assertions to it.
- Five models were never seen in an M3 frame: `tent_offline`, `tent_offline_fort`, `tent_crystal`, `tent_crystal_fort`, `fx_attack_hex`. Task 8 Step 3 verifies them in play.

## Global Constraints

- Bevy pinned `=0.20.1`; check every UI API in `~/.cargo/registry/src/*/bevy_ui-0.20.1`, `bevy_ui_widgets-0.20.1`, `bevy_text-0.20.1` and `bevy-0.20.1/examples/ui/` before use. No new dependencies beyond crates already in `Cargo.lock` (`serde`, `serde_json`, `web-sys` features) without asking Cam.
- `antiyoy-core` stays free of Bevy, web-sys and platform code; `cargo test -p antiyoy-core` under one second; validate then mutate; no `HashMap` iteration in rules.
- The HUD touches the game only through `HudSnapshot` (read) and `UiCommand` (write). Nothing under `crates/game/src/hud/` imports `antiyoy_core` types other than those already re-exported through the snapshot, and `board.rs` grows no UI nodes.
- Visuals follow `docs/asset-spec.md` §HUD: glass fill white 4.5%, border white 12%; phone fill `rgba(10,13,19,0.86)`; radii button 16, chip 18, pill 24, picker 14, phone tray 22, bottom sheet 28; sizes button 64 (phone 56), chip 48 (phone 44), touch targets ≥ 44; screen margin 32 (phone 16 + safe-area); accent = the player's slot colour `#8FF3FF`; END TURN text `#031317`. Type: Michroma numbers 24 (phone 18), titles 30, button labels 10–13 with +0.16–0.2em tracking; Saira 600 12–13 caps labels (+0.1–0.24em); Saira 400 13–15 body. Nothing is hover-only.
- Both wasm bundles must build and pass `pwa/check.mjs` at 1440×900, 390×844 and 844×390.
- Every interpretation goes in `docs/decisions.md`; a rule change amends the `.allium` spec and the test in the same commit.
- Shared checkout: `git status` before every commit, stage only the files the task names, never `git add -A`, commit as the repo identity, never push.

## Review Focus

- **A province that cannot afford anything**: every tray item disabled, the hint says why, entering placement yields no lit hexes and nothing panics. Pinned in Task 3 (`tray_targets` empty at money 0) and Task 5 (disabled state).
- **Rotate or resize while a sheet is open or placement is active**: the HUD rebuilds for the new layout and `Selection` survives; the sheet reopens in the new layout. Pinned in Task 8 (the check rotates and reads the layout log; manual step with a sheet open).
- **A corrupt, missing or old save**: the game starts fresh, logs once, never panics. Pinned in Task 7 (`decode` returns `None` for garbage and for `version: 0`).
- **Undo after a purchase-attack**: the province split or merge is restored and placement mode is cleared. Pinned in Task 1 (core undo test) and Task 3 (`Undo`/`Cancel` clear `placing`).
- **Taps on the HUD must not fall through to the board**: pressing END TURN or a tray button must not also select or move a unit under it. Pinned in Task 4 (`PointerOverUi` gate in `handle_input`, manual check on both layouts).

---

### Task 1: Core — two Java rules: purchase as attack (MVP-10) and tower upgrade (MVP-13)

**Files:**
- Modify: `specs/units.allium` (new rule after `PurchaseUnit`), `specs/buildings.allium` (`BuildStrongTower`), `crates/core/src/command.rs`, `crates/core/src/units.rs`, `crates/core/src/buildings.rs` (`check_build`), `crates/core/tests/rules.rs`, `docs/decisions.md` (R5, new R19)

**Interfaces:**
- Consumes: `combat::can_unit_attack_hex(field, strength, target, None)`, `combat::defense_number(field, target, None)`, `units::capture(state, at, fraction, Unit, &mut events)` (already `pub(crate)`), `command::own_province_hex`, `command::pay`, `rules::unit_price`.
- Produces:
  - `Command::BuyUnitAttack { from: Coord, at: Coord, strength: u8 }`: buy a unit of `strength` from the province containing `from` and place it on the adjacent enemy or neutral hex `at`, capturing it; the unit arrives spent. `BuyUnit` keeps its meaning (own hexes only).
  - `RuleError::NotAnEnemyHex(Coord)`.
  - `pub fn check_buy_attack(state: &State, from: Coord, at: Coord, strength: u8) -> Result<usize, RuleError>` (returns the paying province's index). Order of checks: strength range → `own_province_hex(from)` → `at` on map and active → `at.fraction != current_turn` else `NotAnEnemyHex(at)` → `at` adjacent to a hex of that province else `Unreachable { from, to: at }` → `can_unit_attack_hex(field, strength, at, None)` else `TooWeak { strength, defense }` → money.
  - `pub(crate) fn buy_unit_attack(...) -> Result<Vec<Event>, RuleError>`: check, `pay`, push `Event::UnitPurchased { at, strength, cost }`, then `capture(state, at, fraction, Unit::new(strength, false), &mut events)`.
  - `legal_commands` also emits, for each province of the current fraction, `BuyUnitAttack` for every distinct active hex adjacent to the province with a different fraction, strengths 1–4, with `from` = the province's capital (fallback `hexes[0]`), keeping only those `check` accepts. Collect candidates into a `Vec`, `sort` + `dedup` (no hash iteration).
  - `apply` and `check` route the new variant.
  - `buildings::check_build(state, at, Object::StrongTower)` accepts an own hex whose object is `Tower` (full price 35; the Tower is replaced); every other non-free hex still fails with `HexNotFree`. `BuildTower` is unchanged.

- [ ] **Step 1: Write the failing tests** (append to `crates/core/tests/rules.rs`, under a `// ---- units.allium PurchaseUnitByAttack` banner)

```rust
fn attack_board() -> State {
    // Human owns (2,2) town + (2,3); rival 1 owns (2,4) (2,5) (2,6) with town at (2,6).
    Board::new(7, 7)
        .own(0, &[(2, 2), (2, 3)])
        .obj((2, 2), Object::Town)
        .own(1, &[(2, 4), (2, 5), (2, 6)])
        .obj((2, 6), Object::Town)
        .state()
}

#[test]
fn buying_onto_an_adjacent_neutral_hex_captures_it() {
    let mut s = Board::new(7, 7).own(0, &[(2, 2), (2, 3)]).obj((2, 2), Object::Town).state();
    set_money(&mut s, c(2, 2), 20);
    let ev = ok(&mut s, Command::BuyUnitAttack { from: c(2, 2), at: c(2, 4), strength: 1 });
    assert_eq!(s.field.hex(c(2, 4)).fraction, 0);
    assert_eq!(s.field.hex(c(2, 4)).unit, Some(Unit::new(1, false)), "arrives spent");
    assert_eq!(money_at(&s, c(2, 2)), 10);
    assert!(ev.contains(&Event::UnitPurchased { at: c(2, 4), strength: 1, cost: 10 }));
    assert!(ev.iter().any(|e| matches!(e, Event::HexCaptured { at, to_fraction: 0, .. } if *at == c(2, 4))));
    invariants::check(&s).unwrap();
}

#[test]
fn buying_onto_a_defended_hex_needs_the_strength() {
    let mut s = attack_board();
    s.field.hex_mut(c(2, 5)).object = Object::Tower; // defends (2,4) with 2
    set_money(&mut s, c(2, 2), 40);
    let weak = Command::BuyUnitAttack { from: c(2, 2), at: c(2, 4), strength: 1 };
    assert_eq!(apply(&mut s, weak), Err(RuleError::TooWeak { strength: 1, defense: 2 }));
    assert_eq!(money_at(&s, c(2, 2)), 40, "rejected command leaves state untouched");
    ok(&mut s, Command::BuyUnitAttack { from: c(2, 2), at: c(2, 4), strength: 3 });
    assert_eq!(s.field.hex(c(2, 4)).fraction, 0);
}

#[test]
fn a_bought_knight_always_wins() {
    let mut s = attack_board();
    s.field.hex_mut(c(2, 5)).object = Object::StrongTower; // defense 3
    set_money(&mut s, c(2, 2), 40);
    assert!(matches!(
        apply(&mut s, Command::BuyUnitAttack { from: c(2, 2), at: c(2, 4), strength: 3 }),
        Err(RuleError::TooWeak { .. })
    ));
    ok(&mut s, Command::BuyUnitAttack { from: c(2, 2), at: c(2, 4), strength: 4 });
    assert_eq!(s.field.hex(c(2, 4)).unit, Some(Unit::new(4, false)));
}

#[test]
fn purchase_attacks_need_an_adjacent_enemy_hex() {
    let mut s = attack_board();
    set_money(&mut s, c(2, 2), 40);
    assert_eq!(
        apply(&mut s, Command::BuyUnitAttack { from: c(2, 2), at: c(2, 3), strength: 1 }),
        Err(RuleError::NotAnEnemyHex(c(2, 3)))
    );
    assert_eq!(
        apply(&mut s, Command::BuyUnitAttack { from: c(2, 2), at: c(5, 5), strength: 1 }),
        Err(RuleError::Unreachable { from: c(2, 2), to: c(5, 5) })
    );
}

#[test]
fn upgrading_a_tower_to_a_strong_tower() {
    // buildings.allium BuildStrongTower (amended): an own tower hex may be upgraded.
    let mut s = Board::new(5, 5).own(0, &[(2, 2), (2, 3)]).obj((2, 2), Object::Town)
        .obj((2, 3), Object::Tower).state();
    set_money(&mut s, c(2, 2), 40);
    ok(&mut s, Command::BuildStrongTower { at: c(2, 3) });
    assert_eq!(s.field.hex(c(2, 3)).object, Object::StrongTower);
    assert_eq!(money_at(&s, c(2, 2)), 5);
    invariants::check(&s).unwrap();
    // Still not on other buildings, and a plain tower never replaces anything.
    let mut t = Board::new(5, 5).own(0, &[(2, 2), (2, 3)]).obj((2, 2), Object::Town)
        .obj((2, 3), Object::Farm).state();
    set_money(&mut t, c(2, 2), 40);
    assert_eq!(apply(&mut t, Command::BuildStrongTower { at: c(2, 3) }), Err(RuleError::HexNotFree(c(2, 3))));
    let mut u = Board::new(5, 5).own(0, &[(2, 2), (2, 3)]).obj((2, 2), Object::Town)
        .obj((2, 3), Object::Tower).state();
    set_money(&mut u, c(2, 2), 40);
    assert_eq!(apply(&mut u, Command::BuildTower { at: c(2, 3) }), Err(RuleError::HexNotFree(c(2, 3))));
}

#[test]
fn legal_commands_include_purchase_attacks_and_undo_restores_them() {
    let mut s = attack_board();
    set_money(&mut s, c(2, 2), 20);
    let cmd = Command::BuyUnitAttack { from: c(2, 2), at: c(2, 4), strength: 1 };
    assert!(legal_commands(&s).contains(&cmd));
    let before = s.clone();
    let mut undo = UndoStack::new();
    undo.apply(&mut s, cmd).unwrap();
    assert!(undo.undo(&mut s));
    assert_eq!(s, before);
}
```

- [ ] **Step 2: Run them to see them fail**

Run: `cargo test -p antiyoy-core --test rules purchase_attack buying_onto a_bought_knight` → compile error: no variant `BuyUnitAttack`.

- [ ] **Step 3: Implement the variant, the error, `check_buy_attack`, `buy_unit_attack`, routing, `legal_commands`, and the `StrongTower`-over-`Tower` case in `check_build`**

Adjacency: `state.field.adjacent(at).any(|n| province.hexes.binary_search(&n.coord).is_ok())` (hexes are sorted by `Province::new`).

- [ ] **Step 4: All core and simulation tests pass**

Run: `cargo test -p antiyoy-core` → PASS under 1 s. Run: `cargo test -p antiyoy-ai --release --test simulation` → PASS (the random AI now also buys onto enemies through `legal_commands`).

- [ ] **Step 5: Spec and decision**

Append to `specs/units.allium`, after `PurchaseUnit`, a rule `PurchaseUnitByAttack` in the file's syntax: `when: PurchaseUnitByAttack(province, hex, strength)`; requires `hex.active`, `hex.fraction != province.fraction`, some hex of the province adjacent to `hex`, `strength` in range, `province.money >= strength * config.price_per_strength`, and `strength > DefenseNumber(hex).value or (knight_always_wins and strength = 4)` (reference `combat.allium` the way `UnitAttacks` does); ensures money decreases by the price, the hex changes fraction with the same consequences as `UnitAttacks`, and `Unit.created(current_hex: hex, strength: strength, ready_to_move: false)`. Add the comment `-- Java buildUnitByAttack; decided by Cam 2026-10-31 (decisions R5)`. The `allium` CLI is not installed, so keep the syntax parallel to the neighbouring rules.

Amend `specs/buildings.allium` BuildStrongTower: `requires: hex.is_free or hex.object_inside = tower` with the comment `-- Java: a strong tower may replace a tower; decided by Cam 2026-10-31 (decisions R19)`. Add `docs/decisions.md` R19 `A strong tower may replace a tower (Java over spec; decided by Cam 2026-10-31)` citing `FieldManager.buildStrongTower` and `SelectionManager.canBuildOnHex`.

Rewrite `docs/decisions.md` R5 as `R5. Purchases land on own hexes or, as an attack, on an adjacent capturable hex (Java; decided by Cam 2026-10-31)`: keep the existing own-hex paragraph, add that the Java AI's main attack depends on this, that the bought unit arrives spent (`buildUnitByAttack` sets `readyToMove` false), that R6 still gives no tree-cut reward on capture, and that `legal_commands` names the paying province by its capital.

- [ ] **Step 6: Commit**

```bash
git add specs/units.allium specs/buildings.allium crates/core/src/command.rs crates/core/src/units.rs crates/core/src/buildings.rs crates/core/tests/rules.rs docs/decisions.md
git commit -m "core: purchase as attack (R5) and strong tower over tower (R19), Java behaviour"
```

### Task 2: UI foundation — features, fonts, icons, HUD plugin skeleton, layouts

**Files:**
- Modify: `crates/game/Cargo.toml` (features, deps), `crates/game/src/main.rs` (modules, plugin), `crates/game/src/present.rs` (`IsDefaultUiCamera`), `pwa/index.html` (safe-area custom properties), `crates/game/src/platform.rs` (`safe_area`), `pwa/build.sh` (ship fonts and icon PNGs)
- Create: `crates/game/src/hud/mod.rs`, `crates/game/src/hud/theme.rs`, `assets/fonts/Michroma-Regular.ttf`, `assets/fonts/Saira-VariableFont.ttf` (or the static 400 and 600 if the variable file is not available), `assets/fonts/OFL.txt`, `assets/icons/svg/*.svg` (15), `assets/icons/rasterise.mjs`, `assets/icons/png/*@2x.png`, `*@3x.png`

**Interfaces:**
- Produces:
  - Bevy features added: `bevy_ui`, `bevy_ui_render`, `bevy_text`, `bevy_picking`, `ui_picking`, `bevy_ui_widgets` (no `default_font`: fonts are bundled). Deps added: `serde.workspace = true`, `serde_json.workspace = true`; `web-sys` features `Storage`, `CssStyleDeclaration`, `Document`, `Element`, `HtmlElement`.
  - `hud::HudPlugin` (adds systems in `Update` after `sync_board`), `hud::HudRoot` marker on the single root node, `hud::Layout { PhonePortrait, PhoneLandscape, Desktop }`, `pub fn layout_for(width: f32, height: f32) -> Layout`: portrait phone when `width < height && width < 600`; landscape phone when `width >= height && height < 500`; otherwise desktop (widths 600–899 with a short side ≥ 500 use the desktop layout; logged as V-series). Resource `hud::CurrentLayout(pub Layout)`; log line `hud: layout {desktop|phone-portrait|phone-landscape} {w}x{h}` whenever it changes.
  - `hud::theme`: `GLASS_FILL: Color` (white a 0.045), `GLASS_BORDER: Color` (white a 0.12), `PHONE_FILL: Color` (`#0A0D13` a 0.86), `ACCENT: Color` (= `palette::fraction_color(0)`), `END_TURN_TEXT: Color` (`#031317`), radii `R_BUTTON 16.0, R_CHIP 18.0, R_PILL 24.0, R_PICKER 14.0, R_TRAY 22.0, R_SHEET 28.0`, sizes `BUTTON 64.0, BUTTON_PHONE 56.0, CHIP 48.0, CHIP_PHONE 44.0, TOUCH_MIN 44.0, MARGIN 32.0, MARGIN_PHONE 16.0`, type sizes `NUM 24.0, NUM_PHONE 18.0, TITLE 30.0, LABEL 12.0, BODY 14.0`, `fn glass(layout: Layout) -> (BackgroundColor, BorderColor)`, `struct Fonts { michroma: Handle<Font>, saira: Handle<Font> }` resource loaded from `fonts/…`.
  - Icons: SVG sources named `peasant, spearman, baron, knight, town, tower, fortress, farm, tree, funds, end_turn, undo, menu, attack, move` (24 grid, 1.6 stroke, round joins, `currentColor`, taken from sheet 07 of the canvas with the Artifact tool when available, else drawn to that spec); `assets/icons/rasterise.mjs` renders each SVG white on transparent at 48 and 72 px with Playwright (`PLAYWRIGHT_DIR=/Users/cam/Sasky/astro`) into `assets/icons/png/<name>@2x.png` and `@3x.png`; `hud::theme::icon(name, dpr) -> &'static str` picks `@3x` when `dpr > 2`, else `@2x`.
  - `platform::Platform.safe_area: [f32; 4]` (top, right, bottom, left, css px): on wasm read from the computed style of `document.body` custom properties `--sa-t --sa-r --sa-b --sa-l`, which `pwa/index.html` sets from `env(safe-area-inset-*)`; native `[0.0; 4]`.
  - `present.rs`: the 2D presenter camera gets `IsDefaultUiCamera`.
  - `pwa/build.sh` copies `assets/fonts/*.ttf` and `assets/icons/png/*.png` under `$PKG/assets/fonts/` and `$PKG/assets/icons/png/` next to the models, so the service worker caches them with the build.

- [ ] **Step 1: Failing tests**

In `hud/mod.rs` `#[cfg(test)]`: `layout_for(390.0, 844.0) == Layout::PhonePortrait`, `layout_for(844.0, 390.0) == Layout::PhoneLandscape`, `layout_for(1440.0, 900.0) == Layout::Desktop`, `layout_for(700.0, 500.0) == Layout::Desktop`, `layout_for(700.0, 480.0) == Layout::PhoneLandscape`. In `theme.rs`: `icon("undo", 3.0) == "icons/png/undo@3x.png"`, `icon("undo", 2.0) == "icons/png/undo@2x.png"`.

- [ ] **Step 2: Run to fail, then implement features, fonts, icons, plugin skeleton and layouts**

Fonts: Michroma from the Google Fonts repository (`ofl/michroma/Michroma-Regular.ttf`) and Saira (`ofl/saira/Saira[wdth,wght].ttf`, renamed `Saira-VariableFont.ttf`); Bevy 0.20 selects weights from a variable font through `TextFont::weight` (see `examples/ui/text/font_weights.rs`). Copy the OFL licence to `assets/fonts/OFL.txt`. The plugin spawns the `HudRoot` (full-window node, `Pickable::IGNORE` on the root so the board still receives taps where there is no widget) and sets `CurrentLayout` from the window on startup and on `Changed<Window>`.

Run: `cargo test -p antiyoy-game` → PASS; `cargo clippy -p antiyoy-game --all-targets` → clean; `cargo run --release -p antiyoy-game` → log shows `hud: layout desktop 1280x720` (or the window's size) and the board renders as before.

- [ ] **Step 3: Both wasm bundles still build**

Run: `pwa/build.sh 2>&1 | tail -6` → both bundles; note the wasm size delta against M3's numbers in the commit message.

- [ ] **Step 4: Commit**

```bash
git add crates/game/Cargo.toml crates/game/src/main.rs crates/game/src/present.rs crates/game/src/platform.rs crates/game/src/hud/ assets/fonts/ assets/icons/ pwa/index.html pwa/build.sh
git commit -m "game: Bevy UI foundation — features, fonts, icons, HUD plugin skeleton and layouts"
```

### Task 3: Board-side interaction model — provinces, placement, targets, hints, hex info

**Files:**
- Create: `crates/game/src/intent.rs`
- Modify: `crates/game/src/board.rs` (`Selection`, `UiCommand`, `HudSnapshot`, `apply_ui_commands`, `sync_board`), `crates/game/src/camera.rs` (`on_tap`, keys, hover and long-press), `crates/game/src/main.rs` (module)

**Interfaces:**
- Consumes: Task 1's `Command::BuyUnitAttack`, core `check`, `legal_moves`, `buildings::price`, `rules::unit_price`, `combat::defense_number`, `combat::building_defense`, `economy::province_profit`.
- Produces (`intent.rs`, no Bevy types, fully unit-tested):
  - `pub enum TrayItem { Unit, Tower, Fortress, Farm, Tree }` with `pub const ALL: [TrayItem; 5]` and `pub fn label(self) -> &'static str` (`UNIT TOWER FORTRESS FARM TREE`) and `pub fn icon(self, strength: u8) -> &'static str` (unit icon by strength).
  - `pub struct Target { pub at: Coord, pub attack: bool }`.
  - `pub fn tray_cost(state: &State, province_hex: Coord, item: TrayItem, strength: u8) -> Option<i32>`: `unit_price(strength)` for Unit, `buildings::price(state, province_hex, Tower | StrongTower | Farm | Pine)` otherwise.
  - `pub fn tray_targets(state: &State, province_hex: Coord, item: TrayItem, strength: u8) -> Vec<Target>`: for every hex of the province containing `province_hex`, the command for `item` that `check` accepts (`attack: false`; for `Fortress` this includes own hexes holding a Tower, per MVP-13); for Unit additionally every `BuyUnitAttack { from: province_hex, at, strength }` that `check` accepts, over the distinct active hexes adjacent to the province (`attack: true`). Sorted by `at`.
  - `pub fn tray_command(item: TrayItem, strength: u8, province_hex: Coord, target: Target) -> Command`.
  - `pub struct HexInfo { pub owner: u8, pub defense: u8, pub province_money: Option<i32>, pub covered_by: Option<Object> }` and `pub fn hex_info(state: &State, at: Coord) -> Option<HexInfo>` (`None` for water/off-map; `covered_by` = the building, on the hex or an adjacent same-fraction hex, whose `building_defense` equals the defense number, if any).
  - `pub fn hint_text(human_turn: bool, province: bool, unit: bool, placing: Option<TrayItem>, targets: usize) -> &'static str` with exactly these strings: not human turn → `"Rivals are moving"`; no province → `"Tap your land to select a province"`; unit selected → `"Tap a lit hex to move"`; placing with 0 targets → `"Nothing affordable there"`; placing Unit → `"Tap a lit hex to recruit"`; placing Tree → `"Tap a lit hex to plant"`; placing other → `"Tap a lit hex to build"`; province only → `"Pick from the tray, or tap a unit"`.
- Produces (`board.rs`):
  - `Selection` gains `pub province: Option<Coord>` (a hex of the selected province), `pub placing: Option<Placing>` with `pub struct Placing { pub item: TrayItem, pub strength: u8, pub targets: Vec<Target> }`, `pub hover: Option<Coord>` (desktop pointer), `pub info: Option<Coord>` (long-press), `pub strength: u8` (last picked, default 1).
  - `UiCommand` gains `Tray(TrayItem)`, `Strength(u8)`, `Cancel`, `Restart`, `Menu(bool)` (open/close the menu panel; state lives in `HudSnapshot.menu_open`) and `Sheet(Option<f32>)` (the phone bottom sheet opened with this height in css px, or closed; stored in `Selection.sheet` and mirrored to `HudSnapshot.sheet`). HUD state the game must react to always travels this way; the HUD never writes a game resource.
  - `HudSnapshot` gains `pub province: Option<ProvinceInfo>` where `pub struct ProvinceInfo { pub money: i32, pub profit: i32 }` (replaces `selected_funds`), `pub tray: [TrayState; 5]` where `pub struct TrayState { pub item: TrayItem, pub cost: Option<i32>, pub affordable: bool, pub targets: usize }`, `pub strength: u8`, `pub placing: Option<TrayItem>`, `pub hint: &'static str`, `pub hex_info: Option<(Coord, HexInfo)>`, `pub menu_open: bool`, `pub sheet: Option<f32>`, `pub dpr: f32` (for icon choice).
  - Tap semantics in `on_tap`: placement active and tap on a target → `tray_command` → `UiCommand::Command`; placement active and tap elsewhere → cancel placement (province stays); unit selected and tap on a move → `Move`; tap on own ready unit → select unit and its province; tap on own land → select province (clear unit); tap elsewhere → clear all.
  - Keys: `1–4` set strength and enter Unit placement for the selected province; `T` Tower, `F` Farm placement; `E`, `Z`, `Esc` as today (`Esc` = `Cancel`).
  - Board highlights: placement targets with `attack == false` use `Variant::Range` on the tile top; `attack == true` get the `fx_attack_hex` overlay; while placing, the selected unit's move range is not shown.
  - Hover: when `!platform.phone`, `selection.hover` = hex under the cursor each frame. Long-press: a single touch held ≥ 0.4 s with movement under `DRAG_THRESHOLD` sets `selection.info` to the hex under it until release.
  - After every applied command or undo, `placing` is cleared; after `Restart`, `Selection::default()`.

- [ ] **Step 1: Failing tests in `intent.rs`**

Build the board with `antiyoy_core::Field::filled` and `antiyoy_core::new_state`, as the core tests do: human province (2,2) town + (2,3) with money 20; rival (2,4)…(2,6) with town (2,6). Assert: `tray_cost(.., Tower, _) == Some(15)`, `tray_cost(.., Unit, 3) == Some(30)`; `tray_targets(.., Unit, 1)` contains `Target { at: (2,3), attack: false }` and `Target { at: (2,4), attack: true }` and not `(2,2)` with a unit present there (put a strength-4 unit on the town first), with money 0 it is empty; `tray_targets(.., Tower, 1)` contains `(2,3)` and not `(2,2)` (town there); with a Tower on `(2,3)` and money 40, `tray_targets(.., Fortress, 1)` contains `(2,3)` while `tray_targets(.., Tower, 1)` does not; `hint_text(false, ..) == "Rivals are moving"`, `hint_text(true, true, false, Some(TrayItem::Unit), 0) == "Nothing affordable there"`; `hex_info(state, (2,4))` has `owner 1`, `defense 0`, `covered_by None`, and after a Tower at (2,5) `defense 2`, `covered_by Some(Object::Tower)`.

- [ ] **Step 2: Run to fail, implement `intent.rs`, run to pass**

Run: `cargo test -p antiyoy-game intent` → PASS.

- [ ] **Step 3: Wire `board.rs` and `camera.rs`**

Then: `cargo clippy -p antiyoy-game --all-targets` clean; `cargo run --release -p antiyoy-game` and, with the keyboard only: tap own land, press `1`, tap a lit own hex → a peasant appears and funds drop by 10 in the log (`info!("ui: {cmd:?}")` on every HUD/keyboard command); press `1`, tap a lit enemy hex → captured, unit spent; `Z` undoes; `Esc` cancels.

- [ ] **Step 4: Commit**

```bash
git add crates/game/src/intent.rs crates/game/src/board.rs crates/game/src/camera.rs crates/game/src/main.rs
git commit -m "game: province selection, placement mode, targets, hints and hex info behind the HUD seam"
```

### Task 4: HUD status row — funds, turn, menu, hint, undo, END TURN

**Files:**
- Create: `crates/game/src/hud/widgets.rs` (shared builders: chip, icon button, label), `crates/game/src/hud/status.rs`
- Modify: `crates/game/src/hud/mod.rs`, `crates/game/src/camera.rs` (`pointer_over_ui` system and the `PointerOverUi` gate)

**Interfaces:**
- Consumes: `HudSnapshot`, `UiCommand`, `theme`, `CurrentLayout`, `Fonts`.
- Produces:
  - Widgets (each a marker component + a builder `fn spawn_<widget>(commands, theme ctx) -> Entity`): `FundsChip` (funds icon, Michroma number, `+N`/`−N` profit in Saira 600; hidden when no province is selected), `TurnChip` (`TURN {round+1}` and the current fraction's colour dot), `MenuButton` (menu icon), `MenuPanel` (glass panel with `RESTART` and `CLOSE`; shown when `menu_open`), `HintChip` (Saira 400 body, `hud.hint`), `UndoButton` (undo icon; `InteractionDisabled` when `!can_undo`), `EndTurnButton` (accent fill, `END TURN` label in Michroma 12 tracked, text `#031317`; `InteractionDisabled` when `!human_turn`).
  - All buttons are `bevy::ui_widgets::Button` with an `observe(|_: On<Activate>| …)` that writes the matching `UiCommand` (`Command(EndTurn)`, `Undo`, `Menu(true/false)`, `Restart`) and logs `ui: …`.
  - END TURN pulse: when `human_turn && !any_unit_ready`, an `Outline` on the button whose colour alpha = `0.8 × (1 − pulse_phase)` and width = `2 + 6 × pulse_phase` px, driven from `HudSnapshot.pulse_phase` each frame; with reduced motion a static outline at alpha 0.5, width 4. Otherwise no outline.
  - Placement per layout (asset-spec §Layouts): desktop: chips top-left, menu top-right, hint bottom-centre, undo + END TURN bottom-right with 32 px margins; phone portrait: chips top, hint above the tray, `undo | END TURN` row above the tray, 16 px + safe-area margins; phone landscape: corner layout, 56 px side margins.
  - Every interactive HUD node carries `bevy::picking::hover::Hovered`. Game side, `camera::pointer_over_ui` (runs before `handle_input`) sets a `PointerOverUi(pub bool)` resource from `Query<&Hovered, With<Node>>` (any hovered node), held for one extra frame after it turns false so a release is not read as a board tap; `handle_input` ignores taps, drags and wheel while it is true. This reads Bevy components, not HUD types, so the seam holds.

- [ ] **Step 1: Build the widgets and the gate**

Follow `bevy-0.20.1/examples/ui/widgets/button.rs` for the `Button`/`Activate`/`Hovered`/`Pressed` idiom and `standard_widgets_observers.rs` for `InteractionDisabled`.

- [ ] **Step 2: Native check on all three layouts**

Run: `ANTIYOY_SIZE=1440x900 ANTIYOY_SCREENSHOT=pwa/dist-shots/m4/status-desktop.png cargo run --release -p antiyoy-game`, then `ANTIYOY_SIZE=390x844 ANTIYOY_PHONE=1 …status-phone.png`, then `ANTIYOY_SIZE=844x390 ANTIYOY_PHONE=1 …status-landscape.png`. Compare with sheets 08, 09 and 11 (positions, sizes, type). Interactive: click END TURN → log `ui: Command(EndTurn)` and the turn chip changes; nothing on the board under the button was selected; menu opens and closes; undo greys out when there is nothing to undo.

- [ ] **Step 3: Commit**

```bash
git add crates/game/src/hud/ crates/game/src/camera.rs
git commit -m "hud: funds, turn, menu, hint, undo and END TURN with the shared pulse"
```

### Task 5: Build tray, strength picker and the phone bottom sheet

**Files:**
- Create: `crates/game/src/hud/tray.rs`, `crates/game/src/hud/sheet.rs`
- Modify: `crates/game/src/hud/mod.rs`, `crates/game/src/camera.rs` (pan above an open sheet)

**Interfaces:**
- Consumes: `HudSnapshot.tray`, `.strength`, `.placing`, `.province`; `UiCommand::Tray`, `UiCommand::Strength`, `UiCommand::Cancel`; `CameraRig::pan_pixels`.
- Produces:
  - Desktop tray (`TrayButton(TrayItem)` × 5, labelled, cost under the label): states default = glass; selected (= `placing == Some(item)`) = accent tint 10% fill + accent border 60%; can't afford = 40% opacity; disabled (`targets == 0` or `province.is_none()` or `!human_turn`) = `InteractionDisabled` and 40% opacity. `StrengthPicker` (four `StrengthButton(u8)` with the unit icons, radius 14) sits above UNIT, visible while `placing == Some(Unit)`; the current `strength` is highlighted.
  - Phone tray: icon-only `TrayButton`s in a radius-22 glass bar at the bottom; tapping UNIT opens the `BottomSheet` (radius 28, `PHONE_FILL`) with tabs `RECRUIT | BUILD`, 2×2 option cards (`RECRUIT`: peasant, spearman, baron, knight with costs 10/20/30/40; `BUILD`: tower 15, fortress 35, farm (current cost), tree 10), and `CANCEL`. Tapping a card sends `Strength(n)` + `Tray(Unit)` or `Tray(item)` and closes the sheet, leaving placement active with the hint visible; `CANCEL` sends `Cancel`. Tapping TOWER/FORTRESS/FARM/TREE on the phone tray enters placement directly (fewer than four options need no sheet).
  - Opening the sheet sends `UiCommand::Sheet(Some(height))`, closing sends `Sheet(None)`. When `Selection.sheet` changes from `None` to `Some(h)` in phone portrait, `camera::keep_focus_above_sheet` pans once so the focus hex (selected unit, else the selected province's capital) projects above `window.height − h − 24` css px.
  - Keys `1–4`, `T`, `F` (Task 3) and tray buttons produce identical `UiCommand`s.

- [ ] **Step 1: Build the tray, picker and sheet**

- [ ] **Step 2: Native and emulated checks**

Desktop: `ANTIYOY_SIZE=1440x900 …`: tap own land → tray enables; click UNIT → picker shows, lit hexes appear (own hexes tinted, enemies with the dashed inset); click knight in the picker → fewer lit enemies; click a lit hex → purchase; click TOWER → tower targets; funds chip updates. Phone portrait `390x844 ANTIYOY_PHONE=1`: tap UNIT → sheet opens; screenshot `pwa/dist-shots/m4/sheet-phone.png` next to sheet 10; pick spearman → sheet closes, lit hexes above the tray; a capital low on the screen is panned up when the sheet opens. Record for the pivot report what the sheet could and could not match (backdrop blur is unavailable in Bevy UI; note the fill used instead).

- [ ] **Step 3: Commit**

```bash
git add crates/game/src/hud/ crates/game/src/camera.rs
git commit -m "hud: build tray, strength picker and the phone recruit/build sheet"
```

### Task 6: Hex info and the win/lose overlay

**Files:**
- Create: `crates/game/src/hud/info.rs`, `crates/game/src/hud/gameover.rs`
- Modify: `crates/game/src/hud/mod.rs`

**Interfaces:**
- Consumes: `HudSnapshot.hex_info`, `.status`, `.human_turn`; `UiCommand::Restart`.
- Produces:
  - `HexInfoPanel`: a small glass chip near the pointer (desktop) or above the tray (phone) showing owner (colour dot + `YOU`/`RIVAL`/`NEUTRAL`), `DEF {defense}`, province funds when the hex has a province, and `COVERED BY TOWER/FORTRESS/TOWN` when `covered_by` is set; shown while `hex_info` is `Some`.
  - `GameOverOverlay`: full-window dim (`#07090D` at 70%), title `VICTORY` or `DEFEAT` (Michroma 30), buttons `RETRY` (sends `Restart`) and `NEXT` (`InteractionDisabled` until M6); shown when `status` is `Won` or `Lost`; the board underneath keeps rendering; all other HUD input is disabled while it is shown.

- [ ] **Step 1: Build both**

- [ ] **Step 2: Checks**

Desktop: hover an enemy hex next to a tower → panel shows `DEF 2` and `COVERED BY TOWER`. Phone emulation (Chrome device mode or native with `ANTIYOY_PHONE=1` and a mouse press held 0.5 s): long-press shows the panel; release hides it. Force a win for the screenshot: run with `ANTIYOY_SIZE=1440x900` and play to a win, or temporarily use a two-province board; screenshot `pwa/dist-shots/m4/victory.png`; RETRY restarts the level.

- [ ] **Step 3: Commit**

```bash
git add crates/game/src/hud/
git commit -m "hud: hex info on hover and long-press; win/lose overlay with retry"
```

### Task 7: Autosave and resume

**Files:**
- Create: `crates/game/src/storage.rs`
- Modify: `crates/game/src/board.rs` (save after commands, `Restart`), `crates/game/src/main.rs` (resume on launch), `.gitignore` (`.antiyoy-save/`), `CLAUDE.md` (`ANTIYOY_SAVE_DIR`)

**Interfaces:**
- Consumes: `GameRes`, `antiyoy_levels::bundled(LEVEL)`, `serde_json`.
- Produces:
  - `pub trait Storage { fn load(&self, key: &str) -> Option<String>; fn store(&self, key: &str, value: &str); fn remove(&self, key: &str); }` and `pub fn platform_storage() -> Box<dyn Storage + Send + Sync>`: wasm → `window.localStorage` via `web_sys::Window::local_storage`; native → files `${ANTIYOY_SAVE_DIR:-.antiyoy-save}/<key>.json`.
  - `#[derive(Serialize, Deserialize)] pub struct SaveGame { pub version: u32, pub level: u32, pub human: u8, pub state: State }`, `pub const SAVE_VERSION: u32 = 1`, `pub const SAVE_KEY: &str = "antiyoy.save"`, `pub fn encode(save: &SaveGame) -> String`, `pub fn decode(json: &str) -> Option<SaveGame>` (`None` on parse error or `version != SAVE_VERSION`).
  - `GameRes::resume(save: SaveGame, seed: u64) -> Self` (no `start`, fresh `UndoStack`), `GameRes::level: u32`.
  - Saving: at the end of `apply_ui_commands` when `game.version` changed, `storage.store(SAVE_KEY, &encode(..))`; the storage is `#[derive(Resource)] pub struct GameStorage(pub Box<dyn Storage + Send + Sync>)`, inserted in `main` from `platform_storage()`. `UiCommand::Restart` removes the key and replaces `GameRes` with a fresh level. On launch `main` tries `decode(storage.load(SAVE_KEY))` first; a failed decode logs `save: ignoring unreadable save` once.
  - Undo history is not saved (R17).

> Decided by Cam 2026-10-31: localStorage for the MVP (a save is tens of kilobytes and the API is synchronous); the trait makes IndexedDB a drop-in later if saves grow.

- [ ] **Step 1: Failing tests in `storage.rs`**

`encode` then `decode` round-trips a `SaveGame` built from `antiyoy_levels::load_level(&bundled(1), 1)` (field, provinces, game and rng equal); `decode("garbage")` is `None`; `decode` of a valid save with `"version": 0` is `None`; a `FileStorage` in a temp dir (`std::env::temp_dir().join("antiyoy-test-<pid>")`) stores, loads and removes.

- [ ] **Step 2: Run to fail, implement, run to pass**

Run: `cargo test -p antiyoy-game storage` → PASS.

- [ ] **Step 3: Native and web checks**

Native: run, make two moves, quit, run again → the same position and the log `save: resumed level 1`; RESTART in the menu → fresh level and the save file gone. Web (after `pwa/build.sh webgpu` and `pwa/serve.sh`): make a move, reload the page → position kept; DevTools Application → Local Storage shows `antiyoy.save`.

- [ ] **Step 4: Commit**

```bash
git add crates/game/src/storage.rs crates/game/src/board.rs crates/game/src/main.rs .gitignore CLAUDE.md
git commit -m "game: autosave after every command and resume on launch (Storage trait, localStorage/file)"
```

### Task 8: Layout switching, safe area, headless check, pivot report, close M4

**Files:**
- Modify: `crates/game/src/hud/mod.rs` (rebuild on layout change), `pwa/check.mjs` (layout assertions), `docs/roadmap.md` (M4 row, HUD report), `docs/decisions.md` (V-series for layout gap, glass without blur, END TURN pulse mapping, province selection has no tile tint), `CLAUDE.md` (HUD module note, check options)

**Interfaces:**
- Produces: on `CurrentLayout` change the `HudRoot` subtree is despawned and rebuilt for the new layout while `Selection` (including `sheet`) and `menu_open` persist (a sheet that was open reopens at the new layout's height); phone margins add `Platform.safe_area`; `check.mjs` records the last `hud: layout …` line per viewport and fails when it does not match (`desktop` for 1440×900, `phone-portrait` for 390×844, `phone-landscape` after the rotate step), and fails on any console error as before.

- [ ] **Step 1: Rebuild on layout change and apply safe-area margins**

- [ ] **Step 2: Both bundles, headless check**

Run: `pwa/build.sh 2>&1 | tail -6`; `pwa/serve.sh & PLAYWRIGHT_DIR=/Users/cam/Sasky/astro node pwa/check.mjs pwa/dist-shots/m4/web` → every entry `started: true`, `errors: []`, layouts as expected, screenshots show the HUD on both backends.

- [ ] **Step 3: Play-through acceptance**

In Chrome at `http://127.0.0.1:8080/` desktop, then in device mode 390×844 portrait and 844×390 landscape: win the dev level against the random AI using only the HUD (recruit, build a tower, attack by purchase, end turns), close the tab mid-turn and reopen to resume. Save screenshots `pwa/dist-shots/m4/{desktop,phone,landscape}-play.png`. While playing, confirm the five models M3 never saw and save a close-up of each (`pwa/dist-shots/m4/model-{tent-offline,tent-offline-fort,tent-crystal,tent-crystal-fort,attack-hex}.png`): `fx_attack_hex` shows when a selected unit has enemy targets; `tent_crystal` and `tent_crystal_fort` sit at the apex of a tower and a fortress (asset-spec §Light Tent); `tent_offline` and `tent_offline_fort` are the dashed `#6B7686` face outlines of a rival tower or fortress over hexes it does not own (a rival tower adjacent to your land, or build a tower next to rival land). If one cannot be reached on the dev level, use `ANTIYOY_SHOWCASE=1` natively and say so in the roadmap.

- [ ] **Step 4: Pivot report and docs**

Add to `docs/roadmap.md` a section `M4 HUD report (Bevy UI)` with three lists: matched the sheets; did not match (at least: backdrop blur unavailable, any text tracking or weight limits found, any layout compromise); cost (tasks, wall-clock, wasm size delta from Task 2). Log the V-series decisions. Set the M4 row to `done` with the final commit hash.

- [ ] **Step 5: Final gates and commit**

Run: `cargo test` → pass; `cargo clippy --workspace --all-targets` → clean; `cargo fmt --all -- --check` → clean.

```bash
git add crates/game/src/hud/mod.rs pwa/check.mjs docs/roadmap.md docs/decisions.md CLAUDE.md
git commit -m "M4: playable loop — Bevy UI HUD, recruit and build, autosave"
```
