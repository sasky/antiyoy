# Antiyoy Grid — Rust + Bevy rebuild

Turn-based hex strategy (a remake of Antiyoy) in Rust: a pure rules engine plus a
Bevy 0.20 renderer compiled to WASM and shipped as an installable PWA. Native and
app-store builds come later, so nothing web-only goes into `core`.

## Commands

```sh
cargo test                       # core + levels + ai (default members; no Bevy)
cargo test -p antiyoy-core       # rules only — keep this fast (< 1 s)
cargo test -p antiyoy-ai --release --test simulation   # 200-turn sims on the dev map (level 37) + invariants (heuristic sims run reduced under debug: 1 seed, 30 rounds)
cargo test -p antiyoy-levels --release --test campaign  # every converted level loads and is valid, a sample plays 50 random rounds under invariants, Java 71 = level 37 (release for the full sample)
cargo run -p antiyoy-levels --bin convert-campaign -- android/core/src/yio/tro/antiyoy/gameplay/campaign crates/levels/data/campaign   # re-convert the Java campaign (output committed; decisions C1–C5)
cargo test -p antiyoy-ai --release --test ladder -- --ignored --nocapture       # difficulty ladder report (~46 s; roadmap M5 notes)
cargo test -p antiyoy-game --release pacing_report -- --ignored --nocapture     # rival pacing report (the dev map, level 37, Easy/Normal/Balancer; roadmap M5 notes)
cargo run -p antiyoy-game        # native window (dev loop; fastest way to look at the board)
pwa/build.sh                     # web build: WebGPU + WebGL2 bundles → pwa/dist (release, wasm-opt, brotli)
pwa/build.sh webgl2              # one backend only
pwa/serve.sh                     # http://localhost:8080, brotli-aware (PORT=… to change; ?backend=webgpu|webgl2 to force one)
pwa/sizes.sh                     # per-bundle wasm raw/.br, JS glue, first_load (shell + glue + wasm.br + models, a model counts its .br; the byte ceilings) and all_in (+ fonts .br + @3x icons; ≈ check.mjs transferBytes). Run after a build
assets/fonts/subset.sh           # regenerate the Latin subsets in assets/fonts from assets/fonts/full/ (needs uv; asserts the glyph set and Saira's weight axis)
PLAYWRIGHT_DIR=<dir with node_modules/playwright> node pwa/check.mjs <outdir>   # headless check, both backends × desktop/phone × the root (title) and `?level=37` (the game)
#   env: BACKENDS="webgpu webgl2"  WAIT_MS=12000  THROTTLE=fast4g (CDP Fast 4G)  DPR=3 (--force-device-scale-factor=3; runs only phone-dpr3, which emulates 3 to match)  VIEWPORTS="desktop phone phone-dpr3" (filter)  PAGES="title level" (filter)  LEVEL=37  URL=…
#   THROTTLE blocks service workers (true first load); also asserts the render buffer cap (scale <= 2)
#   reports firstFrameMs, transferBytes, models, target, targetAfterRotate, layout, layoutAfterRotate; errors on unknown material,
#   models != 25 glb, target != viewport, HUD layout != expected (desktop 1440×900 and rotated, phone-portrait 390×844,
#   phone-landscape after the rotate; the last `hud: layout …` line), console errors; the title visit (screenshot
#   `<backend>-<viewport>-title.png`) checks console errors and models only, without the rotate
PLAYWRIGHT_DIR=… LAYOUT=desktop|phone|landscape node pwa/tools/play.mjs   # scripted win via taps only (M4 acceptance; needs an ANTIYOY_PROBE=1 build): LEVEL (default 37, `?level=`; on 37 the rivals play `?ai=easy`, like-for-like with M4/M5); env BACKEND URL OUT MAX_ROUNDS RESUME_ROUND AI INSTANT=1 MODELS=1
PLAYWRIGHT_DIR=… CAMPAIGN=1-5 OUT=… node pwa/tools/play.mjs   # campaign mode: fresh storage, title → CAMPAIGN → cell 1 → win → NEXT → reload → level select … through 5, each at its own difficulty (`ai=instant`); campaign.json + level select shots
PLAYWRIGHT_DIR=… node pwa/tools/fasttap.mjs      # phone MENU tapped 4× three ways, counts `ui: button MENU` (V16 same-frame taps; env BACKEND URL)
cargo clippy --workspace --all-targets
```

