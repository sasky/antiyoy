# Antiyoy Grid — MVP design and roadmap

_2026-10-30. Written by Claude (Fable) with Cam after the M0–M2 milestones; the
builder is Claude Opus working in this repo. Decisions marked **[Cam]** were made by
Cam; decisions marked **[call]** were proposed by Claude and accepted by Cam, and
can be overruled at any time. Anything not covered here is left to the builder._

## 1. Intent

Finish Antiyoy Grid from "level 1 renders in the browser" to a game someone can
actually play: a single-player campaign of the original Antiyoy's hand-made levels,
with a proper HUD and a competent AI, installable as a PWA on Chromium (Android and
desktop), served from a page on sasky.nz, entirely client-side. M0–M2 proved the stack (Rust rules engine, Bevy 0.20 renderer, two WASM
bundles, Blender assets). What is left is the game around the board.

**Why now.** The rules engine is complete and invariant-tested, the board looks right,
and all 25 Blender models have landed. Every remaining piece is user-facing, so the
quickest way to find what is wrong is to make the loop playable and play it.

## 2. Where we start from

Branch `rust-bevy`, commit `d364117`. Read `CLAUDE.md` first, then
`docs/decisions.md` (D1–D2 platform, R1–R18 rules, V1–V7 visuals), then
`docs/asset-spec.md` (visual source of truth) and `specs/*.allium` (rules source of
truth).

| Crate | State |
|---|---|
| `antiyoy-core` | Complete rules engine. `apply(&mut State, Command) -> Result<Vec<Event>, RuleError>`, `check`, `legal_commands`, `UndoStack`, `invariants::check`, `GameStatus {Playing, Won, Lost}`. Commands: `Move`, `BuyUnit`, `BuildTower`, `BuildStrongTower`, `BuildFarm`, `PlantTree`, `EndTurn`. Deterministic, serde state. 107 unit + 38 spec-rule tests. |
| `antiyoy-levels` | `LevelData` (JSON, the format the former TS port defined), `load_level(data, seed) -> State`, bundled `data/level-1.json` (23×23, 3 fractions; Antiyoy campaign level 71 with its coordinates re-indexed into a tight box; Java rates it Balancer). 19 tests. |
| `antiyoy-ai` | `trait Ai { fn next_command(&mut self, state: &State) -> Command }`, `RandomAi`, `stub_ai`. Headless simulation: 200 rounds × 6 seeds asserting every invariant after every command. |
| `antiyoy-game` | Bevy app. Board, Light Tents, unit states, camera (drag, wheel, touch-drag, pinch), tap to select / move, move range and attack targets, keys E/Z/Esc. HUD seam: `HudSnapshot` resource (read) and `UiCommand` message (write) in `board.rs`. `Platform` resource (reduced motion, DPR, phone). Loads `assets/models/<name>.glb` when present, else procedural placeholder. Rival turns run on `stub_ai`. |
| `pwa/` | `build.sh` (WebGPU + WebGL2 bundles, wasm-opt, brotli, build id), `loader.js`, `sw.js` (cache-first `pkg/<build>/`), manifest, icons, `check.mjs` (Playwright: both backends × desktop 1440×900 and phone 390×844). |
| `assets/models/` | All 25 `.glb` from Blender; `assets/blender/build_assets.py` regenerates them. Not yet seen in the web build. |

Not built: any way to recruit or build from the UI, any HUD, menus, saves, a real AI,
more than one level, the floor grid, the DPR cap, sound, animation beyond unit states.

## 3. Definition of done (MVP)

A person opens the URL in Chrome on an Android phone or a desktop, installs it, and:

1. sees a title screen, then a level select with the campaign levels and which are
   unlocked or completed;
2. plays a level with the full HUD from the asset sheets: funds and profit, turn,
   build tray, recruit with strength picker, undo, END TURN (pulsing when nothing is
   left to do), hints, hex info;
