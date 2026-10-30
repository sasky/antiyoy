# Prompt: build the Antiyoy Grid assets in Blender

You're building the 3D assets for Antiyoy Grid, a turn-based hex strategy game in a dark "Prism"
look (Tron-like retro-futurism: dark glass bodies with edge-lit, emissive trims). Work in Blender
through the Blender MCP on Cam's computer. The game is Rust + Bevy and already runs with
procedural placeholder meshes. Your .glb files replace them one-for-one, with no code changes,
as long as you follow the contract below exactly.

## Read first
- `docs/asset-spec.md` in the repo `~/Sasky/antiyoy` (branch `rust-bevy`). It's the source of truth
  for every size, colour, material and state. Its numbers win over this prompt and over anything
  you see in images.
- The visual reference is the Claude Design canvas "Antiyoy Grid — Asset Sheets":
  https://claude.ai/artifact/74tmbyigbvRe8ZGpQPzxfs. Use sheets 03 (tiles), 04 (units),
  05 (structures and growth), 06 (Light Tent) and 13 (unit states).
- `docs/decisions.md`, entries V1–V6, describe how the engine interprets the materials.
- The current placeholder geometry is in `crates/game/src/models.rs`. It's the spec turned into
  code, and it shows every pivot and orientation the engine expects. Read it, but don't edit it.

## The integration contract (the engine depends on all of this)
1. **One file per asset:** `assets/models/<name>.glb`, glTF 2.0 binary, exported with +Y up and
   all transforms applied.
2. **One mesh per asset.** Put each asset in a single Blender object, and name its *mesh data*
   exactly `<name>`. The engine looks up the glTF mesh by name (the mesh data name, not the object
   name) and falls back to the file's first mesh. Node transforms are ignored, so bake everything
   into the vertices. Never make one mesh per faction.
3. **Materials are lookup keys, not looks.** The engine reads only each primitive's material
   *name* and builds the real material at runtime, with faction colour applied. Use one material
   slot per key, so each key becomes one glTF primitive. A primitive with an unknown name renders
   as M_GlassBody. Set rough preview values so the scene looks right in Blender, but no textures
   are needed and none are read. Valid names:
   - Spec materials: `M_GlassBody`, `M_Edge`, `M_Cap`, `M_TileTop`, `M_Underglow`, `M_TentFace`,
     `M_Growth`, `M_Grave`.
   - Engine sub-keys. These are spec values at a different strength; use them where the spec
     says the following:
     - `M_TileRim`: the tile top rim, "M_Edge × 1.5".
     - `M_BaseDisc`: the unit base disc, "emissive at 22%". It must be its own primitive because
       the engine hides it on spent units.
     - `M_GroundRing`: the town ground ring, "at 55%".
     - `M_FarmTop`: the farm panel tops, "M_Cap at 35%".
     - `M_TentFace_Fort`: fortress tent faces (alpha 0.09 instead of 0.07).
     - `M_Growth_Shade` and `M_Growth_Lit`: growth facets at alpha 0.3 (faces turned away from
       the east key light) and alpha 0.6 (east-facing). `M_Growth` itself is only for the
       emissive edges.
4. **Axes and units.** In Blender, Z is up, +Y is north and +X is east. 1 Blender unit is one hex
   circumradius. The exporter maps this to the engine's Y-up frame.
5. **Origin.** By default, put the origin at the base centre on the ground plane (z = 0). The tile
   top sits at z = 0, so tiles go downward to z = −0.41. Exceptions are listed per asset below.
6. **Flat-top hexes.** Hexagon corners sit at 0°, 60°, 120° and so on (the first corner points
   east), so edge midpoints point N, NE, SE, S, SW and NW, the six neighbour directions.
7. **Shading.** Faceted. Use flat shading or split normals, and export normals.
8. **Budget.** It's a phone game with up to about 500 tiles on screen. Keep a tile under 100
   triangles, units and buildings under about 1,500, and tent parts under 200. Use no textures,
   no shape keys and no animation.

## Assets: names, dimensions and pivots
Take every number from asset-spec.md. This list only adds the pivot and orientation details the
engine needs.

- **tile_hex:** The hex prism has circumradius 0.94 and runs from z −0.41 to 0. Its top face uses
  M_TileTop. The top rim is a 0.02 strip of M_TileRim on the top face, along the perimeter. The
  sides use M_GlassBody. The lower front rim is an M_Underglow strip along the bottom of the three
  south-facing sides (SW, S and SE).
