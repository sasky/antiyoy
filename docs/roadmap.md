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
| M4 | Playable loop: buy-as-attack rule, Bevy UI HUD, recruit and build, autosave | in progress | |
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
| M7 | `docs/superpowers/plans/2026-10-31-m7-polish-performance.md` (written before M4's HUD report; its Task 4 and Task 6 carry an HTML-overlay variant in case of a pivot) |
| M8 | `docs/superpowers/plans/2026-10-31-m8-ship.md` |

## Budget (set in M3)

| Measure | Value | Budget |
|---|---|---|
| wasm raw / brotli, WebGPU bundle | 15,431,035 / 3,354,825 B (14.72 / 3.20 MB) | in first-load |
| wasm raw / brotli, WebGL2 bundle | 17,013,622 / 3,824,742 B (16.23 / 3.65 MB) | in first-load |
| first-load bytes | WebGPU 3,744,844 B (3.57 MB), WebGL2 4,208,757 B (4.01 MB) | ≤ 4.46 MB / ≤ 5.02 MB (1.25 ×, confirmed) |
| time to first frame, phone emulation, Fast 4G | WebGPU 7.35 s, WebGL2 8.26 s² (headless Chrome¹) | ≤ 10 s on either backend (confirmed) |
| AI turn, level 1, release native | — | < 100 ms |

Measured 2026-10-31 on build `20261030215614-c60962b` with `pwa/sizes.sh` and `pwa/check.mjs`
(`THROTTLE=fast4g`, service workers blocked, so a true first load). "Raw" is the shipped wasm after
wasm-opt; MB = MiB. First-load = shell + JS glue + wasm.br + 25 .glb (272,356 B); the measured WebGPU
transfer was 3,749,847 B. ¹ Headless Chrome on the Mac may use a software GPU path, so the frame time
is indicative; at Fast 4G it is dominated by the 3.35 MB wasm download (≈ 6.7 s). ² WebGL2: a single run
(WebGPU: two runs, 7,345 and 7,328 ms). The numbers come from build `20261030215614-c60962b` (the build id in `pwa/dist/build.js` at measurement), re-measured after the fix round with < 0.04 % size change.

**Budget** (confirmed by Cam 2026-10-31): first-load bytes ≤ 1.25 × measured (WebGPU 4,681,055 B,
WebGL2 5,260,946 B); time to first frame ≤ 10 s on either backend in phone emulation at Fast 4G, one
ceiling rather than a ratio so a slow baseline cannot bless itself. The wait is download-bound, so the
mitigation is a loader progress bar (M8 plan, Task 1); M7 checks the numbers again after the HUD, AI and
campaign land.

## Open decisions

- HUD pivot (Bevy UI → HTML overlay): decide after the M4 report.

Settled 2026-10-31 by Cam, all as recommended: the budget (above); floor grid lines in the tile gaps stay
(V8); the floating beacon, tip and crown stay as drawn (V10); the neutral tile top's +3 red is inside a new
±4 tolerance (V1). The five models no M3 frame showed (`tent_offline`, `tent_offline_fort`, `tent_crystal`,
`tent_crystal_fort`, `fx_attack_hex`) are verified in play in M4 (plan Task 8 Step 3).

## After the MVP

Sound; random maps (port `MapGeneratorGeneric`); the tutorial level; iPhone / Safari
pass; native builds via Tauri 2 or Bevy native; level editor; model-thumbnail icons on
the recruit cards; remote saves and accounts; multiplayer; a standalone domain.