3. plays against rivals driven by the ported Antiyoy AI at the level's difficulty;
4. wins or loses, and gets RETRY and NEXT; completing a level unlocks the next;
5. can close the tab mid-game, reopen, and continue from the same position;
6. sees the Blender models, the floor grid and short move/attack animations;
7. gets all of this on the WebGPU bundle, with the WebGL2 bundle still building and
   passing the headless check;
8. and the whole thing stays inside the size and load-time budget set in M3.

## 4. Goals, non-goals, anti-goals

**Goals.** The eight points above. Rules exactly as the specs say. The board feel from
M2 preserved (colours, pulse, lighting). Phone-first layouts from sheets 09–12,
desktop from sheet 08.

**Non-goals for the MVP** (explicitly later, not never): sound; random or skirmish
maps (porting `MapGeneratorGeneric`); the Java tutorial (campaign index 0); a level
editor; multiplayer; any server side (accounts, remote saves, telemetry); native or
app-store builds; iPhone or Safari specific work; fog of war; the Slay ruleset; a
real-device test lab; a standalone domain.

**Diplomacy is not implemented**, none of it: no relations, messages, treaties or the
diplomacy UI. The converter reads the `editor_info` diplomacy flag only to exclude a
level that has it on; none of the 121 authored levels does, and all are single-player.

**Anti-goals** (a failure even if it technically works):
- a rule that silently diverges from `specs/*.allium` or an unlogged interpretation;
- a HUD that needs a mouse, or has hover-only information;
- `antiyoy-core` gaining a Bevy, web-sys or platform dependency;
- a download that is several times the M3 measurement, or a first load on a phone that
  feels like a wait;
- the WebGL2 bundle quietly breaking;
- the Blender-to-glb pipeline being bypassed by hand-editing models.

## 5. Constraints (unchanged, from CLAUDE.md)

Locked, ask Cam before changing: Bevy `=0.20.1`; wasm with WebGPU and a WebGL2
fallback; PWA first; Generic ruleset (knight always wins; player = fraction 0, neutral =
7, fractions 0–10); "Prism" look with Light Tents; occlusion "as is"; ready state = ring
pulse. Ask before adding a heavy dependency.

Sources of truth: `specs/*.allium` for rules, then the Java original in `android/`;
`docs/asset-spec.md` for visuals; conflicts are raised with Cam, never settled silently.
Every interpretation goes in `docs/decisions.md`. Core: validate then mutate, no
`HashMap` iteration in rules, all randomness from `state.rng`. Bevy APIs are checked
against the 0.20.1 source in `~/.cargo/registry`, not memory. Commits use the repo
identity; never push unless asked. Other Claude sessions may be working in this
checkout (a Blender session did today): check `git status` and stage only your own
files.

## 6. Decisions made in this design

**MVP-1. First audience and "done" [call].** Cam, on Chrome, playing the campaign
start to finish. Friends via a link come after; a public release after that.

**MVP-2. HUD in Bevy UI, pivot-ready [Cam].** Build the HUD with Bevy UI. Cam may
pivot to an HTML/CSS overlay if Bevy UI does not meet the need, so the pivot must stay
cheap: the HUD is its own plugin (`crates/game/src/hud/`), it talks to the game only
through `HudSnapshot` (read) and `UiCommand` (write), it never touches `antiyoy-core`
directly, and `board.rs` grows no HUD logic. Pivot check: at the end of M4 the builder
reports how close the tray, bottom sheet and text got to sheets 07–12 and what it cost;
Cam decides. **Decided 2026-10-31 from the M4 report: Bevy UI stays (`docs/decisions.md` H13).** Fonts are the spec's Michroma and Saira (both OFL licensed), bundled as
TTF under `assets/fonts/`.

Icons [call; Cam: vector would be nice, not a big deal]: the sources are vector. The
spec's 24-grid, 1.6-stroke line icons (sheet 07) are kept as SVG in
`assets/icons/svg/`, pulled from the canvas where possible and drawn from the spec
otherwise. Bevy UI does not render SVG, so a build step rasterises them to PNG at 2×
and 3× (UI is drawn at full device pixel ratio, so 3× covers DPR-3 phones). If
crispness is lacking, the upgrade path is runtime rasterisation per DPR with a pure
Rust SVG renderer (`resvg`; ask before adding) and the sources do not change. The
Blender route was considered: icons as flat meshes exported to glb and drawn through a
UI-layer camera or rendered to texture per icon. It works, but mixing 3D meshes into
Bevy UI layout costs more than it gives for 24 px glyphs, and the spec defines the icons
as line glyphs. After the MVP, the recruit and build cards may show the real models
rendered to texture at startup, which is Blender-derived and resolution independent.

