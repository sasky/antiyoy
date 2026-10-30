# Antiyoy Grid — Asset & Build Spec (v1.2, 2026-10-30)

Source of truth for Blender asset generation (via the Blender MCP) and the Rust/Bevy build in Claude Code.
Visual reference: Claude Design canvas "Antiyoy Grid — Asset Sheets" — https://claude.ai/artifact/74tmbyigbvRe8ZGpQPzxfs
(01 Build spec · 02 Palette & materials · 03 Tiles & states · 04 Units · 05 Structures & growth · 06 Light Tent · 07 HUD & icons · 08 Target frame · 09–11 Phone mockups · 12 Touch & layout · 13 Unit states)

v1.2 changes: READY state locked (ring pulse; hop rejected) · grid orientation resolved against the original game · Bevy axis mapping added.

## Conventions
- 1 Blender unit = hex circumradius. Flat-top hexes.
- Blender axes: Z up, +Y = north, +X = east. Export glTF 2.0 binary (.glb) with +Y up; apply all transforms.
- In Bevy (Y-up) that becomes: east = +X, north = −Z, up = +Y — the same mapping the glTF exporter applies.
- Origin: base centre on the ground plane (z = 0) unless noted. Tile top face sits at z = 0; everything stands on it.
- Material names below are lookup keys for the engine — keep them exact.
- Faction colour is applied at runtime to the tinted materials. One mesh per asset, never one per faction.
- Grid (resolved): level files and the TS port use (index1, index2) = (i1, i2). Treat them as axial r = index1, q = index2, north = +r. World position: x = 1.5·q, y_north = √3·(r + q/2). This matches the original `android/core/src/yio/tro/antiyoy/gameplay/Hex.java` (x ∝ index2·sin60, y ∝ index1 + index2·cos60, libGDX y-up).
  - With that mapping the TS `getAdjacentHexes` list (the former TS port's hex.ts) is, in order: 0 N (i+1, j) · 1 NE (i, j+1) · 2 SE (i−1, j+1) · 3 S (i−1, j) · 4 SW (i, j−1) · 5 NW (i+1, j−1). Its "right, down-right…" comments are wrong for this orientation — ignore them.
  - Tent face i sits over neighbour i in this order.
  - The design mocks use odd-q offset coords (mock-only): even column N (r−1, c) · NE (r−1, c+1) · SE (r, c+1) · S (r+1, c) · SW (r, c−1) · NW (r−1, c−1); odd column N (r−1, c) · NE (r, c+1) · SE (r+1, c+1) · S (r+1, c) · SW (r+1, c−1) · NW (r, c−1).

## Camera & rendering
- Orthographic, pitched 36.9° below horizontal (sin 0.6 / cos 0.8), yaw 0 (looking north).
- On screen: ground depth ×0.6, heights ×0.8. Mock scale 46 px per unit: screen_x = 46·x, screen_y = −46·(0.6·y + 0.8·z).
- Passes: opaque (tiles, units, buildings, growth) → transparent (tent faces, back-to-front, no depth write) → bloom → HUD.
- Lights: dim ambient + one dim key light from the east, so body faces read ≈ #0C1018 (west) / #172030 (east).
- Clear colour #07090D. Floor grid lines in the player colour at 6–12%, fading to 0 at a horizon line at 45%.
- Occlusion: "As is" — pieces are solid; the depth buffer decides. Tall pieces may hide shorter ones behind them.
- Zoom: 0.7×–1.6× of the 46 px/unit board scale (a hex is ≥ 64 px wide at minimum). Defaults: desktop 1.0×, portrait phone 0.85×, landscape phone 0.62×.

## Palette
Factions, in slot order (slots 01–06 stay distinct side by side; 07–10 for big maps):
01 Ice #8FF3FF (player default) · 02 Amber #FFB04A · 03 Magenta #FF5FD2 · 04 Azure #4D8DFF · 05 Green #3DFF8F · 06 Violet #A879FF · 07 Red #FF4D5E · 08 Gold #FFE45C · 09 Teal #2FD6B5 · 10 Coral #FF7A3D
Fraction → slot: fractions 0–6 → slots 01–07; fraction 7 = neutral; fractions 8–10 → slots 08–10.

Board: Neutral #323D50 (fraction 7 in the code) · Growth #E8F0FF · Grave #8A93A3 · Offline outline #6B7686 · Select #FFFFFF
Surfaces: Void #07090D · Panel #0A0D13 · Tile top #11161F · Tile sides #0A0D14 / #0E131C / #080A10 · Body shade #0C1018 · Body lit #172030 · UI line #1C2330 · Text #EEF6FF · Text dim #8693A5 · Label #7D8A9C

## Materials (Principled BSDF starting values)
| Name | Settings | Faction-tinted |
|---|---|---|
| M_GlassBody | Base #121927, roughness 0.4, metallic 0.2 | no |
| M_Edge | Emission = faction × 3.0. 0.02-wide strips on vertical edges and rim bands | yes |
| M_Cap | Emission = faction × 5.0. Unit caps, crystals, beacon lights | yes |
| M_TileTop | Base #11161F, roughness 0.5, tint = faction colour at 13% opacity over #11161F, rendered as emission = linear(mix_sRGB(#11161F, faction, 0.13)) − linear(#11161F) (neutral: none; see decisions V2) | yes |
| M_Underglow | Emission faction × 1.2, alpha 0.6 | yes |
| M_TentFace | Emission faction × 1.0, alpha 0.07 (fortress 0.09), blend, double-sided, no depth write | yes |
| M_Growth | Emission #E8F0FF × 2.5 on edges; facets alpha 0.3 shade / 0.6 lit | no |
| M_Grave | Emission #8A93A3 × 0.8, edges only | no |

## Assets

### tile_hex
Hex prism, flat top, circumradius 0.94 (grid 1.00, gap 0.06), 0.41 thick (z −0.41 → 0). Origin at top-face centre.
Top rim: 0.02 strip, M_Edge × 1.5. Lower front rim: M_Underglow strip. Top: M_TileTop. Sides: M_GlassBody.
States (parameters only): owned tint 13% · neutral no tint, rim #323D50, no glow · rival = owned in rival colour · selected tint 40% + white rim + dashed ring r 0.59 · move range / placeable tint 26% · attack target dashed white hex inset to 75%.

### Units — square prisms rotated 45°, height = strength
| File | Half-diagonal | Body height | Extras | Overall top | Cost / upkeep |
|---|---|---|---|---|---|
| unit_1_peasant | 0.18 | 0.65 | — | 0.65 | 10 / 2 |
| unit_2_spearman | 0.20 | 1.00 | Tip octahedron, half-width 0.10, half-height 0.18, centred 1.22 | 1.40 | 20 / 6 |
| unit_3_baron | 0.22 | 1.75 | Ring torus r 0.38, tube 0.02, at 0.85 | 1.75 | 30 / 18 |
| unit_4_knight | 0.24 | 2.00 | Rings r 0.42 at 0.70 and r 0.32 at 1.35; crown octahedron half-width 0.14, half-height 0.22, centred 2.40 | 2.62 | 40 / 36 |
All: cap = top face (M_Cap); front vertical edge strip (M_Edge); base disc r 0.34 / 0.36 / 0.38 / 0.42, emissive at 22%; body M_GlassBody.

### Unit states (sheet 13) — material parameters, not extra meshes (except the ring)
- READY (can still move this turn) — LOCKED: `fx_ready_ring` — flat ring, r 0.34 → 0.60, alpha 0.8 → 0, 1.6 s loop, M_Edge. M_Cap emission 5.0 ↔ 3.0 on the same sine. All ready units share one global clock. (The hop alternative was rejected.)
- SELECTED: lift 0.10 over 120 ms ease-out; ring and breathing stop; tile switches to its selected state.
- MOVED / spent: M_Cap × 0.25, M_Edge × 0.35, base disc hidden, no ring, no bloom contribution. Resets at the start of the owner's next turn.
- RIVAL / not your turn: full brightness, never pulses.
- Rules: new purchases spawn ready; a merge is ready only if both units were ready; units with no legal move still pulse.
- Reduced motion (OS setting): no pulse; a static ring r 0.50 at 50% alpha marks ready units.
- When no unit is ready, the END TURN button pulses on the same 1.6 s clock.

### Structures
- **bld_town** (capital, def 1): three square prisms at 45°, half-diagonal 0.16 — 1.05 tall at (0, +0.23), 0.70 at (−0.24, −0.10), 0.50 at (+0.24, −0.13). Beacon rod 1.18–1.55, light sphere r 0.06 at 1.61. Ground ring r 0.54 at 55%.
- **bld_farm** (12 + 2 per existing farm, +4/turn): four square panels at 45°, half-diagonal 0.20, 0.06 thick, raised 0.02; centres 0.25 N/E/S/W of the hex centre. Panel top M_Cap at 35%, one M_Edge stripe across each.
- **bld_tower** (15, def 2, upkeep 1): hex footing r 0.39 × 0.16; hex spire r 0.22 up to 2.34; mast up to the tent crystal.
- **bld_fortress** (35, def 3, upkeep 6): hex keep r 0.48 × 1.09; second tier r 0.30 up to 1.79; mast up to the tent crystal.

### Light Tent (tower and fortress)
- Base hexagon in the same orientation as the tiles: apothem 2.17, corner radius 2.51. Each face sits over exactly one neighbour.
- Apex height: tower 4.48, fortress 5.16. Face height at a neighbour's centre: 0.90 / 1.04 (peasants sit inside; taller units pass through — accepted).
- Face i ↔ neighbour i (N, NE, SE, S, SW, NW). States:
  - ACTIVE — neighbour owned by the tower's owner: M_TentFace + ribs.
  - OFFLINE — owned by a rival or neutral: face hidden; dashed #6B7686 outline decal (triangle inset to 80%); base segment dashed in that hex's colour.
  - NONE — water / off-map: no face, no base segment.
  - Recompute whenever ownership changes on a hex next to a tower or fortress.
- Meshes:
  - tent_face (tower) / tent_face_fort — one triangle, pivot at apex, base side 2.51; instanced ×6 at 60° steps. Ribs baked in as M_Edge strips: tower 1 at 50% down from apex; fortress 2 at 50% and 75%.
  - tent_edge — tube r 0.015, unit length, scaled apex → corner. M_Edge.
  - tent_base — tube r 0.012, length 2.51, one per face; dashed variant for OFFLINE.
  - tent_crystal — octahedron at apex (tower half-width 0.15 / half-height 0.35; fortress 0.20 / 0.41) + hex ring r 0.28 (tower) or 0.35 plus dashed 0.48 (fortress). M_Cap.

### Growth & grave (never faction-tinted)
- **nat_pine** (Shard): square pyramids at 45° — 1.20 (half-diagonal 0.12) at centre; 0.75 (0.10) at (−0.26, −0.13); 0.55 (0.09) at (+0.24, −0.20). Spreads inland (2+ tree neighbours, 20%).
- **nat_palm** (Bloom): rod stem r 0.02; three cubes, edge 0.17, centred at height 0.72 (0, 0), 0.47 (−0.22, 0), 0.37 (+0.22, 0); short side stems. Spreads along the coast (30%).
- **nat_grave** (Null): edges-only copy of the peasant body (0.18 × 0.65), dashed, small X on the east face. Becomes a tree next turn.
- Planting a tree costs 10 (palm next to water, else pine).

## HUD
- Glass: fill white 4.5%, border white 12%, backdrop blur 10 (phones: darker fill rgba(10,13,19,0.7–0.94)). Radius: button 16, chip 18, pill 24, picker 14, phone tray 22, bottom sheet 28. Sizes: button 64 (phone 56), chip 48 (phone 44), touch target ≥ 44. Screen margin 32 (phone 16 + safe-area inset). Accent = the player's slot colour.
- Type: Michroma (numbers 24 / phone 18; titles 30; button labels 10–13 with +0.16–0.2em), Saira 600 12–13 caps +0.1–0.24em (labels), Saira 400 13–15 (body).
- Components: funds chip (funds + profit per turn of the selected province), turn chip, menu, build tray (UNIT, TOWER, FORTRESS, FARM, TREE with costs; states: selected = tint 9–12% + border 60%, default = glass, can't afford = 40% opacity, disabled), unit strength picker 1–4 (desktop: above UNIT; phone: RECRUIT/BUILD bottom sheet), undo, END TURN (filled accent, dark text #031317), context hint chip ("Tap a lit hex to move").
- Icons: 24 grid, 1.6 stroke, round joins, currentColor — peasant, spearman, baron, knight, town, tower, fortress, farm, tree, funds, end turn, undo, menu, attack, move.

## Layouts & input (sheet 12)
- Phone portrait (< 600 wide): chips top; board; hint chip; undo + END TURN row; icon-only build tray at the bottom; choices with > 3 options open as a bottom sheet (RECRUIT / BUILD tabs, 2×2 option cards, cancel). Pan the board so the focus hex stays above an open sheet.
- Phone landscape (short side < 500): corner layout, compact; 56 px side margins clear the notch.
- Tablet / desktop (≥ 900 wide): sheet 08 layout with labelled tray, hover tooltips, keyboard shortcuts.
- Input: tap/click select-move-place · drag/right-drag pan · pinch/wheel zoom · double-tap/double-click centre on selection · long-press 400 ms / hover hex info (owner, defence, province funds, tent cover) · keys E end turn, Z undo, 1–4 unit strength, T tower, F farm, Esc cancel. Nothing is hover-only.

## Changes made on the asset sheets (vs. the concept canvas)
- Baron and knight raised so height always tracks strength (the baron used to be shorter than the spearman's tip): baron body 1.75, knight body 2.00 with crown to 2.62; spearman tip to 1.40.
- Growth colour changed from lime to quartz #E8F0FF so the 10 faction slots can include green and gold.

## Not yet specified
- Animation beyond unit states (unit move/merge, tent face on/off, capture, end-turn transition).
- Sound.
- Menus / level select / victory screens.
