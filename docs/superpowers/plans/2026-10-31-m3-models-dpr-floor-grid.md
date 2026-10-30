# M3 — Real models, DPR cap, floor grid, numbers: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The web build shows the 25 Blender models, renders phones at a capped pixel ratio through an offscreen target, draws the floor grid, settles the two M2 rule/visual calls, and records size and load numbers for the budget.

**Architecture:** Everything stays in the existing crates. The 3D camera in `crates/game/src/camera.rs` gains an image render target whose pixel size is `css × min(dpr, 2)`; a new `present.rs` owns that image and a 2D camera that shows it full-screen, resizing both when the window changes. The floor grid is one quad with a custom unlit `Material` whose shader draws the hex lattice and fades it by screen position. Core changes are limited to the graves rule. Measurement is tooling in `pwa/` plus two log lines the headless check parses.

**Tech Stack:** Rust stable, Bevy `=0.20.1` (`bevy_pbr` custom `Material`, `RenderTarget::Image`, `Camera2d` + `Sprite`), wasm-bindgen, Playwright through Chrome (`PLAYWRIGHT_DIR=/Users/cam/Sasky/astro`), Python 3.9 for the local server, Blender 5.2 at `/Applications/Blender.app/Contents/MacOS/Blender`.

**Spec:** `docs/superpowers/specs/2026-10-30-mvp-roadmap-design.md` (§7 M3, MVP-6, MVP-8) with `docs/asset-spec.md` (§Camera & rendering) and `docs/decisions.md` (V2, V7, R12).

## Global Constraints

- Bevy pinned `=0.20.1`; check APIs in `~/.cargo/registry/src/*/bevy*-0.20.1`, not memory. No new dependencies without asking Cam (the floor shader uses what `bevy_pbr` ships).
- `antiyoy-core` stays free of Bevy, web-sys and platform code. `cargo test -p antiyoy-core` stays under one second.
- Both wasm bundles (`webgpu`, `webgl2`) must build and pass `pwa/check.mjs` at 1440×900 and 390×844. WebGL2 has no storage buffers: shader uniforms only.
- Visual truth is `docs/asset-spec.md`; calibrated colours from decisions V1 must not move: void `#07090D`, neutral tile top `#10161F` (±2 per channel in sRGB when sampled from a native screenshot).
- Models are never hand-edited: a model fix is a change to `assets/blender/build_assets.py` followed by a re-export.
- Every interpretation goes in `docs/decisions.md` (R/V/D series). When a rule changes, the `.allium` spec, the core test and the decision change in the same commit.
- Shared checkout: run `git status` before every commit and stage only the files named in the task. Never `git add -A`. Commit as the repo identity; never push.
- Testing bar (MVP-6): Chrome desktop with phone emulation only, no real devices.

## Review Focus

- **Window or pixel-ratio change at runtime** (rotate the emulated phone, browser zoom): the offscreen target must follow or the board renders stretched or soft. Pinned in Task 5 (resize system) and Task 7 (the check rotates the viewport and reads the `target:` log).
- **Tap mapping after the render-target change**: if the target's logical size ever differs from the window's, every tap selects the wrong hex. Pinned in Task 5 by the `target:` log asserting logical = window, checked natively at DPR 3 and in Task 7.
- **Shader compile failure on one backend**: a WGSL construct WebGL2 rejects would blank the whole frame on that bundle only. Pinned in Task 6 (both backends in the check, zero console errors, grid pixel sampled on the WebGL2 screenshot).
- **A glTF primitive with an unknown material name** silently becomes `M_GlassBody` and a part renders wrong. Pinned in Task 1 (a `warn!` per unknown name; the check fails on it).
- **Render-on-demand with two cameras**: after a state change while idle, the presented sprite could show a stale frame. Pinned in Task 5 (native reduced-motion screenshot after a scripted select shows the lifted unit).

---

### Task 1: Model loading is visible and switchable

**Files:**
- Modify: `crates/game/src/models.rs:404-470` (`setup_models`, `load_gltf_models`)
- Modify: `crates/game/src/camera.rs:48-60` (`setup_camera` zoom and target)
- Modify: `crates/game/src/main.rs:1-7` (env var doc comment)