**MVP-3. AI: port the Java Generic-rules chain, Balancer included [call, confirmed
by Cam].** `antiyoy-ai` gets a port of
`android/core/src/yio/tro/antiyoy/ai/ArtificialIntelligence.java`,
`ArtificialIntelligenceGeneric.java`, the `Ai{Easy,Normal,Hard,Expert}GenericRules`
classes and `AiBalancerGenericRules`, as the `Ai` trait over
`legal_commands`/`check`/`apply`. Balancer is in because most of the campaign uses it:
the authored level headers count Easy 4, Normal 6, Hard 22, Expert 6, Balancer 67,
Master 16. Java's MASTER difficulty maps to Balancer for the MVP (log it; `AiMaster`
comes after). The AI owns a `GameRng` seeded from the game seed and fraction so
simulations stay deterministic. There is no AI spec; the Java code is the reference,
and AI interpretations are logged in `decisions.md` as an "A" series.

**MVP-4. Levels: convert the Java campaign levels [call].** The authored campaign
levels live as strings in `android/core/src/yio/tro/antiyoy/gameplay/campaign/LevelPackOne.java`
and `LevelPack2.java` … `LevelPack24.java`: 121 of them. The rest of the Java campaign
(index 0, the tutorial, and the gaps between authored indices) is procedurally
generated and out of scope. A converter (a Rust binary in `crates/levels`, run by
hand, output committed) parses them into `LevelData` JSON under
`crates/levels/data/campaign/` plus a manifest. Two encodings exist and both are
converted:

- *Level code* (36 levels, Java 120–155), decoded by `data_storage/DecodeManager.java`
  and `FieldManager.decode`:
  `antiyoy_level_code#level_size:<n>#general:<difficulty> <players> <fractions>#map_name:<name>#editor_info:<color> <diplomacy> <fog> [<locked>]#land:<i1> <i2> <fraction> <object>,…#units:<i1> <i2> <strength>,…[#real_money:<i1> <i2> <money>,…]`
- *Legacy* (85 levels, Java 3–68 sparse and 71–119), decoded by
  `data_storage/LegacyImportManager.applyFullLevel` and `GameSaver.activateHexByString`:
  `<difficulty> <size> <players> <fractions>/<i1> <i2> <fraction> <object> <unit> <ready> <money>#…`

Object codes (`gameplay/Obj.java`): 0 none, 1 pine, 2 palm, 3 town, 4 tower, 5 grave,
6 farm, 7 strong tower. Difficulty codes (`ai/Difficulty.java`): 0 easy, 1 normal, 2
hard, 3 expert, 4 balancer, 5 master. Field dimensions come from the level size via
`LevelSizeManager`. The converter normalises coordinates into a tight bounding box (as
the TS port did for level 71), so `width` and `height` describe the map, not the Java
field. The colour offset is display-only in Java, so the human stays fraction 0.

Fidelity calls, to be logged as C-series decisions [call]:
- Starting money follows what Java actually does when it loads a campaign level, which
  differs by encoding. Legacy levels carry a money value in every hex token and Java
  applies it per province (`GameSaver.recreateMap`), so the converter keeps it. Level-code
  levels start every province at 10 (R3): Java's campaign path runs `DecodeManager.perform`
  only, which skips `real_money`, and the `provinces` section has no consumer, so the
  converter records those values as notes but does not apply them. The code-side
  overrides in the packs' `onLevelLoaded` (`setProvinceMoney` on nine levels, e.g.
  Java 96 → 120, 103 → 250) are what players experienced, so they are applied. `LevelData`
  gains optional per-province starting money for all of this.
