# Kickoff: Antiyoy Grid — Rust + Bevy rebuild

_Historical: the prompt M0–M2 were built from. The TypeScript port in `web/` it refers to was removed on 2026-10-30; its Allium specs now live in `specs/`._

You're starting the Rust rebuild of my Antiyoy remake: a turn-based hex strategy game played in the browser on phones and desktop (installable PWA), written in Rust with Bevy and compiled to WASM. The visual design is done and locked. In this session, build the foundation: the rules engine first, then a rendered board running on the web.

## Read these first
1. Repo: this one, at /Users/cam/Sasky/antiyoy (github.com/sasky/antiyoy).
   - `TODO.md`: status of the earlier TypeScript port, plus what it never implemented.
   - `web/specs/*.allium`: the game rules (hex-grid, units, provinces, combat, economy, buildings, trees, turns, campaign). These are the source of truth for rules, and they include `invariant` blocks.
   - `web/src/domain/*.ts` and `web/tests/*.test.ts`: the partial TS implementation and its tests (111 passing, according to TODO.md).
   - `web/src/data/levels/level-1.json`: the first level (23×23, 3 factions).
   - `android/`: the original Java/libGDX game. Consult it when a spec is unclear.
2. Design docs, already in `docs/` (copied from my claude.ai Project "antiyoy remake"; they're untracked on `main` until you commit them in M0):
   - `docs/asset-spec.md`: the source of truth for every size, colour, material and state.
   - `docs/design-concepts.md`: the decisions log.
   - `docs/tech-stack.md`: the architecture.
   - `docs/kickoff-prompt.md`: this prompt.
3. Visual reference, a Claude Design canvas: https://claude.ai/artifact/74tmbyigbvRe8ZGpQPzxfs. It has sheets 01–13. Sheet 08 is the target desktop frame, sheets 09–11 are the phone layouts and sheet 13 shows the unit states. It may need my login; if you can't open it, work from the docs.

When sources disagree, asset-spec.md wins for visuals and the .allium specs win for rules. Tell me about any conflict rather than picking one silently.

## Locked decisions
- **Engine:** Bevy 0.20 (released Oct 2026), pinned to an exact version. Your training data may predate 0.20, so check docs.rs/bevy and the 0.19→0.20 migration guide instead of guessing APIs.
- **Target:** wasm32 in the browser, with WebGPU and a WebGL2 fallback; both must work. Find out whether Bevy 0.20 can choose the backend at runtime from a single binary. If it can't, build two bundles and pick one in the JS loader by checking `navigator.gpu`.
- **Distribution:** PWA first (manifest, plus a service worker that caches versioned .wasm and .glb files cache-first). Native and app-store builds come later; don't block them, which means no web-only APIs in `core`.
- **Rules:** the Generic ruleset (a knight always wins). The player is fraction 0, fraction 7 is neutral, and there are up to 11 fractions (0–10).
- **Look:** the "Prism" direction. Towers and fortresses use the Light Tent. Occlusion is "as is": pieces are solid and the depth buffer decides what's visible. Units poking through tent faces is accepted.
- **Ready-unit state:** the ring pulse described below. The hop alternative was rejected.

## Repo layout
Work in this repo on a new branch, `rust-bevy`, created from `main`. Leave `android/` and `web/` untouched; they are references. Add these at the root:
- `Cargo.toml`: the workspace. Prefix package names with `antiyoy-` (`antiyoy-core`, `antiyoy-ai`, `antiyoy-levels`, `antiyoy-game`), because a package named `core` clashes with Rust's built-in `core` crate.
- `crates/core`: pure rules, with no Bevy and no web-sys.
  - Deterministic: all randomness goes through an injected seeded RNG, so tests and replays are reproducible.
  - Game state is serde-serialisable.
  - The API takes commands and returns events: `apply(&mut State, Command) -> Result<Vec<Event>, RuleError>`. Commands cover move/attack, merge, buy unit, build tower/fortress/farm, plant tree and end turn.
  - Undo works through state snapshots.
  - The renderer, a future HUD, the AI and any later multiplayer all go through this one entry point.
- `crates/ai`: a heuristic AI over `core` (a stub is fine for now).
- `crates/levels`: the level loader for the TS JSON format, plus the bundled levels.
- `crates/game`: the Bevy app (rendering, camera, input, animation). It reads core state and sends commands.
- `pwa/`: index.html, the loader JS, the manifest, the service worker, icons and the build script. It's called `pwa/` because `web/` is already the TS port.
- `assets/models/`: .glb files from Blender (none exist yet).
- `docs/`: the design docs, plus `docs/decisions.md` for rule interpretations you make.
- `CLAUDE.md`: write one covering the build, test and serve commands, the layout, the source-precedence rules above and the code conventions.

## Hex grid (already resolved, don't re-derive)
Flat-top hexes. Level files and the TS code use (index1, index2), written `i1, i2` in the JSON. Treat these as axial coordinates: r = index1, q = index2, with +r pointing north. The world position (1 unit = hex circumradius) is x = 1.5·q, north = √3·(r + q/2). This matches the original `android/core/src/yio/tro/antiyoy/gameplay/Hex.java`.

With that mapping, the TS `getAdjacentHexes` direction list, in order, is:

| Index | Direction | Neighbour |
|---|---|---|
| 0 | N | (i+1, j) |
| 1 | NE | (i, j+1) |
| 2 | SE | (i−1, j+1) |
| 3 | S | (i−1, j) |
| 4 | SW | (i, j−1) |
| 5 | NW | (i+1, j−1) |

The "right / down-right…" comments in hex.ts are wrong for this orientation, so ignore them. Use a `Dir` enum in this order; Light Tent face i sits over neighbour i.

In Bevy (Y-up), east is +X, north is −Z and up is +Y. This is the same mapping the glTF exporter applies to Blender's Z-up, +Y-north scenes.

## Rendering (numbers are in asset-spec.md; the essentials are here)
- **Camera:** orthographic, pitched 36.9° below horizontal (sin 0.6 / cos 0.8), yaw 0, looking north.
  - Scale is 46 px per unit at zoom 1.0. The zoom range is 0.7–1.6×. Default zoom is 1.0 on desktop, 0.85 on a portrait phone and 0.62 on a landscape phone.
  - Sanity check: screen_x = 46·x and screen_y = −46·(0.6·north + 0.8·height).
- **Lighting:** HDR plus bloom, clear colour #07090D, and a dim ambient light plus one dim key light from the east. West faces should read about #0C1018 and east faces about #172030.
- **Materials:** use the names in the spec as lookup keys: M_GlassBody, M_Edge, M_Cap, M_TileTop, M_Underglow, M_TentFace, M_Growth, M_Grave.
  - Faction colour is applied at runtime, either through per-faction material instances or a tint uniform.
  - One mesh per asset, never one mesh per faction.
- **Faction colour slots:** fractions 0–6 map to slots 01–07, fraction 7 is neutral (#323D50), and fractions 8–10 map to slots 08–10.
- **Tent faces:** alpha blend, double-sided, no depth write, drawn after the opaque pass.
- **Placeholder meshes:** the Blender .glb files don't exist yet, so build procedural placeholders in Rust with the spec's exact names and dimensions:
  - tile_hex
  - unit_1_peasant … unit_4_knight
  - bld_town, bld_farm, bld_tower, bld_fortress
  - tent_face, tent_face_fort, tent_edge, tent_base, tent_crystal
  - fx_ready_ring
  - nat_pine, nat_palm, nat_grave

  If `assets/models/<name>.glb` exists, load it instead, so swapping in Blender output needs no code change. Material names in the glTF are the lookup keys.
- **Phone performance:**
  - Render on demand, since the game is turn-based. While ready units are pulsing, cap the redraw rate (try 30 fps and measure).
  - Cap device pixel ratio at 2, use half-resolution bloom and no MSAA on phones.
  - Trim Bevy's default features, then run wasm-opt and brotli.

## Light Tent rules
For each face i of a tower or fortress, look at neighbour i:
- **ACTIVE:** the neighbour is owned by the tower's owner. Show the face and its ribs.
- **OFFLINE:** the neighbour is held by a rival or is neutral. Hide the face, show a dashed #6B7686 outline, and draw the base segment dashed in that hex's colour.
- **NONE:** the neighbour is water or off-map. Draw no face and no base segment.

Recompute whenever ownership changes on any hex next to a tower or fortress. The geometry is in asset-spec.md.

## Unit states (locked)
- **READY** (can still act this turn): `fx_ready_ring`, a flat ring on the ground.
  - Radius grows 0.34 → 0.60 while alpha falls 0.8 → 0, on a 1.6 s loop, using M_Edge.
  - The unit's M_Cap emission breathes 5.0 ↔ 3.0 on the same sine.
  - One global clock, so every ready unit pulses in sync.
- **SELECTED:** lift 0.10 over 120 ms with ease-out; the ring and breathing stop.
- **MOVED / spent:** M_Cap ×0.25, M_Edge ×0.35, base disc hidden, no ring. Resets when the owner's next turn starts.
- **RIVAL** (not your turn): full brightness, never pulses.
- **Rules:** purchases spawn ready; a merged unit is ready only if both units were ready; units with no legal move still pulse.
- **Reduced motion** (`prefers-reduced-motion`): no pulse; instead, a static ring at r 0.50 and 50% alpha.
- When no unit is ready, END TURN pulses on the same clock. The HUD comes later, so for now just expose an "any unit ready" flag.

## Milestones for this session
At the end of each milestone, commit using the repo's existing git identity (see `git log -1`) and give me a short summary. Then carry on to the next one unless something needs my decision. Don't push.

**M0: Setup**
- Create the branch and commit the design docs already in `docs/`.
- Write `CLAUDE.md` and the workspace skeleton.
- Add `rust-toolchain.toml` (stable, plus the wasm32-unknown-unknown target).
- Set up a one-command web build and a local serve.
- Get `cargo test` green.

**M1: Core rules**
- Port types, hex, province, combat, economy and level-loader. Port the TS tests as Rust tests with the same cases and the same expected results.
- Then implement what the TS port never did, working straight from the specs:
  - units: reachable hexes (BFS up to MOVE_LIMIT 4), move/attack, merge, purchase
  - buildings
  - trees, using the seeded RNG
  - turns: turn-start phases, bankruptcy, starvation, end turn, win/lose, and the wiring that splits or merges provinces after a capture
- Write tests from each spec's rules.
- Add a headless simulation: play 200 turns of level-1 with a random-legal-move AI under fixed seeds, and assert every `invariant` from the .allium specs after each command.

**M2: Board on the web**
- A Bevy app showing level-1 in the browser:
  - tiles in faction colours
  - the placeholder pieces
  - Light Tents with their face states
  - unit states, including the ready pulse
  - the camera with pan and zoom: mouse drag and wheel, plus touch drag and pinch
  - tap a unit to select it and show its move range (tile tint 0.26) and attack targets (dashed white inset hex)
- Must work at 390×844 portrait and at desktop size.
- Add the PWA manifest and service worker so it installs.
- Report the WASM size (raw and brotli), and whether both WebGPU and WebGL2 run.
- Take a headless-browser screenshot of the board and compare it against the numbers in asset-spec.md.

**Out of scope for now:**
- The HUD. Bevy UI vs an HTML overlay is still undecided, so keep a clean seam: the HUD reads a state snapshot and emits commands.
- AI beyond the stub.
- Menus and the campaign.
- Sound.
- Animation beyond the unit states.
- Multiplayer. Keeping `core` deterministic and command-based leaves it possible later.

## How to work with me
- Spec first. If a rule is ambiguous, check the .allium spec, then the TS code, then the Java original, and log what you decided in `docs/decisions.md`.
- Ask me before changing anything in the locked list or adding a heavy dependency.
- Keep `core` free of engine and web dependencies, and keep `cargo test -p antiyoy-core` fast.