**Interfaces:**
- Consumes: `GLB_MODELS: &[&str]` (build.rs), `NAMES: [&str; 25]`, `MatKey::from_spec_name(&str) -> Option<MatKey>`.
- Produces: log lines `models: {loaded} glb loaded, {placeholders} placeholders` (once, when nothing is pending) and `unknown material {name} in models/{model}.glb` (warn); env `ANTIYOY_PLACEHOLDERS=1` (native) and query `?placeholders` (web) force placeholders; env `ANTIYOY_ZOOM=<f32>` (native) sets the starting zoom; env `ANTIYOY_LOOK=i1,i2` (native) centres the camera on that hex instead of the capital. Task 7's check parses the first two lines.

- [ ] **Step 1: Add the placeholder switch and the summary log**

In `setup_models`, leave `pending` empty when `placeholders_forced()` is true, where `fn placeholders_forced() -> bool` reads `ANTIYOY_PLACEHOLDERS` natively (`!= "0"`) and `location.search.contains("placeholders")` on wasm (same pattern as `Platform::detect`). Add `loaded: usize` to `ModelLibrary`, increment it per swapped model, and when `pending` becomes empty (including the forced case, on the first `load_gltf_models` run) log `info!("models: {} glb loaded, {} placeholders", lib.loaded, NAMES.len() - lib.loaded)` exactly once (a `summarised: bool` field).

- [ ] **Step 2: Warn on unknown glTF material names**

In the `prim.material` lookup, when `MatKey::from_spec_name(n)` returns `None` for a found name, `warn!("unknown material {n} in models/{name}.glb")` before falling back to `GlassBody`.

- [ ] **Step 3: Zoom and look knobs**

In `setup_camera`, `let zoom = knob("ANTIYOY_ZOOM", default_zoom(window.width(), window.height())).clamp(ZOOM_MIN, ZOOM_MAX);` and, when `ANTIYOY_LOOK=i1,i2` parses (same parsing as `ANTIYOY_SELECT` in `main.rs`), use `Coord::new(i1, i2).world_position()` as `rig.target` instead of `home`. Document `ANTIYOY_PLACEHOLDERS`, `ANTIYOY_ZOOM` and `ANTIYOY_LOOK` in the `main.rs` doc comment.

- [ ] **Step 4: Build and verify natively**

Run: `cargo clippy -p antiyoy-game --all-targets 2>&1 | tail -3` → no warnings.
Run: `ANTIYOY_SIZE=1440x900 ANTIYOY_SCREENSHOT=pwa/dist-shots/m3/models-desktop.png cargo run --release -p antiyoy-game 2>&1 | grep -E "models:|unknown material|loaded models"` → 25 `loaded models/…` lines, then `models: 25 glb loaded, 0 placeholders`, no `unknown material`.
Run the same with `ANTIYOY_PLACEHOLDERS=1` → `models: 0 glb loaded, 25 placeholders`, output `pwa/dist-shots/m3/placeholders-desktop.png`.
Repeat both at `ANTIYOY_SIZE=390x844 ANTIYOY_PHONE=1` → `models-phone.png`, `placeholders-phone.png`.

- [ ] **Step 5: Compare and record**

Open the two desktop images side by side. For each of the 25 names in `models::NAMES`, note in `pwa/dist-shots/m3/NOTES.md`: matches placeholder footprint and height (yes/no), material keys read right (tile tops dark, edges glowing in the faction colour, growth quartz, graves grey), and any pivot offset. Also take close-ups for Cam's floating-parts question: `ANTIYOY_ZOOM=1.6 ANTIYOY_SIZE=800x600 ANTIYOY_SCREENSHOT=pwa/dist-shots/m3/closeup-{models,placeholders}.png` (with and without `ANTIYOY_PLACEHOLDERS=1`), using `ANTIYOY_LOOK=i1,i2` to centre on a town, a spearman and a knight in turn (find their coordinates with a one-off `eprintln!` over `state.field` or from `crates/levels/data/level-1.json`); if the level has no spearman or knight at start, note that and show the peasant and baron instead.

