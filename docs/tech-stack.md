# Antiyoy remake — tech stack (updated 2026-10-30)

Goal: Rust, rendered on the web, playable on phones and desktop; installable (PWA). App stores optional later.

## Decided
- **Engine: Bevy 0.20, all-Rust → WASM** (option A below). Pin the exact version; upgrade deliberately.
- **Ready-unit state: ring pulse** (see asset-spec.md, Unit states).
- Kickoff prompt for Claude Code: `docs/kickoff-prompt.md`.

## Facts checked (Oct 2026)
- Bevy's latest release is 0.20 (8 Oct 2026); releases land roughly every 4–5 months with breaking changes (0.18 Jan, 0.19 Jun, 0.20 Oct 2026).
- WebGPU: Chrome/Edge desktop + Android 12+; Safari 26+ on macOS, iOS and iPadOS (on by default); Firefox 141+ on Windows, macOS from 145/147; Firefox Android still behind a flag. WebGL2 is universal — keep it as the fallback.
- Tauri 2 (stable since Oct 2024) wraps a web app for iOS/Android/desktop.

## Options considered
**A. All-Rust: Bevy → WASM — chosen**
- + One language end to end; ECS suits a turn-based board; built-in glTF loading, orthographic camera, HDR + bloom, emissive materials, alpha blending — matches the asset spec directly.
- + WebGPU with WebGL2 fallback; same code can later build native iOS/Android/desktop.
- − Large WASM download and slower first load on phones (mitigate: trim Bevy features, wasm-opt, brotli, cache via service worker).
- − Breaking upgrades every release; pin a version.
- − Bevy UI is serviceable but less polished than HTML for text-heavy HUD/menus.

**B. Hybrid: Rust core → WASM + three.js renderer + HTML/CSS HUD** — not chosen.
**C. Rust + wgpu directly** — not chosen (most work).

## Architecture
- Cargo workspace in the sasky/antiyoy repo (branch `rust-bevy`), next to the reference `android/` folder and the `specs/` folder:
  - Package names prefixed `antiyoy-` (`antiyoy-core` etc.) — a package named `core` clashes with Rust's built-in `core` crate.
  - `crates/core` — rules ported from `specs/*.allium` (hex grid, provinces, combat, economy, buildings, trees, turns). No engine or web dependency; deterministic seeded RNG; serde-serialisable game state; command → events API (`apply(state, Command) -> Result<Vec<Event>, RuleError>`); undo via snapshots. Port the TS tests as golden tests.
  - `crates/ai` — heuristic AI over `core`.
  - `crates/levels` — level data (JSON in the format the former TS port defined).
  - `crates/game` — Bevy renderer + input; reads core state, sends commands.
  - `pwa/` — index.html, loader, PWA manifest, service worker (cache-first for .wasm and .glb, versioned). Named `pwa/` rather than `web/` (the folder the former TS port used).
- Assets: Blender → .glb per the asset spec → loaded by name from `assets/models/`; procedural placeholders until the files exist; tinted materials per faction at runtime.
- Saves: browser localStorage for the MVP behind a storage trait (IndexedDB later if saves grow); same serde format for native.
- Mobile performance: render on demand (turn-based; capped redraw only while pulses/animations run), cap device pixel ratio at 2, half-resolution bloom, no MSAA on phones, test on iOS Safari 26 and an older WebGL2-only device.

## Still open (defaults until decided)
1. HUD in Bevy UI vs HTML/CSS overlay — undecided; keep a seam (HUD reads a state snapshot, emits commands). Not built in the first milestones.
2. Distribution — PWA first; stores later via Tauri 2 or Bevy native builds.
3. Multiplayer — none for now; `core` stays deterministic and command-based so hot-seat / async online stay possible.
4. Minimum devices — WebGL2 fallback must work (default); revisit if it costs too much.