- Levels Java only plays with a feature we do not have are excluded from the MVP and
  listed in the manifest with the reason: Java 100 and 108 (fog of war forced on in
  `applySpecialParameters`) and the `LevelPack13` level with
  `goal:destroy_target_kingdom`. Core only knows elimination, and fog is a non-goal.
  A level with the diplomacy flag on would be excluded too; none has it.
- Numbering: the included levels in Java index order, numbered 1…N in our UI, with the
  Java index in the manifest. Our level 1 is Java 3. The map the renderer was built on,
  `level-1.json`, is Java 71 and lands around campaign level 37. Difficulty comes from
  each level's own header; the TS port's "easy" label on level 71 was wrong, Java has
  it as Balancer.
- `level-1.json` stays the development and acceptance map for M3–M5 ("the dev level"
  below). In M6 it is replaced by the converted Java 71 once the converter reproduces
  the same hexes, fractions, objects and units up to translation.

**MVP-5. Scope [call, sound removed by Cam].** In: title, level select with progress,
play with full HUD and undo, win/lose with retry/next, resume an in-progress game,
installable PWA, both backends, Blender models, floor grid, short animations. Out: the
non-goals in §4. Sound is first in line after the MVP.

**MVP-6. Devices and testing bar [Cam].** Target Chromium on Android and on desktop.
Testing is Chrome desktop with phone emulation (DevTools device mode, and Playwright
via `pwa/check.mjs` at 1440×900 and 390×844), nothing on real phones. iPhone and
Safari are not a special consideration until after the MVP. The WebGL2 bundle is still
built and must still pass the headless check. Size and first-load are measured in M3 and
that measurement becomes the budget.

**MVP-7. Milestone order [call].** M3 models and phone-emulation sanity → M4 playable
loop → M5 AI → M6 campaign → M7 polish and performance → M8 ship. §7 has the detail.

**MVP-8. Pending calls from M2 [call].**
- V2 tile tint: keep the canvas match the renderer already does; amend the wording in
  `docs/asset-spec.md` to "faction colour at 13% / 26% / 40% opacity over #11161F".
- R12 graves: switch to the Java behaviour (only the current fraction's graves become
  trees at its turn start), amend `specs/turns.allium` and `specs/trees.allium`, update
  the core test and the decisions entry in one commit.
- Blender models with floating parts (tower beacon, spearman tip, knight crown): leave
  as the spec draws them; judge in-game during M3 with side-by-side screenshots.
  Judged 2026-10-31 from the M3 close-ups: kept as drawn (V10).

**MVP-10. Buying a unit onto an enemy hex is an attack [call, confirmed by Cam].**
The original Antiyoy lets a province buy a unit directly onto an enemy or neutral hex it
could attack (`FieldManager.buildUnitByAttack`), and the Java AI's main attack path
depends on it (`ArtificialIntelligence.tryToAttackWithStrength`). `specs/units.allium`
PurchaseUnit requires an own hex, and R5 followed the spec; the game now follows Java.
Rule: `BuyUnit { at, strength }` is legal on a hex adjacent to the province that a unit
of that strength could capture (the same defence check as a move attack), the cost is
paid, the capture has the same consequences as a move attack (province split and merge,
hex cleared, no tree-cut reward per R6), and the bought unit arrives spent
(`setReadyToMove(false)` in Java), for the player and the AI alike. Purchases on own
hexes are unchanged. In M4: amend `specs/units.allium`, replace R5 in `decisions.md`,
change `check_buy` and `legal_commands` in core with spec-cited tests, run the
simulation, and have the UNIT tray item light up attackable hexes with the strength
picker showing which strengths can take each.

**MVP-11. Client-side only, hosted on sasky.nz [Cam].** The MVP has no server: no
accounts, no remote saves, nothing leaves the browser. Saves and campaign progress live
in the browser's localStorage for the MVP (a save is tens of kilobytes; decided by Cam
2026-10-31), behind a storage trait so IndexedDB is a drop-in later. It ships as static files on Cam's existing site, sasky.nz (Astro on
Netlify, repo `/Users/cam/Sasky/astro`, GitHub `sasky/astro`), under the route
`/antiyoy/`, the way that site already ships `public/pico8`. The game shell stays
self-contained so moving to a standalone domain later is a copy, and `antiyoy-core`
stays deterministic and command-based so remote saves and multiplayer can come later.

