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
| M3 | Real models, DPR cap, floor grid, size and load numbers | not started | |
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
| wasm raw / brotli, WebGPU bundle | — | — |
| wasm raw / brotli, WebGL2 bundle | — | — |
| first-load bytes | — | — |
| time to first frame, phone emulation, Fast 4G | — | — |
| AI turn, level 1, release native | — | < 100 ms |

## Open decisions

- V2 tile tint wording in asset-spec (design MVP-8): amend in M3.
- R12 graves → trees: switch to Java behaviour and amend the specs (design MVP-8): M3.
- Floating beacon / tip / crown on the models: judge from M3 screenshots.
- HUD pivot (Bevy UI → HTML overlay): decide after the M4 report.
- Size and load budget: confirm after the M3 measurement.

## After the MVP

Sound; random maps (port `MapGeneratorGeneric`); the tutorial level; iPhone / Safari
pass; native builds via Tauri 2 or Bevy native; level editor; model-thumbnail icons on
the recruit cards; remote saves and accounts; multiplayer; a standalone domain.