- [ ] **Step 6: Commit**

```bash
git add crates/game/src/models.rs crates/game/src/camera.rs crates/game/src/main.rs
git commit -m "game: model load summary, unknown-material warning, placeholder and zoom switches"
```

### Task 2: Fix model discrepancies at the source (conditional)

**Files:**
- Modify: `assets/blender/build_assets.py` (only the geometry that Task 1 found wrong)
- Regenerate: `assets/models/*.glb`, `assets/blender/antiyoy_assets.blend`

**Interfaces:**
- Consumes: Task 1's `NOTES.md`.
- Produces: models that match the placeholders' footprint, height and material keys. If Task 1 found nothing wrong, write "no discrepancies" in `NOTES.md` and skip to Task 3.

- [ ] **Step 1: Fix each discrepancy in `build_assets.py`**

Numbers come from `docs/asset-spec.md` §Assets; the Rust placeholders in `crates/game/src/models.rs:88-350` are the reference for pivot and orientation (+Y north in Blender, exported Y-up). Material names must be the spec keys (`MatKey::spec_name`).

- [ ] **Step 2: Re-export**

Run: `/Applications/Blender.app/Contents/MacOS/Blender -b --python-expr "exec(open('assets/blender/build_assets.py').read()); import json; print(json.dumps(run(), indent=1))" 2>&1 | tail -40`
Expected: a report with 25 entries, each listing its `mats` as spec names and `min`/`max` bounds matching the spec's dimensions for that asset.

- [ ] **Step 3: Verify in the game**

Re-run Task 1 Step 4's model screenshots and confirm the fixed items in `NOTES.md`.

- [ ] **Step 4: Commit**

```bash
git add assets/blender/build_assets.py assets/blender/antiyoy_assets.blend assets/models/
git commit -m "assets: fix <names> to match spec dimensions and pivots"
```

### Task 3: Graves become trees only at their owner's turn start (R12 → Java)

**Files:**
- Modify: `specs/trees.allium:65-74`, `specs/turns.allium:44-45`
- Modify: `crates/core/src/trees.rs:64-83` (`graves_to_trees`), `crates/core/src/turns.rs:39-40`
- Modify: `crates/core/tests/rules.rs:770-787`
- Modify: `docs/decisions.md` (R12)

**Interfaces:**
- Produces: `pub fn graves_to_trees(state: &mut State, fraction: u8) -> Vec<Event>` converting only graves on hexes with `hex.fraction == fraction`.

- [ ] **Step 1: Replace the test**

Replace `graves_become_trees_at_turn_start` in `crates/core/tests/rules.rs` with:

```rust
#[test]
fn graves_become_trees_at_their_owners_turn_start() {
    // GravesToTrees (Java transformGraves): only the current fraction's graves.
    let mut s = Board::new(7, 7)
        .own(0, &[(3, 3), (3, 4), (3, 2)])
        .obj((3, 3), Object::Town)
        .obj((3, 2), Object::Grave)
        .own(1, &[(0, 0), (0, 1)])
        .obj((0, 1), Object::Town)
        .obj((0, 0), Object::Grave)
        .state();
    let ev = turn_start(&mut s, 0);
    assert!(ev.contains(&Event::GraveBecameTree { at: c(3, 2), object: Object::Pine }));
    assert_eq!(s.field.hex(c(0, 0)).object, Object::Grave, "rival grave untouched");
    let ev = turn_start(&mut s, 1);
    // (0, 0) is on the map edge: off-map counts as water (R1) → palm.
    assert!(ev.contains(&Event::GraveBecameTree { at: c(0, 0), object: Object::Palm }));
}
```

- [ ] **Step 2: Run it to see it fail**

Run: `cargo test -p antiyoy-core --test rules graves_become_trees -- --nocapture`
Expected: FAIL on `rival grave untouched` (the grave at (0, 0) already became a palm).

- [ ] **Step 3: Implement**

Change the signature to `graves_to_trees(state: &mut State, fraction: u8)` and add `&& h.fraction == fraction` to the filter; update the doc comment to cite Java `FieldManager.transformGraves`. Call it as `trees::graves_to_trees(state, fraction)` in `turn_start`.