**MVP-13. A strong tower may replace a tower [Cam].** Java lets a province build a
strong tower on an own hex that already holds a tower, paying the full price
(`FieldManager.buildStrongTower`, `SelectionManager.canBuildOnHex`), and the Expert and
Balancer AIs upgrade front-line towers that way. `specs/buildings.allium` BuildStrongTower
required a free hex; the game follows Java (decided by Cam 2026-10-31). Amend the spec,
`buildings::check_build` and its test in M4 alongside MVP-10; the FORTRESS tray item
lights own tower hexes too.

**MVP-12. Where this lives [call].** This document is the design. `docs/roadmap.md` is
the short living tracker (milestone status, budget numbers, open decisions) and replaces
the deleted `TODO.md`. Each milestone gets its own implementation plan under
`docs/superpowers/plans/` when it starts.

## 7. Milestones

Each milestone ends with: `cargo test` green (core still under a second), `cargo clippy
--workspace --all-targets` clean, `pwa/build.sh` and `pwa/check.mjs` passing on both
backends and both viewports, screenshots for Cam, a commit, and `docs/roadmap.md`
updated. "Exit" lists are the acceptance criteria; the builder may add, not remove.

### M3 — Real models and phone-emulation sanity (short)

Goal: the web build uses the Blender models, the phone rendering path is right, and we
have numbers.

In scope:
- Rebuild both bundles. Confirm from the log that each of the 25 models loads and no
  placeholder is used. Compare against the M2 placeholder screenshots and the spec
  sizes; fix any pivot, scale or material-key problem in `assets/blender/build_assets.py`
  and re-export (never hand-edit a `.glb`).
- Side-by-side screenshots of the floating-part question for Cam (MVP-8).
- DPR cap (V7): render the 3D camera into an offscreen image sized css × min(dpr, 2)
  and present it full-screen through a 2D camera; map picking from cursor to image
  pixels. Verify at emulated DPR 3 that the board scale stays 46 px per css unit at
  zoom 1 and the render buffer is capped. Note the Playwright DPR caveat in
  `check.mjs`; if the fix makes DPR emulation usable, extend the check, otherwise
  document how to verify in DevTools.
- Floor grid: lines in the player's slot colour at 6–12% alpha, fading to 0 at a horizon
  line at 45% of the frame (asset-spec §Camera). Keep it on the opaque or transparent
  pass as fits; it must not add bloom haze.
- Measure and record in `roadmap.md`: wasm size raw and brotli per bundle, total
  first-load bytes, time to first frame on Chrome desktop with phone emulation and
  "Fast 4G" throttling. Propose a budget from these; Cam confirms.

Exit: models visible in both bundles; DPR-3 emulation renders at the right scale with a
capped buffer; floor grid present; numbers in `roadmap.md`; screenshots for Cam.

### M4 — Playable loop: HUD, recruit and build, autosave

Goal: level 1 can be played to the end with fingers only, and survives a reload.