- **unit_1_peasant, unit_2_spearman, unit_3_baron, unit_4_knight:**
  - Bodies are square prisms rotated 45°, so they read as diamonds in plan with a vertex pointing
    south. Use the spec's half-diagonals and heights.
  - The cap is the top face, in M_Cap. The front vertical edge strip, the south vertex edge facing
    the camera, is M_Edge. The body is M_GlassBody. The base disc is M_BaseDisc, just above z = 0.
  - Extras: the spearman tip and knight crown are octahedra in M_Cap; the baron and knight rings
    are tori in M_Edge.
- **bld_town, bld_farm, bld_tower, bld_fortress:**
  - Follow the spec, including mast heights. The tower mast runs up to the crystal at the apex,
    4.48 for a tower and 5.16 for a fortress, stopping at the crystal's lower tip. The crystal
    itself is a separate asset.
  - Use M_Edge for top trims and vertical edge strips, M_Cap for lights and spire caps, and
    M_GlassBody for bodies.
- **tent_face** (tower) and **tent_face_fort** (fortress):
  - Each is one triangle with its pivot at the apex: the apex is at the origin and the base edge
    sits at z = −4.48 (tower) or −5.16 (fortress).
  - The triangle spans the corners at plan angles 60° and 120°, at radius 2.51, so it sits over the
    north neighbour (+Y) and leans outward. The engine instances it six times at 60° steps.
  - The face material is M_TentFace (tower) or M_TentFace_Fort (fortress).
  - Ribs are baked in as M_Edge strips parallel to the base: one at 50% of the way down from the
    apex on the tower, and at 50% and 75% on the fortress.
- **tent_edge:** A tube of radius 0.015 and *unit length* from the origin to (0, 0, 1), in M_Edge.
  The engine scales and rotates it from the apex to each corner.
- **tent_base:** A tube of radius 0.012 and length 2.51 along X, centred on the origin, in M_Edge.
  The engine places it at each base edge.
- **tent_base_dashed:** The same tube, dashed (the OFFLINE state), in M_Edge.
- **tent_offline** and **tent_offline_fort:** The OFFLINE decal for one face, with the same pivot
  and orientation as tent_face and tent_face_fort. It's a dashed outline of that triangle, inset to
  80% about its centroid and sitting just in front of the face plane, in material
  `M_OfflineOutline` (#6B7686).
- **tent_crystal** (tower) and **tent_crystal_fort** (fortress):
  - Centred on the origin, which the engine puts at the apex. Material M_Cap.
  - Tower: an octahedron with half-width 0.15 and half-height 0.35, plus a horizontal hex ring of
    radius 0.28.
  - Fortress: an octahedron of 0.20 by 0.41, a hex ring of radius 0.35, and a dashed hex ring of
    radius 0.48.
- **fx_ready_ring:** A flat ring, normal +Z, at *radius 1*, from inner radius 0.94 to outer 1.0,
  just above z = 0, in material `M_ReadyRing`. The engine animates its scale from 0.34 to 0.60.
- **fx_ready_ring_static:** The reduced-motion ring, at its real radius of 0.47–0.50, in
  M_ReadyRing.
- **fx_select_ring:** The selected tile's dashed ring at r 0.59, about 0.03 wide, in `M_Select`.
- **fx_attack_hex:** A dashed hex outline at 75% of the tile radius (0.705), just above z = 0, in
  `M_Select`.
- **nat_pine, nat_palm, nat_grave:**
  - Follow the spec. These are never faction-tinted.
  - Growth facets use M_Growth_Shade or M_Growth_Lit, and growth edges use M_Growth.
  - The grave is edges only: a dashed copy of the peasant body plus a small X on the south-east
    face (the visible face on the east side), in M_Grave.

## How to check your work
1. Put the files in `assets/models/` in the repo. The engine lists that folder when it compiles,
   so rebuild after adding files.
2. Run this from the repo root:
   `ANTIYOY_SIZE=1440x900 ANTIYOY_SCREENSHOT=/tmp/board.png cargo run --release -p antiyoy-game`.
   It saves a screenshot and exits. Add `ANTIYOY_SELECT=7,10` to see a selected unit with its move
   range and attack targets. Without `ANTIYOY_SCREENSHOT`, it opens a window you can pan (drag)
   and zoom (wheel).
3. The log prints `loaded models/<name>.glb` for each file it accepted. A missing line means the
   mesh name didn't match.
4. Compare the screenshot with the placeholders, which you get by temporarily moving your .glb
   files out of the folder. Sizes and pivots must line up: tents must sit over their neighbours
   and units must stand on tile tops.
5. In Blender, check every asset's bounding box against the spec numbers before exporting.

## Deliverables
- Every .glb listed above, in `assets/models/`, plus the .blend source in `assets/blender/`.
- A short report: per-asset triangle counts, any spec number you couldn't meet and why, and any
  ambiguity you resolved, with what you chose.
- Don't change code, specs or docs. Raise conflicts with Cam instead.