- [ ] **Step 4: Run the core and simulation tests**

Run: `cargo test -p antiyoy-core` → all pass, under 1 s.
Run: `cargo test -p antiyoy-ai --release --test simulation` → pass.

- [ ] **Step 5: Amend the specs and the decision**

`specs/trees.allium`: comment → `-- Graves on the current fraction's hexes become trees at its turn start.`; `when: GraveTransformPhase(fraction)`; `for hex in grid/Hexes where hex.object_inside = grave and hex.fraction = fraction:`. `specs/turns.allium` Phase 3: `ensures: GraveTransformPhase(fraction)`. `docs/decisions.md` R12: title `Graves turn into trees at their owner's turn start (Java over spec; decided by Cam 2026-10-31)`; body: the previous spec reading made graves vanish within one round and sped tree growth for everyone; graves on an eliminated fraction's hexes stay graves (Java does the same). Remove the ⚠ marker.

- [ ] **Step 6: Commit**

```bash
git add specs/trees.allium specs/turns.allium crates/core/src/trees.rs crates/core/src/turns.rs crates/core/tests/rules.rs docs/decisions.md
git commit -m "core: graves become trees only at their owner's turn start (R12, Java behaviour)"
```

### Task 4: Tile tint wording (V2)

**Files:**
- Modify: `docs/asset-spec.md:44,55`, `docs/decisions.md` (V2)

- [ ] **Step 1: Amend**

Line 44 `M_TileTop`: replace `emission faction × 0.13 (neutral: none)` with `tint = faction colour at 13% opacity over #11161F, rendered as emission = linear(mix_sRGB(#11161F, faction, 0.13)) − linear(#11161F) (neutral: none; see decisions V2)`. Line 55: `owned tint 0.13` → `owned tint 13%`, `selected tint 0.40` → `selected tint 40%`, `placeable tint 0.26` → `placeable tint 26%`. In `docs/decisions.md` V2, change the title's `⚠ interpretation` to `(spec wording amended 2026-10-31, decided by Cam)`.

- [ ] **Step 2: Commit**

```bash
git add docs/asset-spec.md docs/decisions.md
git commit -m "docs: tile tint is a 13% overlay; V2 settled"
```

### Task 5: Pixel-ratio cap through an offscreen render target (V7)

**Files:**
- Create: `crates/game/src/present.rs`
- Modify: `crates/game/src/camera.rs:48-131` (`setup_camera`), `crates/game/src/platform.rs` (`ANTIYOY_DPR`, `target_scale`), `crates/game/src/main.rs` (module, systems, window override), `crates/game/src/board.rs:632-648` (`log_window`)
- Modify: `docs/decisions.md` (V7), `CLAUDE.md` (env vars)

**Interfaces:**
- Consumes: `CameraRig`, `Platform`, `MAX_DPR`.
- Produces:
  - `platform::target_scale(window_scale_factor: f32) -> f32` = `window_scale_factor.min(MAX_DPR)`.
  - `present::BoardTarget { pub image: Handle<Image>, pub physical: UVec2, pub scale: f32 }` resource.
  - `present::setup_present(...)` (Startup, before `setup_camera`) creates the image and spawns `Camera2d` (order 1, `RenderLayers::layer(1)`, clear `VOID`, `Tonemapping::None`, `Msaa::Off`) with a `Sprite { image, custom_size: Some(window logical size) }` on layer 1.
  - `present::resize_target(...)` (Update, before `handle_input`) on `Changed<Window>`: recomputes `physical = (logical × scale).round()`, replaces the image (`images.add(new)`), updates the 3D camera's `RenderTarget::Image(ImageRenderTarget { handle, scale_factor: scale })` and the sprite's `image` and `custom_size`.
  - The 3D camera keeps `Projection`, `Bloom`, `Tonemapping::None`, `Msaa` as today and gets `RenderTarget::Image(ImageRenderTarget { handle: target.image.clone(), scale_factor: target.scale })`, `order: 0`.
  - Log line from `log_window`: `target: {pw}x{ph} px, scale {s}, logical {lw}x{lh}` where `lw, lh = pw/s, ph/s`; logical must equal the window's logical size.
  - Env `ANTIYOY_DPR=<f32>` (native): sets `Platform.dpr` and `Window::resolution.set_scale_factor_override(Some(dpr))`.

