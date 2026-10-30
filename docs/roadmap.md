# Roadmap

Living tracker for the Rust/Bevy rebuild. The design behind it is
`docs/superpowers/specs/2026-10-30-mvp-roadmap-design.md`; each milestone gets a plan
in `docs/superpowers/plans/` when it starts. Update this file at the end of every
milestone.

## Milestones

| # | Milestone | Status | Commit |
|---|---|---|---|
| M0 | Workspace, PWA pipeline, docs | done | `8d423e6` |
| M1 | Core rules engine, levels, random AI, simulation | done | `bc1c2c6` |
| M2 | Level 1 on the web: board, Light Tents, unit states, PWA | done | `471e6e4` |
| — | TypeScript port removed; specs moved to `specs/` | done | `de2f573` |
| — | Blender assets: all 25 models | done | `d364117` |
| M3 | Real models, DPR cap, floor grid, size and load numbers | done | `75288e5` |
| M4 | Playable loop: buy-as-attack rule, Bevy UI HUD, recruit and build, autosave | not started | |
| M5 | Heuristic AI (Java Generic chain: Easy, Normal, Hard, Expert, Balancer) | not started | |
| M6 | Campaign: level converter, menus, progress | not started | |
| M7 | Polish and performance | not started | |
| M8 | Ship on sasky.nz (Astro/Netlify) under /antiyoy/ | not started | |

## Plans

| Milestone | Plan |
|---|---|
| M3 | `docs/superpowers/plans/2026-10-31-m3-models-dpr-floor-grid.md` |
| M4 | `docs/superpowers/plans/2026-10-31-m4-playable-loop.md` |
| M5 | `docs/superpowers/plans/2026-10-31-m5-heuristic-ai.md` |
| M6 | `docs/superpowers/plans/2026-10-31-m6-campaign.md` |
| M7 | written after M3's budget and M4's HUD report exist |
| M8 | `docs/superpowers/plans/2026-10-31-m8-ship.md` |

## Budget (set in M3)

| Measure | Value | Budget |
|---|---|---|
| wasm raw / brotli, WebGPU bundle | 15,431,035 / 3,354,825 B (14.72 / 3.20 MB) | in first-load |
| wasm raw / brotli, WebGL2 bundle | 17,013,622 / 3,824,742 B (16.23 / 3.65 MB) | in first-load |
| first-load bytes | WebGPU 3,744,844 B (3.57 MB), WebGL2 4,208,757 B (4.01 MB) | proposed ≤ 4.46 MB / ≤ 5.02 MB |
| time to first frame, phone emulation, Fast 4G | WebGPU 7.35 s, WebGL2 8.26 s² (headless Chrome¹) | proposed ≤ 9.2 s / ≤ 10.3 s |
| AI turn, level 1, release native | — | < 100 ms |

Measured 2026-10-31 on build `20261030215614-c60962b` with `pwa/sizes.sh` and `pwa/check.mjs`
(`THROTTLE=fast4g`, service workers blocked, so a true first load). "Raw" is the shipped wasm after
wasm-opt; MB = MiB. First-load = shell + JS glue + wasm.br + 25 .glb (272,356 B); the measured WebGPU
transfer was 3,749,847 B. ¹ Headless Chrome on the Mac may use a software GPU path, so the frame time
is indicative; at Fast 4G it is dominated by the 3.35 MB wasm download (≈ 6.7 s). ² WebGL2: a single run
(WebGPU: two runs, 7,345 and 7,328 ms). The numbers come from build `20261030215614-c60962b` (the build id in `pwa/dist/build.js` at measurement), re-measured after the fix round with < 0.04 % size change.

**Proposed budget** (for Cam to confirm): first-load bytes ≤ 1.25 × measured (WebGPU 4,681,055 B,
WebGL2 5,260,946 B); time to first frame ≤ 1.25 × measured (WebGPU 9.2 s, WebGL2 10.3 s).

## Open decisions

- Size and load budget: confirm the proposed budget above (1.25 × the M3 measurement).
- Floor grid (V8): keep the lines in the gaps between tiles, or mask the grid under the board (`pwa/dist-shots/m3/floor-desktop.png`).
- Floating beacon / tip / crown on the models (MVP-8): judge from `pwa/dist-shots/m3/closeup-{tower,fortress,town,spearman,knight,baron}-models.png`.
- Models still not visually verified (no frame shows them): tent_offline, tent_offline_fort, tent_crystal, tent_crystal_fort, fx_attack_hex.
- Neutral tile top samples #13171F against V1's #10161F (red +3, outside ±2), pre-existing before M3 (Task 1 shots too): rule on it.
- HUD pivot (Bevy UI → HTML overlay): decide after the M4 report.

## After the MVP

Sound; random maps (port `MapGeneratorGeneric`); the tutorial level; iPhone / Safari
pass; native builds via Tauri 2 or Bevy native; level editor; model-thumbnail icons on
the recruit cards; remote saves and accounts; multiplayer; a standalone domain.