In scope:
- HUD plugin in Bevy UI (MVP-2), per `docs/asset-spec.md` §HUD and §Layouts: funds
  chip (funds and profit per turn of the selected province), turn chip, menu button
  (opens a stub until M6), build tray (UNIT, TOWER, FORTRESS, FARM, TREE with costs;
  states selected / default / can't afford / disabled), unit strength picker 1–4
  (desktop above UNIT; phone as the RECRUIT / BUILD bottom sheet with 2×2 option
  cards and cancel), undo, END TURN (filled accent, pulses on the shared clock from
  `HudSnapshot.pulse_phase` when `any_unit_ready` is false), context hint chip, and
  hex info on long-press (400 ms) or hover: owner, defence, province funds, tent cover.
- Three layouts: phone portrait (< 600 css px wide), phone landscape (short side < 500),
  tablet/desktop (≥ 900), switching on resize. Phone margins 16 px plus safe-area inset
  where the platform can report one; desktop 32.
- Placement flow: choose a tray item → legal target hexes light up (from
  `legal_commands`) → tap one → the matching `Command` goes out as `UiCommand`. Esc
  or tapping elsewhere cancels. Keys 1–4, T, F, E, Z, Esc as the spec lists. When a
  bottom sheet is open, pan so the focus hex stays visible above it.
- Buy-as-attack (MVP-10): spec amendment, core rule and tests, then the HUD targets for
  buying a unit onto an attackable hex. Do this first in M4 so the HUD is built against
  the final rule.
- Win / lose overlay from `GameStatus` with RETRY (reload the level) and NEXT (disabled
  until M6).
- `HudSnapshot` grows whatever the HUD needs (costs, affordability, legal tray items,
  hint text, selected province, status). It stays a plain data struct.
- Autosave: a `Storage` trait in the game crate with a web implementation on
  localStorage (via web-sys; core stays clean; IndexedDB later if saves grow) and a
  native implementation on a file. Save the serde `State`, the level id and a format version after
  every applied command and at end turn. On launch, resume if a save exists. Undo
  history is not saved (R17 already clears it at end turn).
- Pivot report for Cam (MVP-2): what matched the sheets, what did not, what it cost.

Exit: win the dev level against `RandomAi` using only the HUD, on desktop and in phone
emulation portrait and landscape; close and reopen resumes mid-turn; screenshots next to
sheets 08, 09 and 10; pivot report delivered.

### M5 — Heuristic AI

Goal: rivals play like Antiyoy's AI at four difficulties.

In scope:
- Port the Java Generic-rules AI chain (MVP-3) into `antiyoy-ai`: shared base
  behaviour, then Easy, Normal, Hard, Expert and Balancer. Everything goes through
  `legal_commands`, `check` and `apply`; the AI never reaches into state internals the
  player could not see.
- `Difficulty` enum in `antiyoy-ai` matching the level data codes; a factory from
  difficulty to `Box<dyn Ai>`.
- Simulation tests extended: each difficulty under several seeds for 200 rounds with
  invariants after every command, determinism (same seed, same game), and a
  non-gating report of win rates between difficulties over N seeds.
- Budget: an AI turn on the dev level takes under 100 ms in a release native build;
  measure in the simulation and record in `roadmap.md`. Re-measure in M6 on the largest
  11-fraction campaign level.
- Game crate: rival turns use the level's difficulty; the player must be able to see
  what rivals did (minimal pacing or a brief highlight of changed hexes; builder's
  call, reduced-motion aware).

Exit: the dev level on Normal is winnable but not trivial for Cam, and on Balancer it
is a real fight; all simulations pass; AI
decisions logged as A1…; budget recorded.

### M6 — Campaign

Goal: the full set of authored Antiyoy levels, with progression, menus and saved
progress.

In scope:
- Level converter (MVP-4) as a binary in `antiyoy-levels`, handling both encodings;
  output committed under `crates/levels/data/campaign/` with a manifest (our number,
  Java index, name, size, fractions, difficulty, and excluded-with-reason entries).
  `LevelData` gains optional per-province starting money. Every included level loads
  and passes `invariants::check` after `start` in a test; a simulation smoke test plays
  a sample across sizes, including an 11-fraction level.
- Check the converted Java 71 against `level-1.json`: same hexes, fractions, objects
  and units up to translation. Then drop `level-1.json` in favour of the campaign copy
  and point the dev entry point at it.
- Menus in Bevy UI: title (CONTINUE when a game save exists, CAMPAIGN), level select
  grid with locked / unlocked / completed states, in-game menu (resume, restart, quit to
  level select). Win marks the level complete and unlocks the next; NEXT goes straight
  into it. Progress is saved through the `Storage` trait alongside the game save.
- Loader and service worker: level JSON is bundled into the wasm or served as versioned
  files under `pkg/<build>/`, whichever keeps first load within budget.

Exit: the first five campaign levels (Java 3, 5, 6, 8, 11) can be played in sequence
with progress surviving a reload; every converted level passes the load test; menus match the spec's glass style;
headless check passes.

### M7 — Polish and performance

Goal: it feels finished within the MVP's scope.

In scope:
- Animations: unit move slide, merge, attack and capture feedback, tent face on/off,
  tree growth and grave appearance, end-turn transition. All short (roughly 120–250 ms),
  all respecting reduced motion, all compatible with render-on-demand (V6). Numbers not
  in the spec are the builder's call and get logged as V-series decisions.
- Performance against the M3 budget: wasm size, first load, idle at 0 redraws, AI turn
  time, steady 30 fps while pulsing in phone emulation.
- Accessibility pass against the spec: touch targets ≥ 44, nothing hover-only, contrast
  of text on glass, reduced-motion coverage.
- A manual QA script (`docs/qa-checklist.md`) a human can run in ten minutes on desktop
  and in phone emulation.

Exit: budget met or Cam has signed off on the overage; QA script passes; screenshots.

### M8 — Ship on sasky.nz

Goal: a public URL on Cam's site that installs.

In scope:
- `pwa/build.sh` takes a base path (`/antiyoy/`): asset URLs, `manifest.webmanifest`
  `start_url` and `scope`, and the service worker registration and scope all live under
  it. The default stays `/` so the local server and a future standalone host keep
  working.
- A `pwa/deploy.sh` that builds and copies `pwa/dist/` into the site repo at
  `public/antiyoy/`, replacing the previous build; the site's normal Netlify deploy
  ships it. The script never commits or pushes in the site repo; Cam does that.
- Netlify configuration in the site repo's `_headers` (and `_redirects` if needed):
  `Content-Type: application/wasm`, immutable caching for `pkg/<build>/`, no caching
  for the shell. Decide whether to keep the prebuilt `.br` files or rely on Netlify's
  on-the-fly compression; document it.
- An Astro page on the site that introduces the game and links to `/antiyoy/`; the game
  route itself is full-bleed with no site chrome, so it installs as its own app.
- Install UX: maskable icons, splash, an install hint on first visit, a version string
  in the menu from the build id.
- Update path: two builds deployed in sequence; the service worker drops the old
  `pkg/` and the page picks up the new build without a stale mix, under the `/antiyoy/`
  scope.
- `README.md` for this repo (what it is, how to build, how to deploy).

Exit: `https://sasky.nz/antiyoy/` installs on Chrome desktop and in Android emulation;
Lighthouse reports installable; the update path verified; roadmap marked done.

## 8. Cross-cutting rules for the builder

- **Plans.** Each milestone starts by writing its implementation plan with the
  superpowers writing-plans skill into `docs/superpowers/plans/`, then executing it with
  tests first. Tasks are small and independently committable.
- **Verification before claims.** No milestone is reported done without the commands in
  §7's preamble having been run and their output shown.
- **Decisions.** Rule interpretations → R-series; visual → V-series; platform →
  D-series; AI → A-series; campaign/levels → C-series. When a decision changes a rule,
  amend the `.allium` spec and the test in the same commit.
- **Architecture guardrails.** `antiyoy-core` stays free of engine and platform
  dependencies. The HUD touches the game only through `HudSnapshot` and `UiCommand`.
  Storage is behind a trait. Level JSON carries a format version.
- **Shared checkout.** Check `git status` before committing; stage only your files;
  never `git add -A`.
- **Asking Cam.** Anything on the locked list, any heavy dependency, any conflict
  between sources, the HUD pivot, and the budget. Everything else: decide, log, move on.

## 9. Left to the builder

Bevy UI feature flags and text pipeline for 0.20.1; the safe-area mechanism on the
web; icon rasterisation tooling; the exact render-to-texture setup for the DPR cap;
IndexedDB plumbing details; animation timings not in the spec; the AI pacing on rival
turns; how levels are packaged for the service worker; Netlify header details;
the shape of the manifest file; test organisation inside each crate.