- [ ] **Step 1: Write the pure-function tests**

In `platform.rs` `#[cfg(test)]`: `target_scale(1.0) == 1.0`, `target_scale(2.0) == 2.0`, `target_scale(3.0) == 2.0`. In `present.rs` `#[cfg(test)]`: `fn physical_size(logical: Vec2, scale: f32) -> UVec2` gives `(780, 1688)` for `(390, 844)` at scale 2 and `(1440, 900)` for `(1440, 900)` at scale 1, and never `0` (minimum 1×1).

- [ ] **Step 2: Run them to see them fail**

Run: `cargo test -p antiyoy-game target_scale physical_size` → FAIL (functions missing).

- [ ] **Step 3: Implement `target_scale`, `physical_size`, `BoardTarget`, `setup_present`, `resize_target`**

Enable the `bevy_sprite` and `bevy_sprite_render` features of `bevy` in `crates/game/Cargo.toml` (the `Sprite` presenter needs them; both are in the pinned 0.20.1 feature list). Image: `Image::new_target_texture(w, h, TextureFormat::Rgba8Unorm, Some(TextureFormat::Rgba8UnormSrgb))` as in `bevy-0.20.1/examples/3d/render_to_texture.rs`. If the WebGL2 bundle rejects the sRGB view format in Task 8, use `TextureFormat::Rgba8UnormSrgb` with `None` and re-run Step 6. The `Hdr` component is added by `Bloom`'s `#[require(Hdr)]`; do not add tonemapping to the 2D camera beyond `Tonemapping::None`. Register `setup_present` before `setup_camera` in `Startup` (`.chain()`), `resize_target` first in the `Update` chain. `ANTIYOY_DPR` natively: `WindowResolution::with_scale_factor_override(dpr)`. In `main`, when `ANTIYOY_DPR` is set natively, call `resolution.set_scale_factor_override(Some(dpr))` on the `WindowResolution` before the window is created.

- [ ] **Step 4: Unit tests pass, clippy clean**

Run: `cargo test -p antiyoy-game` → PASS. Run: `cargo clippy -p antiyoy-game --all-targets` → clean.

- [ ] **Step 5: Native verification at DPR 1 and 3**

Run: `ANTIYOY_SIZE=200x400 ANTIYOY_PHONE=1 ANTIYOY_DPR=1 ANTIYOY_SCREENSHOT=pwa/dist-shots/m3/dpr1.png cargo run --release -p antiyoy-game 2>&1 | grep -E "window:|target:"`
Expected: `target: 200x400 px, scale 1, logical 200x400`.
Run the same with `ANTIYOY_DPR=3` → `dpr3.png`; expected `window: physical 600x1200 … scale factor 3` and `target: 400x800 px, scale 2, logical 200x400`. `dpr3.png` is 600×1200 and, scaled to 200×400, frames the same tiles as `dpr1.png` (same hexes at the edges).

- [ ] **Step 6: Colours unchanged**

