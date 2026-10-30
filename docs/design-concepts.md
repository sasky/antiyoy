# Antiyoy remake — visual design concepts

_Started 2026-10-30. Rust rewrite planned; visual direction explored first. **Build numbers now live in `docs/asset-spec.md` — that doc wins over anything below.**_

## Context
- Repo: github.com/sasky/antiyoy — `android/` (original Java/libGDX Antiyoy + assets), `web/` (TypeScript/Bun port: Allium specs in `web/specs/`, domain modules for hex/province/combat/economy/level-loader, 111 tests). See `TODO.md` there.
- New plan: rebuild in Rust with Bevy → WASM (see `docs/tech-stack.md`). Specs in `web/specs/*.allium` are the rules source of truth to port from.
- Theme brief: Tron-like retro-futurism (original designs in that genre; no Tron-specific marks such as light cycles or discs).
- Asset pipeline: vector-style 3D graphics; assets built in Blender via the Blender MCP, then the game built in Claude Code.

## Decisions
- **Direction: B · Prism** (2.5D dark-glass hex prisms, edge-lit tops). Tiles approved as-is.
- **Tower / fortress: T2 Light Tent.** Tent rotated so each of its 6 faces sits over exactly one adjacent hex. A face goes offline when anyone other than the owner holds that hex (dashed grey outline; base segment dashed in that hex's colour); no face over water.
- **Occlusion: "As is"** — pieces stay solid, height = strength.
- **Tent poke-through accepted** (taller units pass through the faces).
- Asset-sheet changes: baron/knight raised so height always tracks strength; growth colour lime → quartz #E8F0FF; 10-slot faction palette.
- **Mobile**: portrait play with icon-only build tray + RECRUIT/BUILD bottom sheet; landscape corner layout (sheets 09–12).
- **Ready-unit state: ring pulse** (locked 2026-10-30; hop alternative rejected). Spent units dim; rival units never pulse.
- **Engine: Bevy 0.20** (locked 2026-10-30).

## Canvases
- Concepts — "Antiyoy Grid — Concepts": https://claude.ai/artifact/Uk3YdfK8TaLXWzxRdVwxyp (directions A/B/C, tower studies T1–T5, occlusion study, Light Tent in play).
- **Build reference — "Antiyoy Grid — Asset Sheets": https://claude.ai/artifact/74tmbyigbvRe8ZGpQPzxfs** — 01 Build spec · 02 Palette & materials · 03 Tiles & states · 04 Units · 05 Structures & growth · 06 Light Tent · 07 HUD & icons · 08 Target frame · 09 Phone play · 10 Phone recruit sheet · 11 Phone landscape · 12 Touch & layout · 13 Unit states.

## Game facts used (from web/src/domain/types.ts)
Units: Peasant/Spearman/Baron/Knight cost 10/20/30/40, upkeep 2/6/18/36. Tower 15 (def 2, upkeep 1), Strong tower 35 (def 3, upkeep 6), Town def 1, Farm 12 + 2·existing (+4 income), plant tree 10. Towers defend adjacent own hexes; baron+ beats a tower, only a knight beats a fortress. MOVE_LIMIT 4, MAX_FRACTIONS 11, neutral = fraction 7.

## Next
- Claude Code: start the Bevy build with `docs/kickoff-prompt.md` (M0 setup → M1 core rules + tests → M2 board on the web).
- Blender: connect the Blender MCP in a session on Cam's computer and generate the assets in `asset-spec.md`; drop .glb files into `assets/models/` (the game falls back to procedural placeholders until then).
- Not yet designed: animation beyond unit states, sound, menus / level select / victory screens.