Native dev env vars (`crates/game/src/main.rs`): `ANTIYOY_SCREENSHOT=out.png` (save + exit),
`ANTIYOY_SIZE=390x844`, `ANTIYOY_SELECT=i1,i2` (that hex's ready unit, else its province),
`ANTIYOY_PLACE=<unit|tower|fortress|farm|tree>[:strength]` (then enter placement, e.g. `unit:2`),
`ANTIYOY_REDUCED_MOTION=1`, `ANTIYOY_PHONE=1`,
`ANTIYOY_DPR=3` (emulated pixel ratio; the board renders at min(dpr, 2)), `ANTIYOY_ZOOM=<f32>`,
`ANTIYOY_LOOK=i1,i2` (centre on a hex), `ANTIYOY_PLACEHOLDERS=1` (skip the .glb models),
`ANTIYOY_SHOWCASE=1` (one of each model in the human's province), `ANTIYOY_STATUS=won|lost` (the dev map,
`board::LEVEL` = 37, without rival / human land, first END TURN sent: the game-over overlay; RETRY restarts the real level), `ANTIYOY_SAVE_DIR=<dir>` (native autosave folder, default `.antiyoy-save`; it also holds the campaign progress
file `antiyoy.progress.json`; the web uses `localStorage['antiyoy.save']` and `localStorage['antiyoy.progress']`; `SHOWCASE`, `STATUS`, `SCREENSHOT`, `SELECT`, `PLACE` and `LOOK` sessions neither
resume nor write a save or progress, so a dev run never loads or clobbers the developer's game), and the calibration knobs
`ANTIYOY_TONEMAP=none|agx|aces|reinhard|tony` (`agx` and `tony` need `cargo run -p antiyoy-game --features luts`:
the bundles ship without the tonemapping LUTs, decisions D4, and without the feature the knob warns and uses `none`),
`ANTIYOY_AMBIENT`, `ANTIYOY_KEY`, `ANTIYOY_BLOOM`, `ANTIYOY_BLOOM_T`; also
`ANTIYOY_SAFE_AREA=t,r,b,l` (emulated safe-area insets, css px) and `ANTIYOY_PROBE=1` (`probe:` log lines for
scripted play-throughs: camera projection, board state, selection, HUD button rects; decisions D3),
`ANTIYOY_AI=easy|normal|hard|expert|balancer|master` (rivals play that difficulty instead of the level's header one; the dev map, level 37 = Java 71 with 7 fractions, is Balancer),
`ANTIYOY_AI_INSTANT=1` (every rival turn plays at once instead of one command per 0.12 s, collapsing after 20; decisions A9),
`ANTIYOY_LEVEL=N` (web `?level=N`: a dev and test deep link that starts campaign level N fresh, straight in the game,
ignoring locks; its first command overwrites any current save; without a dev knob it writes both the save and the
campaign progress, so a deep-linked win counts as a real win and unlocks the next level; an unknown N opens the title; a
plain run opens on the title), `ANTIYOY_SCREEN=title|levels` (open on that screen for screenshots; reads the save for CONTINUE, never writes).
Web: `?level=N`, `?backend=webgpu|webgl2`, `?reduced-motion`, `?placeholders`, `?ai=easy|normal|hard|expert|balancer|master`,
`?ai=instant` (may repeat, e.g. `?ai=balancer&ai=instant`; `check.mjs` always passes `ai=instant`), `?probe` (only on a bundle built with
`ANTIYOY_PROBE=1 pwa/build.sh`; the default bundles drop the probe). Headless checks use deviceScaleFactor 1
normally; for DPR 3 use `DPR=3`, where the emulated factor must equal
`--force-device-scale-factor` (an emulated factor that differs from Chrome's desyncs winit's canvas sizing).

Setup (once): `rustup` reads `rust-toolchain.toml` (stable + wasm32-unknown-unknown);
`cargo install wasm-bindgen-cli --version <version of wasm-bindgen in Cargo.lock> --locked`;
`brew install binaryen brotli uv` (`uv` only for `assets/fonts/subset.sh`).

## Layout

| Path | What |
|---|---|
| `crates/core` (`antiyoy-core`) | Rules engine. No Bevy, no web-sys. Deterministic (seeded `GameRng` in the state), serde state, `apply(&mut State, Command) -> Result<Vec<Event>, RuleError>`, undo via `UndoStack` snapshots, `invariants::check`. |
| `crates/levels` (`antiyoy-levels`) | Loader for the level JSON (format inherited from the former TS port), the Java campaign parsers and the `convert-campaign` bin, and the converted campaign (`data/campaign/NNN.json` + `manifest.json`, embedded: `campaign()`, `bundled(n)`; 118 levels, decisions C1–C5, D5). |
| `crates/ai` (`antiyoy-ai`) | AI over core. `make_ai(difficulty, fraction, seed)`: `heuristic::HeuristicAi<Brain>`, the Java Generic chain Easy, Normal, Hard, Expert, Balancer (Master → Balancer), planning each turn on a scratch state through `apply` (decisions A1–A9); `RandomAi` for the random simulation. Holds the simulation, determinism, budget and ladder tests. |
| `crates/game` (`antiyoy-game`) | Bevy app: rendering, camera, input, unit-state animation. Reads core state, sends `Command`s. Screens (`screens.rs`: title, level select, playing; M6), campaign progress (`progress.rs`), autosave (`storage.rs`; decisions I10, I12). |
| `crates/game/src/hud/` | The Bevy UI HUD (M4): reads only `HudSnapshot` (platform facts included: dpr, reduced motion, safe area) and writes only `UiCommand`, so an HTML pivot replaces this directory. Rebuilt whole on a layout, safe-area or screen change (`CurrentLayout`); positions per layout from canvas sheets 08/09/11, sizes from the asset-spec tokens (decisions H1–H12, V11–V16). |
| `pwa/` | `index.html`, `loader.js` (picks the bundle via `navigator.gpu`), `sw.js`, manifest, icons, `build.sh`, `serve.sh`. Output in `pwa/dist/` (ignored). |
| `assets/models/` | Blender `.glb` files named as in asset-spec.md; the game loads `<name>.glb` if present, else a procedural placeholder. |
| `docs/` | Design docs (asset-spec, design-concepts, tech-stack, kickoff-prompt), `decisions.md` (rule + visual interpretations), `blender-agent-prompt.md` (the .glb contract). |
| `specs/` | The nine Allium rule specs (`*.allium`): the rules source of truth. |
| `android/` | Reference only — the Java original. Do not edit. |

## Sources of truth

- **Rules:** `specs/*.allium`. If a rule is ambiguous: the spec, then the Java original
  (`android/core/src/yio/tro/antiyoy/gameplay`). Log every interpretation in `docs/decisions.md`.
  (The earlier TypeScript port was removed on 2026-10-30; `git log --all -- web` finds it if a
  ported test's origin is ever needed.)
- **Visuals:** `docs/asset-spec.md` (sizes, colours, materials, states). Canvas for reference:
  https://claude.ai/artifact/74tmbyigbvRe8ZGpQPzxfs (sheet 08 desktop, 09–11 phone, 13 unit states).
- When sources disagree, asset-spec wins for visuals and the .allium specs win for rules —
  but raise the conflict with Cam rather than silently picking.
- Locked (ask before changing): Bevy 0.20 pinned exactly (`=0.20.1`); wasm with WebGPU + WebGL2
  fallback; PWA first; Generic ruleset (knight always wins; player = fraction 0, neutral = 7,
  fractions 0–10); "Prism" look with Light Tents; occlusion "as is"; ready state = ring pulse.
  Also ask before adding a heavy dependency.

## Conventions

- Grid: axial, `i1` = r (+r north), `i2` = q; world x = 1.5·q, north = √3·(r + q/2), 1 unit =
  hex circumradius. `Dir` order N, NE, SE, S, SW, NW = TS `getAdjacentHexes` order; Light Tent
  face i sits over neighbour i. Bevy: east = +X, north = −Z, up = +Y.
- Fraction → colour slot: 0–6 → slots 01–07, 7 = neutral #323D50, 8–10 → slots 08–10.
- Material names from the spec (`M_GlassBody`, `M_Edge`, …) are lookup keys, also in glTF.
  Faction colour is applied at runtime; one mesh per asset, never per faction.
- Core: every state change goes through `apply`; a rejected command must leave the state
  untouched (validate first, then mutate). No `HashMap` iteration in rules (determinism);
  all randomness from `state.rng`.
- Tests: tests ported from the former TS port keep its case names and expectations; new tests cite the spec rule.
- Bevy APIs change every release: check the source in `~/.cargo/registry/src/*/bevy*-0.20.1`
  (examples ship in `bevy-0.20.1/examples`) instead of relying on memory.
- Commits use the repo identity (`sasky <cam@sasky.nz>`); GitHub account `sasky`. Don't push
  unless asked.