Add a tiny dev tool `crates/game/examples/sample.rs` that prints the sRGB hex of the pixel at `(x, y)` of a PNG: `cargo run --release -p antiyoy-game --example sample -- pwa/dist-shots/m3/models-desktop.png 10 10`. It decodes with the `png` crate, which is already in `Cargo.lock` at 0.18.1 through Bevy: add `png = "0.18"` under `[dev-dependencies]` in `crates/game/Cargo.toml` (no new code enters the tree; this is not a new dependency in the spec's sense). Sample a void pixel (top-left corner) and a neutral tile top (pick coordinates from the image) on a desktop screenshot taken before this task (`models-desktop.png` from Task 1) and after (`rtt-desktop.png`): void `#07090D` exactly, tile top within ±2 per channel of the pre-task value.

- [ ] **Step 7: Stale-frame check**

Run: `ANTIYOY_REDUCED_MOTION=1 ANTIYOY_SELECT=<i1>,<i2 of a human unit> ANTIYOY_SIZE=1440x900 ANTIYOY_SCREENSHOT=pwa/dist-shots/m3/rtt-selected.png cargo run --release -p antiyoy-game` → the screenshot shows the selected unit lifted with the white rim (compare with `models-desktop.png`).

- [ ] **Step 8: Decision and docs**

`docs/decisions.md` V7: retitle `DPR cap through an offscreen target (applied 2026-10-31)`, describe the mechanism and the measured `target:` lines from Step 5, note that Bevy UI (M4) renders to the window through the 2D camera. `CLAUDE.md` native env vars: add `ANTIYOY_DPR`, `ANTIYOY_ZOOM`, `ANTIYOY_PLACEHOLDERS`.

- [ ] **Step 9: Commit**

```bash
git add crates/game/src/present.rs crates/game/src/camera.rs crates/game/src/platform.rs crates/game/src/main.rs crates/game/src/board.rs crates/game/examples/sample.rs docs/decisions.md CLAUDE.md
git commit -m "game: cap device pixel ratio at 2 via an offscreen render target (V7)"
```

### Task 6: Floor grid

**Files:**
- Create: `crates/game/src/floor.rs`, `crates/game/src/floor_grid.wgsl`
- Modify: `crates/game/src/main.rs` (plugin, systems), `crates/game/src/palette.rs` (constants)
- Modify: `docs/decisions.md` (new V8)

**Interfaces:**
- Consumes: `CameraRig` (target), `palette::fraction_color(0)`, `models::TILE_THICK`, `BoardTarget` is not needed (the quad is on layer 0, rendered by the 3D camera).
- Produces:
  - `FloorGridMaterial` (`#[derive(Asset, TypePath, AsBindGroup, Clone)]`, one `#[uniform(0)] params: FloorParams` where `FloorParams { color: Vec4, horizon: f32, line_width: f32, _pad: Vec2 }` is `ShaderType`), `impl Material for FloorGridMaterial { fragment_shader → "embedded://antiyoy_game/floor_grid.wgsl", alpha_mode → AlphaMode::Blend }`, registered with `MaterialPlugin::<FloorGridMaterial>::default()` and `embedded_asset!(app, "floor_grid.wgsl")`.
  - `palette::FLOOR_ALPHA: f32 = 0.12`, `palette::FLOOR_HORIZON: f32 = 0.45`, `palette::FLOOR_LINE: f32 = 0.03` (world units).
  - `floor::spawn_floor` (Startup after `setup_camera`): a `Plane3d` quad 400×400 units at `y = -TILE_THICK - 0.01`, `FloorGrid` marker, layer 0.
  - `floor::follow_camera` (Update, after `apply_rig`): sets the quad's x/z to `rig.target` when the rig changed.
  - Shader: hex lattice with circumradius 1 (world x = 1.5·q, north = −z = √3·(r + q/2)); line mask = `1 − smoothstep(line_width/2 − fw, line_width/2 + fw, distance to nearest cell edge)` with `fw = fwidth(d)`; fade `v = coords_to_viewport_uv(frag.position.xy, view.viewport).y`; `alpha = color.a × clamp((v − horizon) / (1 − horizon), 0, 1) × mask`; output `vec4(color.rgb, alpha)`; imports `bevy_pbr::{mesh_view_bindings::view, forward_io::VertexOutput, utils::coords_to_viewport_uv}` (verify the import paths against `bevy_pbr-0.20.1/src/render/utils.wesl` and the `shader_material_screenspace_texture` example before writing the shader). Colour is below 1.0 so the bloom threshold (1.3) never catches it.

- [ ] **Step 1: Pure test**

In `floor.rs` `#[cfg(test)]`: `fn fade(v: f32) -> f32` (the same curve the shader uses, kept in Rust for the test and for `docs/decisions.md`): `fade(0.0) == 0.0`, `fade(0.45) == 0.0`, `fade(0.725)` within `0.01` of `0.5`, `fade(1.0) == 1.0`.

- [ ] **Step 2: Run to fail, implement, run to pass**

Run: `cargo test -p antiyoy-game fade` → FAIL, then PASS after implementing `floor.rs` and the shader.

- [ ] **Step 3: Native check**

Run: `ANTIYOY_SIZE=1440x900 ANTIYOY_SCREENSHOT=pwa/dist-shots/m3/floor-desktop.png cargo run --release -p antiyoy-game` and sample with Task 5's `sample` example: a pixel on a grid line near the bottom edge in the void is brighter than `#07090D` on every channel and no channel exceeds `void + 0.12 × (#8FF3FF − void)` + 4; a void pixel at 40% of the height from the top is exactly `#07090D`. Tiles sit over the grid (sample a tile top: unchanged).
Repeat at `ANTIYOY_SIZE=390x844 ANTIYOY_PHONE=1` → `floor-phone.png`.

- [ ] **Step 4: Decision**

`docs/decisions.md` V8 `Floor grid`: hex lattice at board pitch, line 0.03 units, plane just under the tile bases, player slot colour at 12% alpha at the bottom edge fading linearly to 0 at 45% of the frame from the top (the spec's "6–12% fading to 0 at a horizon line at 45%"), unlit and below the bloom threshold, follows the camera target. The lattice lines also show in the 0.06-unit gaps between tiles at 12% alpha; say so, and let Cam judge from `floor-desktop.png` whether to keep that or mask the grid under the board. Raise with Cam if the canvas shows a square grid instead.

- [ ] **Step 5: Commit**

```bash
git add crates/game/src/floor.rs crates/game/src/floor_grid.wgsl crates/game/src/main.rs crates/game/src/palette.rs docs/decisions.md
git commit -m "game: floor grid under the board (asset-spec camera section, V8)"
```

### Task 7: Measurement tooling and the extended headless check

**Files:**
- Create: `pwa/serve.py`, `pwa/sizes.sh`
- Modify: `pwa/serve.sh` (exec `serve.py`), `pwa/check.mjs`, `crates/game/src/board.rs` (first-frame log), `CLAUDE.md` (commands)

**Interfaces:**
- Consumes: log lines from Tasks 1 and 5 (`models: …`, `target: …`), `loaded models/…`, `unknown material …`.
- Produces:
  - `pwa/serve.py`: `http.server` handler on `127.0.0.1:${PORT:-8080}` serving `pwa/dist/`; when the request's `Accept-Encoding` contains `br` and `<path>.br` exists it serves that with `Content-Encoding: br` and the original type; `.wasm` → `application/wasm`, `.webmanifest` → `application/manifest+json`, `.glb` → `model/gltf-binary`; `pkg/` paths get `Cache-Control: public, max-age=31536000, immutable`, everything else `no-cache`.
  - `pwa/sizes.sh`: prints, per bundle, wasm raw and `.br` bytes, JS glue bytes, and the total first-load bytes = shell (`index.html`, `loader.js`, `build.js`, `sw.js`, `manifest.webmanifest`) + that bundle's `antiyoy.js` + `antiyoy_bg.wasm.br` + all `pkg/<build>/assets/models/*.glb`, in bytes and MB.
  - `pwa/check.mjs` additions, all optional via env: `THROTTLE=fast4g` applies CDP `Network.emulateNetworkConditions { offline: false, latency: 20, downloadThroughput: 4_000_000/8, uploadThroughput: 3_000_000/8 }` before `goto`; always records `firstFrameMs` (receipt time of the console line `first frame` minus `t0`), `transferBytes` (sum of CDP `Network.loadingFinished.encodedDataLength`), `models` (the `models: …` line), `target` (the last `target: …` line), and after the screenshot rotates the viewport (`setViewportSize` swapping width/height), waits 1 s and records `targetAfterRotate`; `DPR=3` launches Chrome with `--force-device-scale-factor=3` and adds a `phone-dpr3` viewport (390×844, `deviceScaleFactor` unset). Failure conditions reported as `errors`: any `unknown material`, `models:` not `25 glb loaded`, `target` logical ≠ viewport, or console errors.
  - `board.rs`: `pub fn log_first_frame(mut n: Local<u32>)` logs `info!("first frame")` on its second run (the first presented frame), registered in `Update`.

- [ ] **Step 1: Server**

Write `pwa/serve.py`; change `pwa/serve.sh` to `exec python3 "$(dirname "$0")/serve.py"`. Verify: `pwa/serve.sh & curl -sI -H 'Accept-Encoding: br' http://127.0.0.1:8080/pkg/<build>/webgpu/antiyoy_bg.wasm | grep -iE 'content-(type|encoding)|cache-control'` → `application/wasm`, `br`, `immutable`.

- [ ] **Step 2: Sizes**

Write `pwa/sizes.sh`; run after a build: `pwa/sizes.sh` → a table with both bundles.

- [ ] **Step 3: First-frame log and the check**

Add `log_first_frame`; extend `check.mjs` as specified; `node --check pwa/check.mjs`.

- [ ] **Step 4: Docs**

`CLAUDE.md` Commands: `pwa/sizes.sh` and the `check.mjs` env options (`THROTTLE=fast4g`, `DPR=3`, `BACKENDS`, `WAIT_MS`).

- [ ] **Step 5: Commit**

```bash
git add pwa/serve.py pwa/serve.sh pwa/sizes.sh pwa/check.mjs crates/game/src/board.rs CLAUDE.md
git commit -m "pwa: brotli-aware server, size report, first-frame timing, extended headless check"
```

### Task 8: Rebuild, check both backends, record the numbers, close M3

**Files:**
- Modify: `docs/roadmap.md` (M3 row, budget table), `docs/decisions.md` (if the check changes anything)

- [ ] **Step 1: Build both bundles**

Run: `pwa/build.sh 2>&1 | tail -8` → both bundles built with their size lines; `pwa/sizes.sh`.

- [ ] **Step 2: Headless check, both backends, both viewports**

Run: `pwa/serve.sh & PLAYWRIGHT_DIR=/Users/cam/Sasky/astro node pwa/check.mjs pwa/dist-shots/m3/web`
Expected per entry: `started: true`, `errors: []`, `models: "25 glb loaded, 0 placeholders"`, `target` logical equal to the viewport and physical equal to viewport × 1, `targetAfterRotate` with swapped dimensions, screenshots showing models and the floor grid on both backends.

- [ ] **Step 3: Pixel-ratio 3 on the web**

Run: `DPR=3 BACKENDS=webgpu PLAYWRIGHT_DIR=/Users/cam/Sasky/astro node pwa/check.mjs pwa/dist-shots/m3/web-dpr3`
Expected for `phone-dpr3`: `target: 780x1688 px, scale 2, logical 390x844` and `canvas` physical `1170x2532`. If `--force-device-scale-factor` does not take effect in headless Chrome (the `window:` log shows scale factor 1), record that in `docs/decisions.md` V7 and give the DevTools steps: open `http://127.0.0.1:8080/`, device mode, custom device 390×844 with DPR 3, reload, read the `target:` line in the console.

- [ ] **Step 4: Throttled first load**

Run: `THROTTLE=fast4g BACKENDS=webgpu PLAYWRIGHT_DIR=/Users/cam/Sasky/astro node pwa/check.mjs pwa/dist-shots/m3/web-throttled` → `firstFrameMs` and `transferBytes` for desktop and phone (phone is the number that matters).

- [ ] **Step 5: Record and propose**

Fill the budget table in `docs/roadmap.md` (wasm raw/brotli per bundle, first-load bytes, time to first frame on phone at Fast 4G) and set the M3 row to `done` with the commit hash of the final commit. Add a `Proposed budget` line: first-load bytes ≤ 1.25 × measured, time to first frame ≤ 1.25 × measured, for Cam to confirm (spec M3). List the screenshot paths under `pwa/dist-shots/m3/` for Cam in the milestone report, including the close-ups for the floating-parts question.

- [ ] **Step 6: Final gates and commit**

Run: `cargo test` → pass; `cargo clippy --workspace --all-targets` → clean; `cargo fmt --all -- --check` → clean.

```bash
git add docs/roadmap.md docs/decisions.md
git commit -m "M3: real models on the web, DPR cap, floor grid, size and load numbers"
```
