# Decisions log

Rule interpretations and technical decisions made while building, with the source
consulted. Order of precedence for rules: `.allium` spec → TS port → Java original.
Items marked **⚠ conflict** are places where sources disagree; they were raised
with Cam rather than settled silently.

## Platform

### D1. One wasm binary cannot pick WebGPU or WebGL2 at runtime → two bundles
Bevy 0.20.1 still decides the web backend at compile time. In `bevy_render-0.20.1/src/settings.rs`,
`WgpuSettings::default()` uses `Backends::GL` only for `all(feature = "webgl", not(feature = "webgpu"))`
and `BROWSER_WEBGPU` whenever `webgpu` is on; WebGL2 limits and code paths in `bevy_pbr`/`bevy_render`
(uniform-buffer fallbacks, no storage buffers, deferred/prepass differences) are behind the same
`#[cfg(all(feature = "webgl", target_arch = "wasm32", not(feature = "webgpu")))]`. With both features a
binary would select WebGPU code paths and fail on WebGL2-only browsers.
**Decision:** `pwa/build.sh` builds two bundles (`--features webgpu` / `--features webgl2`, separate
target dirs so neither invalidates the other). `pwa/loader.js` loads the WebGPU bundle when
`navigator.gpu.requestAdapter()` returns an adapter, otherwise WebGL2. `?backend=` forces one.

### D2. Build versioning
Each build gets an id (`UTC timestamp-git short hash`). Wasm, JS glue and `.glb` files live under
`pkg/<build>/…` and are served cache-first by the service worker; the shell (html, loader, `build.js`,
manifest, icons) is network-first. The page tells the worker its build id and older `pkg/` entries are
deleted.

### D3. Dev probe for scripted play-throughs (M4 Task 8)
A headless driver cannot read the board from pixels, and `ANTIYOY_LOOK` / the camera env vars do not exist on
the web. With `?probe` (web) or `ANTIYOY_PROBE=1` (native) the game logs `probe: view` (window positions of
three world points; the camera is orthographic, so any hex projects affinely), `probe: state` (every land hex
and province, on each game change), `probe: sel` (selection, unit moves, placement targets) and the HUD logs
`probe: ui` (each shown button's rect). The systems are added only when the flag is set. On the web the
probe also needs a bundle built with `ANTIYOY_PROBE=1 pwa/build.sh` (a compile-time `option_env!`): in the
default bundles the branch is dead and the optimiser drops the probe, so it costs the shipped wasm nothing. The M4 play-through driver taps only where these
lines say the hexes and buttons are; it never calls the game (`pwa/tools/play.mjs`).
`pwa/build.sh` does not unset an exported `ANTIYOY_PROBE` (that would break the documented `ANTIYOY_PROBE=1 pwa/build.sh`, and
the shell cannot tell an exported variable from a prefixed one); whenever it is set and not `0` it prints a loud banner
before and after the build and the `built …` line ends `(DEV PROBE COMPILED IN)` (M4 final review).

### D4. Web bundles ship without tonemapping lookup tables (M4b)
Bevy's `tonemapping_luts` feature embeds three KTX2 tables in `bevy_core_pipeline` (`AgX-default_contrast.ktx2`
17,922 B, `Blender_-11_12.ktx2` 308,985 B, `tony_mc_mapface.ktx2` 354,320 B; 681,227 B of zstd data, which is
why `zstd_rust` came with it). Only the AgX, Blender-filmic and TonyMcMapface operators sample them; the shipped
look is `Tonemapping::None` (V1), which never touches them, and `std::env::var` fails on wasm so the web was
always `None`. **Decision:** both features left the base list; `antiyoy-game` has an opt-in `luts` feature
(`bevy/tonemapping_luts` + `bevy/zstd_rust`) for the native `ANTIYOY_TONEMAP=agx|tony` knob. Without it those
two values log `ANTIYOY_TONEMAP=<name>: needs `cargo run --features luts`; using none`; `aces` and `reinhard`
are analytic and work either way. `pwa/build.sh` passes only the backend feature, so web bundles never carry the
tables. Measured on the WebGPU bundle at HEAD with and without `luts`: wasm 4,403,794 → 3,847,582 B brotli (−556,212 B), raw 20,765,138 → 19,995,056 B (−770,082 B). The raw saving exceeds the 681,227 B of zstd tables, so they were fully embedded; the brotli saving is smaller than 681,227 B because the tables brotli to 530,437 B (11,933 + 166,456 + 352,048 at -q 11) and the remaining ~25.8 KB is the ktx2/zstd decoder code.

## Rules

### R1. Off-map counts as water
hex-grid.allium: "a hex is near water if any adjacent hex is inactive". The TS port stores water as
`null` and only looks at in-bounds neighbours, so a map-edge hex is never "near water". Java treats
off-grid as an inactive "null hex". **Decision:** off-grid neighbours count as water (Java), for palm
placement and the Light Tent NONE state. No ported TS test depends on the difference.

### R2. The game starts with turn 0's turn-start phases
campaign.allium LoadMap creates the game but does not mention TurnStart; the TS loader leaves every unit
not ready. **Decision:** `levels::load_level` matches the TS loader (units not ready); `core::start(state)`
then runs TurnStart(0) — tree expansion, ready units, graves, income, bankruptcy and starvation — so the
player's units can move on the first turn and income is uniform across fractions.

### R3. Starting money
campaign.allium says each province gets starting money "from the level data", but the level JSON has no
money field (the TS loader stubs it). **Decision:** every province starts with `STARTING_MONEY` (10).

### R4. Merge readiness overrides "moved units are spent"
units.allium UnitMoves ensures `ready_to_move = false`; UnitsMerge says the merged unit can move only if
both were ready. Java readies the merged unit unless either was not ready. **Decision:** a merge (by move
or purchase) yields a unit that is ready iff the unit already on the hex was ready (the mover is always
ready). This is the kickoff's "a merged unit is ready only if both units were ready".

### R5. Purchases land on own hexes or, as an attack, on an adjacent capturable hex (Java; decided by Cam 2026-10-31)
units.allium PurchaseUnit requires `hex.fraction = province.fraction`. Cost `strength × 10` is checked and
paid (the spec rule omits it; the derived `purchase_cost` and Java both charge it). A purchase on a tree
cuts it (+3, economy.allium TreeCutReward); on a grave clears it; on the town is allowed (spec).
Java also lets you buy a unit directly onto an adjacent enemy or neutral hex (`FieldManager.buildUnitByAttack`),
and the Java AI's main attack depends on it. **Decision:** adopt it as `Command::BuyUnitAttack { from, at,
strength }` (units.allium PurchaseUnitByAttack): `from` names the paying province, `at` must be an active hex
of another fraction touching that province, and the same defence check as a move applies (a knight always
wins). The bought unit arrives spent (`buildUnitByAttack` sets `readyToMove` false). R6 still gives no
tree-cut reward on capture. `legal_commands` names the paying province by its capital.

### R6. Tree-cut reward only for trees still standing on arrival
economy.allium: +3 when a unit "moves onto or is placed on a tree hex". On an attack, the capture
destroys everything on the hex first (provinces.allium HexChangesFraction; Java `setHexFraction` cleans
the hex before the unit arrives), so there is no tree left to cut. **Decision:** reward for moves within
own territory and purchases; none for captures.

### R7. Capital lost → money lost (spec over Java)
provinces.allium ProvincesSplit: "If the capital was on the lost hex, money is lost." Java checks the
lost hex for a town *after* clearing it, so it never loses the money. **Decision:** spec. The split runs
before the conquered hex is cleared.

### R8. Joining provinces: one capital, orphans picked up, attacks from orphan hexes allowed
provinces.allium ProvincesJoin merges touching provinces and (guidance) picks up adjacent orphans;
OneCapitalPerProvince requires exactly one town. **Decisions:** the merged province keeps the capital of
the largest touching province (Java `checkToUniteProvinces`); other towns on the merged land are
cleared. If the conquered hex touches no province but does touch an orphan of the attacker's fraction
(e.g. the attacker stood on an orphan), they form a new province with 0 money and a placed capital.
Java refuses attacks by units outside a province; the spec does not, so they are allowed.

### R9. Capital placement uses the seeded RNG
provinces.allium PlaceCapital: "a random hex". The TS port picks the first free hex; Java uses a RNG
seeded from hex coordinates. **Decision:** pick uniformly with `state.rng` among free hexes, else hexes
without a unit, else any hex (deterministic for a given seed).

### R10. Orphaned towns become empty land
provinces.allium OrphanHex destroys buildings on hexes that lose their province. Java additionally
plants a tree where an orphaned town stood. **Decision:** spec (empty land).

### R11. Tree expansion is simultaneous; pines win ties; everything unblocks after
trees.allium PalmSpreads/PineSpreads/UnblockTrees. **Decisions (Java `expandTrees`):** candidates for both
kinds are judged on the field as it was at the start of the phase (palms then pines, field order, the
RNG rolled only for hexes meeting every other condition); a hex qualifying for both gets a pine (Java
places pines last, over palms); new trees are flagged `block_from_expanding`, and the UnblockTrees rule
body clears every blocked tree at the end of the phase. Trees grown from graves are flagged blocked
(Java `transformGraves`), so they skip the next expansion.

### R12. Graves turn into trees at their owner's turn start (Java over spec; decided by Cam 2026-10-31)
The previous spec reading (turns.allium/trees.allium GravesToTrees) turned every grave on the map into a
tree at each turn start. That made graves vanish within one round and sped tree growth for everyone.
**Decision:** Java (`FieldManager.transformGraves`): only graves on the current fraction's hexes become
trees, at that fraction's turn start (phase 3). Graves on an eliminated fraction's hexes stay graves, as
in Java.

### R13. Eliminated = no province
turns.allium: next_turn skips "eliminated factions (those with no provinces)" and also says "skip any
fraction that has no hexes on the map". **Decision:** no province = eliminated (consistent with the
win/lose check, which also uses provinces). Neutral is always skipped.

### R14. Rounds
turns.allium only tracks `current_turn`. **Decision:** `Game::round` counts wraps back to the first
fraction, for the HUD and the simulation's 200-turn budget.

### R15. One Move command covers move, merge and attack
The kickoff lists merge as its own command; the spec models all three as `UnitMovesToHex`.
**Decision:** `Command::Move { from, to }`; the target decides (own empty hex = move, own unit = merge,
rival/neutral = attack). `units::legal_moves` reports which.

### R16. Move zone (reachable_hexes)
units.allium defers to the implementation; Java `MoveZoneDetection` is the reference: BFS from the unit
through own land up to MOVE_LIMIT (4) steps, own hexes traversable even with buildings/units on them;
rival or neutral hexes adjacent to the zone (≤ 4 from the unit) are included if the unit could take them
and end the path. The attack check excludes the attacking unit's own defence (combat.allium; Java's
move-zone check did not, which the spec corrects).

### R17. Undo
Undo restores whole-state snapshots back to the start of the current fraction's turn; EndTurn clears the
history (Antiyoy behaviour; undoing into an AI's turn would replay RNG-dependent turn starts).

### R18. A unit dying on its town re-founds the capital (found by the simulation)
units.allium PurchaseUnit allows buying a unit onto the town; economy.allium KillAllUnits/CheckAloneUnits
put a grave where a unit dies. Together they can erase a province's only town, breaking
OneCapitalPerProvince. **Decision:** keep both rules as written and apply the reactive PlaceCapital rule
(provinces.allium: a province without a capital gets one at a random hex) at the end of turn start.
The headless simulation caught this on its first run (seed 42, round ~120).

### R19. A strong tower may replace a tower (Java over spec; decided by Cam 2026-10-31)
buildings.allium BuildStrongTower required a free hex. Java allows it over a tower:
`SelectionManager.canBuildOnHex` accepts `!containsBuilding() || objectInside == Obj.TOWER` for the strong
tower, and `FieldManager.buildStrongTower` simply places the object. **Decision:** Java. The tower is
replaced and the full strong-tower price is paid; every other building still needs a free hex, and a plain
tower never replaces anything.

## Visuals

### V1. Lighting, tonemapping and bloom calibrated to the spec's colours
asset-spec: clear #07090D; body faces ≈ #0C1018 (west) / #172030 (east); tile top #11161F. With Bevy
defaults (TonyMcMapface, `Bloom::NATURAL`) the void read #0C0C10 and tiles #29292B: the unthresholded
bloom hazes the whole frame, the tonemapper lifts darks, and with an albedo this dark the ambient
*specular* term turns the glass grey. **Decisions:** no tonemapping (`Tonemapping::None`, dithering off);
threshold bloom (threshold 1.3, additive, intensity 0.22), which also gives "spent: no bloom
contribution" for free (spent cap 5×0.25 = 1.25, edge 3×0.35 = 1.05); `reflectance: 0` on M_GlassBody and
M_TileTop; ambient 875, key light 5600 lux from the east (elevation ≈ 19°). Measured on the native
build (sampled from screenshots): void #07090D, neutral tile top #10161F, west face #0D1017, east face
#19202F. The material table's values are "starting values", so these are tuning, not spec changes.
**Tolerance** (2026-10-31, Cam): a sampled colour within ±4 per sRGB channel of these passes. The M3 web
build's neutral tile top sampled #13171F (red +3 against #10161F); it predates M3 and is accepted.

### V2. "Tint 0.13 / 0.26 / 0.40" reproduces the canvas overlay (spec wording amended 2026-10-31, decided by Cam)
The material table said M_TileTop emission = faction × 0.13; applied literally as linear emission it
reads ~40 % brightness, far stronger than sheet 03, which draws the tint as the faction colour at 13 %
opacity over #11161F (`fill-opacity: 0.13`). **Decision:** emission = linear(mix_sRGB(#11161F, faction,
t)) − linear(#11161F), so a lit tile reads exactly like the canvas. asset-spec amended (MVP-8).

### V3. Percent-of-material accents
"Base disc emissive at 22 %" = M_Edge × 0.22; town "ground ring r 0.54 at 55 %" = M_Edge × 0.55; farm
"panel top M_Cap at 35 %" = M_Cap × 0.35. Spearman/knight tip and crown octahedra use M_Cap; baron and
knight rings use M_Edge; town and tower tops use M_Edge, spires M_Cap.

### V4. Unit states outside the human's turn
Sheet 13 "RIVAL / IDLE: other players' units, and yours outside your turn: full brightness, never pulse."
Core unreadies a fraction's units at its end turn, so the renderer shows every unit as RIVAL whenever it is
not the human's turn, and READY/SPENT/SELECTED only on the human's own units during their turn.

### V5. Light Tent details not in the spec
Tent edge tubes (apex → corner) are drawn where at least one adjacent face is ACTIVE; base segments are
solid owner-colour M_Edge for ACTIVE faces and dashed in the neighbour's colour for OFFLINE (neutral uses
#323D50). The OFFLINE outline decal is a dashed #6B7686 strip outline of the face inset to 80 %, slightly in
front of the face plane.

### V6. Render on demand
`WinitSettings` switch between reactive 30 fps (while any READY ring exists and motion is allowed) and
low-power 30 s waits otherwise; the selection lift and camera moves request redraws while they run.
Bevy 0.20.1 sends no winit wake when an asset finishes loading, so a reduced-motion session (no rings pulse) slept from the
first frame and showed late HUD fonts, icons and `.glb` models only after the first input (seen on the web: placeholders, no
HUD text or icons, no `models:` line). The app therefore also runs at the pulse rate while any `TextFont` font, `ImageNode`
image or pending model handle has not settled (loaded with its dependencies, or failed), plus 0.5 s for the GPU uploads
(`board::redraw_mode`, `Loads`, M4 final review).

### V7. DPR cap through an offscreen target (applied 2026-10-31)
The spec caps DPR at 2 on phones. A Bevy window `scale_factor_override` does not do it on the web: winit
sizes the canvas buffer from the ResizeObserver's `devicePixelContentBoxSize` (real device pixels), so the
override only divides Bevy's logical size (measured: a 390-px-wide phone became 195 logical px, doubling
the zoom). `MainPassResolutionOverride` exists in 0.20 but is meant for DLSS upscaling and would leave the
image in a corner without an upscaler.

**Mechanism** (`crates/game/src/present.rs`): the 3D camera (order 0) renders into an offscreen image
of `round(window logical × min(window scale factor, 2))` pixels (`Rgba8UnormSrgb` with no separate view
format, since WebGL2 lacks `DownlevelFlags::VIEW_FORMATS`), as `RenderTarget::Image` with
`scale_factor = min(scale factor, 2)`. Its logical size therefore equals the window's, so `ScalingMode::WindowSize` keeps 46 px per unit and `viewport_to_world` still takes window
logical pixels (taps pick the same hex; unit test `tap_maps_through_a_capped_render_target`). A 2D camera
(order 1, render layer 1, clear #07090D, `Tonemapping::None`, no MSAA) presents the image as a full-screen
`Sprite` with `custom_size` = window logical size. On any window size or scale-factor change
(rotation, browser zoom) `resize_target` swaps in a new image; the old one is freed with its last handle.
At DPR ≤ 2 the image matches the window pixel for pixel, and colours are unchanged: native 1440×900
screenshots before and after sample identically (void #07090D; neutral tile top #13171F (V1: #10161F; open — see roadmap) at 600,900). Native `ANTIYOY_DPR=<f32>` emulates a ratio. Measured:
`ANTIYOY_SIZE=400x600 ANTIYOY_DPR=1` → `target: 400x600 px, scale 1, logical 400x600`;
`ANTIYOY_SIZE=200x400 ANTIYOY_DPR=3` → `window: physical 600x1200, logical 200x400, scale factor 3`,
`target: 400x800 px, scale 2, logical 200x400`. Bevy UI (M4) renders to the window through the 2D
camera, at the full device ratio.
Web (M3 Task 8, headless Chrome `--force-device-scale-factor=3` with Playwright `deviceScaleFactor: 3`,
390×844, both bundles): `window: physical 1170x2532, logical 390x844, scale factor 3`,
`target: 780x1688 px, scale 2, logical 390x844`, after rotation `1688x780 px, scale 2, logical 844x390`.
The emulated factor must match the forced one: left unset, Playwright emulates 1 and winit reports scale 1.

### V8. Floor grid
asset-spec "Camera & rendering": "Floor grid lines in the player colour at 6–12%, fading to 0 at a horizon
line at 45%." **Decision** (`crates/game/src/floor.rs`, `floor_grid.wesl`): a hex lattice at board pitch
(circumradius 1, cells centred on the tile centres, so its edges run between the tiles), lines 0.03 units
wide with a `fwidth` antialiased edge, on one 400×400 quad at y = −TILE_THICK − 0.01 (just under the tile
bases) that follows the camera target. Unlit custom material, alpha-blended, sorted behind every other
transparent item. Colour: the player's slot colour (fraction 0) at 12 % at the bottom edge of the frame,
fading linearly to 0 at 45 % of the frame height from the top: alpha = 0.12 × clamp((v − 0.45) / 0.55, 0, 1)
with v the viewport y (0 = top). The top of the spec's 6–12 % range, which reads as faint on the canvas
sheets. "12 %" is the canvas's sRGB opacity, as in V2: blending happens in linear light, where the slot colour
at alpha 0.12 would read about 2.5× brighter (G 93 instead of 37), so the uniform holds the linear colour that
lands on void + 0.12 × (slot − void) in sRGB over the void (unit test `floor_colour_over_the_void_is_the_srgb_mix`).
That colour's largest linear channel is about 0.16, far below the bloom threshold (1.3), so the grid adds no glow.
Measured on the native 1440×900 build: grid line near the bottom edge #162328 (ceiling #1B292E =
void + 0.12 × (#8FF3FF − void) + 4), nothing changes above the horizon, and the tile tops are unchanged.
On the web (M3 Task 8, 1440×900 at DPR 1) the WebGPU and WebGL2 bundles sample identically: brightest grid
pixel #0E171B at 70 % of the height, #121D22 at 90 %, #152126 at 97 %, so the fade runs the same way on both.
The lattice also runs through the gaps between tiles (tile circumradius 0.94 against the lattice's 1,
about 0.10 units edge to edge) at up to 12 %. In `pwa/dist-shots/m3/floor-desktop.png` the tile walls hide
most of each gap at this pitch and the board sits where the fade is low, so the gaps look dark.
**Decided** (2026-10-31, Cam): keep it; the grid is not masked under the board. Raise with Cam if the
canvas shows a square grid instead.

### V9. Default zoom follows the window until the player zooms (2026-10-31)
asset-spec "Zoom" gives a default per layout (desktop 1.0, portrait phone 0.85, landscape phone 0.62). On WebGL2
the window is winit's default 1280×720 at Startup and fits the canvas a frame later, so a zoom chosen once at
Startup opened phones at 1.0. **Decision** (`camera.rs`, `follow_window_zoom`): while the zoom is still the
default (no `ANTIYOY_ZOOM`, no wheel or pinch yet), every window change re-applies `default_zoom`, which also
covers rotation (portrait 0.85 ↔ landscape 0.62). The default stays unclamped and an `ANTIYOY_ZOOM` value
clamped. After the player zooms, the window no longer changes the zoom.

### V10. Floating beacon, tip and crown stay as the spec draws them (2026-10-31, decided by Cam)
asset-spec places small emissive pieces above their bodies: the spearman's tip octahedron (body top 1.00,
tip bottom 1.04, gap 0.04), the knight's crown (body top 2.00, crown bottom 2.18, gap 0.18), the town's
light sphere on its rod (touching), and the tower and fortress crystal at the tent apex on a thin mast.
The Blender agent asked in M2 whether to weld them. M3 compared the .glb models with the procedural
placeholders in close-ups (`pwa/dist-shots/m3/closeup-{tower,fortress,spearman,baron,knight,town}-{models,placeholders}.png`,
zoom 1.6): the two render alike in every frame, no gap is visible between post and cap on any unit at that
zoom (bloom on M_Cap covers it), and the only piece that reads as detached is the tent crystal, which is the
Light Tent apex by design. **Decision:** keep the spec geometry; `assets/blender/build_assets.py` is not changed.
Revisit only if a later screenshot shows a unit cap floating at play scale.

### V11. No tablet layout between the phone and desktop layouts (M4)
The MVP spec names three layouts: phone portrait (< 600 wide), phone landscape (short side < 500) and
tablet/desktop (≥ 900 wide). A window 600–899 wide with a short side of 500 or more (an iPad in portrait, a
narrow desktop window) fits none of them. **Decision** (`hud::layout_for`): it gets the desktop layout, which the
tray already adapts to below 1140 px by dropping its labels (H8); a separate tablet layout waits for a canvas
sheet. Checked by the rotated desktop in `pwa/check.mjs` (900×1440 → `desktop`).

### V12. Glass without backdrop blur (M4)
asset-spec's glass is white 4.5 % with a 10 px backdrop blur; Bevy UI 0.20 has no backdrop filter. **Decision:**
desktop chips, tray and buttons keep the 4.5 % fill and 12 % border (alpha matched to CSS over the void, H4) with
no blur, which reads correctly over the void but lets bright tents and lit tiles show through more sharply
than the sheets. Panels that hold text over the board (menu, hex info) use the dark phone fill on every layout
(H5, H11); the bottom sheet and the game-over dim are compensated to near-opaque (H9, H12). If a later sheet
needs real frosted glass, it is the main argument for the HTML pivot (see the roadmap's M4 HUD report).

### V13. END TURN pulse mapping (M4)
asset-spec: "When no unit is ready, the END TURN button pulses on the same 1.6 s clock", without saying how a
flat button pulses. **Decision:** it borrows the ready ring's curve: an `Outline` around the button whose alpha
falls `0.8 → 0` and whose width grows `2 → 8` px over the shared phase (`HudSnapshot.pulse_phase`, the same
clock as `fx_ready_ring`'s alpha 0.8 → 0 and radius 0.34 → 0.60). Reduced motion: a static outline at alpha 0.5,
width 4 (as the static ready ring is 50 %). The glow (`BoxShadow`) stays constant. `status::pulse_outline`, H6.

### V14. A selected province has no tile tint (M4)
The canvas sheets show the selected province only through the funds chip; asset-spec has no "selected
province" tile state (sheet 03's states are owner tint, lit target, and unit states). **Decision:** selecting a
province changes no tile: the funds chip appears, the tray enables and placement targets light up; the
selected unit keeps `fx_select_ring`. Revisit if play-testing shows players lose track of which province they
are buying for (two provinces side by side); a faint border tint would be a V2-style overlay.

### V15. Safe area (M4 Task 8)
asset-spec: "screen margin 32 (phone 16 + safe-area inset)"; sheet 11: "56 px side margins clear the notch";
sheet 10 draws 34 px under the sheet's CANCEL row, the iPhone home-indicator inset. **Decision:**
`Platform.safe_area` (the `--sa-*` properties `pwa/index.html` reads from `env(safe-area-inset-*)`) is re-read on
every window size change (rotation moves the notch) and reaches the HUD as `HudSnapshot.safe_area` (the HUD
still imports nothing game-side). Each edge's widgets move in by `safe_shift(margin, inset)` =
`max(0, inset − max(0, margin − 16))`, so an edge ends at `max(margin, 16 + inset)`: portrait 16 + inset on every
edge; landscape sides `max(56, 16 + inset)` (a 47 px notch gives 63); the landscape top (14) and bottom (20)
move by the inset beyond their own 16-or-less allowance; desktop `max(32, 16 + inset)`. Everything anchored to an
edge moves with it (the undo + END TURN row and the hint above the tray, the docked hex info). The bottom
sheet's bottom padding is `max(20, bottom inset)` (sheet 10: 34 on an iPhone, so 383 px tall in portrait), and its
reported height follows, so the pan above it (H10) does too. A new safe area alone rebuilds the HUD, like a
layout change; `hud: layout …` then carries ` safe-area t/r/b/l`. Native: `ANTIYOY_SAFE_AREA=t,r,b,l` emulates an
inset (`pwa/dist-shots/m4/safe-area-portrait.png`: 47/0/34/0). Not yet seen on a real notched phone (iPhone pass
after the MVP).

### V16. Taps that start and end in one frame (M4 Task 8)
bevy_picking 0.20.1 sends a press to what the pointer hovers now but the release and the click to what it
hovered on the *previous* frame (`events.rs`: `Press` reads `hover_map`, `Release` reads `previous_hover_map`). A
touch pointer is spawned on touchstart, so a touch that starts and ends inside one update has no previous hover:
the HUD button got `Pressed` and never `Activate`, and kept its pressed look until the next tap on it. Measured on
the web build before the fix: Playwright's `touchscreen.tap` (touchstart and touchend sent together) opened the
menu 0 times out of 4; CDP touches with a frame between them worked every time. A real finger does this whenever
one update outlasts the tap (a slow phone frame, an AI turn), so it is not only a Playwright artefact. **Fix**
(`hud::widgets::finish_fast_taps`, `PreUpdate` after picking): for a pointer pressed and released in the same
frame, every enabled `Button` it hovers that is still `Pressed` is released and activated, as the click would
have done; a button the normal click already handled has no `Pressed` left and is not activated twice. After
the fix: all 12 taps (4 of each kind) on both backends. Pinned by `a_same_frame_tap_activates_the_pressed_button`
and `other_taps_are_left_to_the_click`. Board taps already handled this case (`handle_input` judges a quick tap
by distance travelled).

## Interaction

The board-side interaction model behind the HUD seam (`crates/game/src/intent.rs`, `board.rs` `handle_ui`,
`camera.rs` `on_tap`), M4 Task 3. The plan fixes the strings, fields and tap order; these are the calls it
left open.

### I1. Placement outranks a selected unit
A unit can stay selected while the player enters placement (keys 1–4/T/F, or the tray). While placing, its
moves are hidden and the hint follows the placement, so `hint_text` checks `placing` before `unit` (the plan
lists the unit case first). A tap while placing either places (lit hex) or only ends the placement (any other
hex, including own units); it never also selects.

### I2. Taps on own land
An own *ready* unit selects it and its province. Every other own hex selects the province and clears the
unit: a spent own unit, a building, and the selected unit tapped again (which used to clear everything; now
it drops back to the province). Rival, neutral, water and off-turn taps clear unit, province and placement.
A move keeps the province selected.

### I3. Tray, strength and cancel
`Tray(item)` always enters (or refreshes) placement and never toggles, so key `2` during a strength-1 unit
placement (sent as `Strength(2)`, `Tray(Unit)`) switches strength instead of cancelling. Without a selected
province or off-turn it is ignored. Entering placement with nothing affordable is allowed: no hex lights and
the hint reads "Nothing affordable there". `Strength` re-computes the targets of an active unit placement.
`Cancel` (Esc) is layered: it closes an active placement and the sheet first; with neither open it clears the
selection. With the menu open, Esc closes the menu instead (I11). The sheet otherwise changes only on `Sheet` and `Restart`, not after a command, except that it
closes once it has nothing left to act on (I9).

### I4. After a command or undo
Placement always ends. The selected unit stays selected (moves recomputed) while it is still an own ready
unit, else it is dropped; the province stays while its hex is still the human's (a coordinate, not an index,
so a merge or split keeps pointing at the right province).
**Decided** (2026-10-31, Cam): follow the Java original, whose `GameController.turnStartActions()` calls
`selectionManager.deselectAll()` at the start of every turn: when the human's turn starts, the unit, province,
placement and the phone sheet are dropped. Built in M5 Task 6 with the paced rival turns. The picked unit strength, the
hover, a held long-press panel and the menu stay (Java's `deselectAll` has no strength picker; dropping `info` would close
a panel under a finger that is still down).

### I5. Tray costs without a province
`TrayState.cost` shows the prices that do not depend on a province (UNIT at the picked strength, TOWER,
FORTRESS, TREE) even when no province is selected; FARM (escalating per province) shows none. Without a
province every item is unaffordable with 0 targets.

### I6. Hex info "tent cover"
`covered_by` = the building, on the hex or an adjacent hex of the same fraction, whose `building_defense`
equals the hex's defence number. Town, tower and strong tower defend with 1, 2 and 3, so the defence number
names at most one kind of building and no tie-break is needed. A unit that ties a building still reports the
building; a unit that outranks every building reports none.

### I7. Hover and long-press
Hover (`!platform.phone`) records only land hexes, so moving over water does not churn the snapshot. A long-press
(one touch, ≥ 0.4 s, moved < 6 px) sets `info` until release; its release is not a tap. While one touch is
held, the app requests redraws so the 0.4 s timer fires in reactive (render-on-demand) mode. A long-press
outranks the hover in `HudSnapshot.hex_info`.

### I8. Restart and the menu
`Restart` rebuilds the game from `board::level_state()` (the one function `main` uses) with the version
carried on (old + 1, so every view rebuilds) and resets `Selection`, which also closes the menu: the menu's
open state lives in `Selection.menu_open`. The native `ANTIYOY_SHOWCASE` setup is not re-applied.
`BuyUnitAttack.from` is the selected province's hex, not necessarily its capital (core only uses it to find
the province).
**Decided** (2026-10-31, Cam): RESTART gets a confirm step. The first tap turns the item into `TAP AGAIN TO RESTART`
for 3 s, then it reverts; a second tap inside that window sends `Restart`. No extra panel. Built in M6 Task 3.

### I9. Stale sheets and a finished game (M4 Task 6, controller decision)
`board::close_stale_sheet` closes the phone sheet (`Selection.sheet = None`) when no province is selected, it is
not the human's turn, or the status is not `Playing`. It runs after every `UiCommand` (end of `handle_ui`) and
after every board tap (`on_tap`; a tap on rival, neutral or off-board land clears the province), so a `Sheet(Some)`
without a province is closed at once. Since M5 the rivals move after `handle_ui` returns (A9), so the off-turn case
covers their turns as well as a finished game. Pinned by
`the_sheet_closes_with_the_province_the_turn_or_the_game`.
Once the status is Won or Lost, `handle_ui` refuses `Command`, `Undo`, `Tray` and `Strength` (logged
`… ignored: the game is over`), so keys E, Z, 1–4, T and F do nothing under the game-over overlay; `Restart`,
`Cancel`, `Menu` and `Sheet` still pass (they only close things or restart). Core already rejects commands after
the game ends and the end-of-turn that decides it clears the undo stack, so this guards the seam, not core: Z can
never undo out of a win. Pinned by `a_finished_game_refuses_play_and_undo_but_restarts`; seen natively with
injected Z/E/1/T after a forced win (all four logged as ignored, state version unchanged).

## HUD

The Bevy UI HUD (`crates/game/src/hud/`), M4 Task 4 onwards. Positions come from the canvas sheets 08
(desktop), 09 (phone portrait) and 11 (phone landscape); sizes follow the asset-spec tokens, and the sheets
fill in what the tokens do not cover (H2).

### H1. The HUD gate reads the picking hover map, for every pointer
`camera::pointer_over_ui` sets `PointerOverUi { now, held }`. `now`: some pointer's entry in the picking
`HoverMap` is a UI node carrying `Hovered`, or a descendant of one. The plan said to read the `Hovered`
values, but Bevy 0.20.1's `update_is_hovered` only follows `PointerId::Mouse`, so a touch on END TURN never
set it and the tap also hit the board (seen with injected touches: the selected province was cleared).
`held`: `now`, or it was on the previous frame and no new press (mouse button or touch down) has begun since.
`handle_input` gives a press that starts while `now` to the HUD until release (no pan, pinch, long-press or
tap); a release while `held` is never a board tap; the wheel and desktop hover info are off while `now`. A
drag that began on the board keeps panning across the HUD. The new-press reset matters in render-on-demand
mode: after a HUD tap the next frame can be the next touchstart, and a plain one-frame hold swallowed that
whole board gesture (reproduced with reduced motion: UNDO, then a unit on the very next frame, was dropped).
Chips (funds, turn, hint, menu panel) carry `Hovered` too, so a tap on a chip does not select the hex under it.
Layout containers and widget children are `Pickable::IGNORE`, so the board still gets taps in the gaps.

### H2. Placement per layout; asset-spec tokens over the sheets
Positions follow the sheets; sizes follow the asset-spec §HUD tokens wherever a sheet disagrees with them
(CLAUDE.md: asset-spec wins for visuals). Desktop (sheet 08): funds chip top-left; turn chip and menu top-right
(the brief said "chips top-left"; the sheet puts the turn chip beside the menu, kept); undo + END TURN
bottom-right; 32 px margins. The sheets do not draw the desktop hint: it is centred 16 px above the bottom row
(64 px buttons), clear of the tray. Phone portrait (sheet 09): chips top, a full-width `undo … END TURN` row
12 px above the 72 px tray, the hint 12 px above that row; 16 px margins (plus the safe area, V15). Phone
landscape (sheet 11): corners with 56 px side margins, 14 px top and 20 px bottom, the hint top-centre.
Sheet differences, **raised with Cam** (the tokens are what is built):
- sheet 11 draws undo and END TURN at 52 px with radius 14; built at the phone token 56 px, radius 16;
- sheet 11 draws the funds number at 16 px; built at the phone token 18 px;
- sheets 09 and 11 draw the phone funds chip with radius 16; built at the chip token 18;
- sheets 08, 09 and 11 draw the END TURN label at 13, 12 and 11 px; built at 12 px everywhere (the plan's
  "Michroma 12", inside the token range 10–13).
**Decided** (2026-10-31, Cam): the token values as built stand.

### H3. Text
Profit reads `+8 / TURN` as on the sheets (U+2212 for a loss; both fonts have the glyph); the turn chip reads
`TURN 07` (round + 1, two digits, as drawn) after an 8 px dot in the current fraction's colour. Tracking is
supported: Bevy 0.20 has `LetterSpacing`, applied as `Px(em × size)`. Line height 1 as in the sheets' CSS.

### H4. Glass alpha compensates for linear blending
Bevy UI blends in linear space; CSS composites in sRGB. White at 4.5 % over the void came out #3F3E3E instead of
about #121418. `theme::css_white(a)` returns the linear alpha that matches the CSS result over the void (glass
fill, glass border, hover and pressed fills). Over bright board content the glass is then slightly fainter than
CSS would draw it. Backdrop blur does not exist in Bevy UI.

### H5. What shows and when
The funds chip is `Display::None` while no province is selected (also removes it from picking). The hint chip
hides when the hint is empty or the game is Won/Lost. The menu panel is a dropdown under the menu button
(RESTART, CLOSE; button radius 16), `GlobalZIndex(10)`, with the dark phone fill on every layout: without blur the 4.5 % glass
left towers legible through its labels. The menu button toggles (`Menu(!menu_open)`). Buttons log
`ui: button <NAME>`; `apply_ui_commands` then logs the command.

### H6. Undo and END TURN
Undo is `InteractionDisabled` while `!can_undo` (icon at 35 %). END TURN is `InteractionDisabled` off the
human's turn (fill accent at 35 %, glow off, label and icon at 35 %). The glow is a `BoxShadow` (accent 50 %,
blur 30/26/24 px by layout); the sheets' inset top highlight is not reproduced (`BoxShadow` has no inset), nor the
drop-shadow glow on the funds icon. Pulse: `Outline` alpha `0.8 × (1 − phase)`, width `2 + 6 × phase` px on the
shared clock while `HudSnapshot::end_turn_pulses()` (human turn, no ready unit); reduced motion gives a static
alpha 0.5, width 4. The HUD reads it from `HudSnapshot.reduced_motion`, which `fill_snapshot` copies from
`Platform` (the board's source), so nothing under `hud/` reads a game resource: it imports only
`HudSnapshot`, `UiCommand` and the asset-spec palette (`palette.rs`, constants and `fraction_color`), and its
systems run in `hud::HudSystems`, which `main.rs` orders after `animate_units`. `redraw_policy` keeps the ~30 fps redraw
while END TURN pulses (there are no ready rings then, so it would otherwise freeze). Hover brightens glass to
8 % and END TURN by 20 % white; pressed is 14 % and 15 % darker; nothing depends on hover.

### H7. PNG decoding on the web
The `png` Bevy feature was native-only (screenshots), so every HUD icon failed to load in the browser
("invalid image extension: png"). It is now enabled for all targets. Cost, with the Task 4 HUD: WebGL2 wasm
4,824,381 B brotli, first load 5,209,595 B (budget ≤ 5.02 MB); WebGPU 4,359,067 B brotli, first load
4,750,300 B, over the 4,681,055 B budget by 69,245 B (≈ 45 KB of it PNG). Raised with the controller for Cam.

### H8. Tray states, UNIT across strengths, and the idle hint
`hud/tray.rs`, M4 Task 5. A tray button is **disabled** (`InteractionDisabled`, 40 %) without a province,
off-turn or with no target; **selected** (accent tint 10 %, border 60 %) while `placing == Some(item)`;
**can't afford** (40 %, still tappable) when the snapshot says unaffordable but it has targets; else glass.
The brief's "targets == 0" is read per strength for UNIT: `HudSnapshot.units` (new, `[UnitOption; 4]`:
cost, upkeep, affordable, targets for strengths 1–4) feeds it, so UNIT stays usable while a cheaper unit
fits even if the last-picked strength (say a knight) cannot be paid; otherwise a touch player could not reach
the picker or the RECRUIT sheet to pick a peasant again. Picker buttons and sheet cards follow the same rule
(sheet 07 draws the unaffordable knight disabled), so every zero-target choice is disabled; keys 1–4 still
enter an unaffordable placement (I3, "Nothing affordable there").
When a province is selected on the human's turn with nothing placing and no unit selected, and every item
and strength has zero targets, `fill_snapshot` replaces "Pick from the tray, or tap a unit" with "Not enough
funds to buy anything" (or "No free hex for anything" when something is affordable but has no room), so the
fully disabled tray says why (review focus).
Desktop: sheet 08 puts the cost beside the label; the brief puts it under the label, which is built (raised
with Cam). Below a 1140 px wide window (measured: the labelled tray ends at 788 px, the undo + END TURN row
takes 307 px) the labels hide and the buttons show icon + cost, so the tray never runs under END TURN (the
check's rotated 900×1440 desktop). Cost labels sit on the asset-spec Saira 600 12–13 scale: desktop 13
(sheet 08 draws 15), landscape 12 (sheet 11 draws 11), portrait 12 as drawn; both differences **raised with
Cam**. The picker sits 8 px above UNIT (sheet 07: 72×64, radius 14, cost under
the icon). Phone bars follow sheets 09 and 11 (icon + cost, bare buttons until selected), with the asset-spec
phone tray radius 22 (sheet 11 draws 18, raised with Cam) and `PHONE_FILL` (sheets draw 0.78, raised).
Phone TOWER / FORTRESS / FARM / TREE enter placement directly (and close an open sheet); phone UNIT opens
the sheet. Every button sends what its key sends (picker `n` = key `n`: `Strength(n)`, `Tray(Unit)`).
**Decided** (2026-10-31, Cam): the token values as built stand (cost under the label, the cost sizes, radius 22,
`PHONE_FILL`).

### H9. The bottom sheet: what Bevy UI matches and what it does not
`hud/sheet.rs`, sheet 10: grab handle, RECRUIT | BUILD tabs (HUD-local `SheetTab`, never sent to the game),
2×2 cards and the hint + CANCEL row; radius 28 on top, top border white 14 %, a `BoxShadow` 0 −20 40 black
50 %. Height is fixed per layout so `Sheet(Some(h))` is exact: 369 px portrait (sheet 10 is 404 with its
34 px home-indicator padding; here `max(20, bottom inset)`, V15), 277 px landscape (centred, 520 wide, 56 px
cards: sheet 10's 404 px cannot fit a 390 px tall screen; no sheet draws it). Cards: RECRUIT = price ·
−upkeep/turn as drawn; BUILD = price only (no sheet draws it; the per-turn effect of a building is not in the
snapshot); short of money "need N more", affordable with no room "no free hex". The selected RECRUIT card is
the picked strength (sheet 10 highlights the peasant); the selected BUILD card is the active placement. The
hint beside CANCEL is static per tab ("Pick a unit, then tap a lit hex"); sheet 10's "Tap a lit hex to place
a peasant" describes a placement already running, but here a card closes the sheet and starts it.
Differences, **raised with Cam**: fill from the `PHONE_FILL` token (0.86 CSS) instead of sheet 10's 0.94,
but compensated (below), so on screen it is effectively opaque; CANCEL radius 16 (button token) instead of
14; tab radius 14 (the nearest token, picker) instead of sheet 10's 12; selected tint 12 % on the phone sheets and tray, 10 % on desktop (the
brief), both inside the token's 9–12 %.
Not matched: **no backdrop blur** in Bevy UI. Without it, and with linear-space blending, the 0.86 fill let
END TURN and lit tiles show through at about four times the CSS strength (seen in the first phone
screenshot). So the sheet is **not** drawn at the raw 0.86: its alpha is compensated against a white
backdrop (`theme::sheet_fill()`, `css_over`), about **0.975 linear alpha, effectively opaque** (bright
content under it shows at ~2.5 %). Also, while the sheet is open the hint chip, the undo + END TURN row and the tray hide
(sheet 10 does not draw them either), so nothing bright sits under it. Accent tints use `css_tint`, the H4
correction per colour (averaged over channels): 10 % CSS accent is ≈ 1.6 % linear.
**Decided** (2026-10-31, Cam): the token values and the compensated, effectively opaque sheet stand.

### H10. Keeping the focus above the sheet
`camera::keep_focus_above_sheet` runs after `apply_ui_commands`. When `Selection.sheet` becomes `Some(h)`, or
changes to another height (a rotation with the sheet open: the HUD rebuild re-sends `Sheet(Some(new h))`, and
on desktop `Sheet(None)`), it pans once with `CameraRig::pan_pixels` so the focus hex's near (south) edge is at
or above `window height − h − 24` css px. Focus = the selected unit, else the selected province's capital (the
province hex when it has none). Only lifts, never zooms (V9: `follows_default` stays). Any layout (ruling 4):
in landscape the capital ends just under the top chips. The pan is clamped by the board bounds like a drag.

### H11. Hex info panel
`hud/info.rs`, M4 Task 6. No canvas sheet draws it (asset-spec lists it only as an input: "long-press 400 ms /
hover hex info (owner, defence, province funds, tent cover)"), so the look is built from the tokens: a chip
(radius 18, 1 px border white 12 %, padding 14/10, rows 8 apart) in the dark phone fill on every layout, as the
menu panel (H5): without backdrop blur the 4.5 % desktop glass left the tiles legible through the text. Rows: an
8 px dot in the owner's colour (with a white 30 % rim, or neutral #323D50 vanishes) + `YOU` / `RIVAL` /
`NEUTRAL` + `DEF n`; the funds icon and the province's funds (U+2212 for a debt) in neutral text colours, since
they may be a rival's; `COVERED BY TOWN` / `TOWER` / `FORTRESS` (the tray's name for the strong tower). All Saira
600 caps, 12 (funds 13), +0.16em. `YOU` = `HudSnapshot.human` (new; the human's fraction), `NEUTRAL` = the
fraction the palette paints neutral.
Placement: on desktop beside the pointer, 16 px off it, opening toward the window's larger half on each axis
(so it is always on screen, at least 8 px in); a touch in the desktop layout puts it 48 px above the finger. On
phones it is docked: portrait centred 12 px above the hint chip (which is above the undo + END TURN row and the
tray), landscape at the tray's left edge 12 px above it (the landscape hint is at the top), and with a sheet
open centred 12 px above the sheet. It is `Pickable::IGNORE` and has no `Hovered`, so it never blocks or gates the
board; `GlobalZIndex(6)` (above the sheet, under the menu panel and the overlay). It hides while the game is
over. Position writes compare first (the H8/Task 5 change-guard rule), pinned by
`hud_sync_leaves_unchanged_widgets_unchanged`.

### H12. The win / lose overlay
`hud/gameover.rs`, M4 Task 6. Not on the canvas (asset-spec "Not yet specified: … victory screens"), so built
from the brief and the tokens: a full-window dim `#07090D` at CSS 70 %, the title `VICTORY` / `DEFEAT` in
Michroma 30 with +0.14em (the canvas sheet titles' tracking), 32 px above a row of two buttons 12 apart: RETRY
in the filled accent of END TURN (`#031317` Michroma 12 +0.2em label; it is the one action) and NEXT as glass at
40 % (`InteractionDisabled` until level select, M6), both button height 64 / phone 56, radius 16, min width 148,
32 px side padding. Choices raised with Cam: the accent RETRY, the glass NEXT, the title tracking.
The dim's alpha is matched to CSS over a white backdrop (`theme::overlay_dim()`, ≈ 0.92 linear), as the sheet
fill is (H9): a raw 0.70 in linear blending let bright tiles and END TURN through at about twice the CSS
strength; matched over white, mid and dark tiles come out a few sRGB steps darker than CSS. The NEXT label uses
`css_tint` at 40 % for the same reason.
Input: the overlay is `GlobalZIndex(20)` (above the sheet 5, hex info 6, menu panel 10). Its root carries
`Hovered` and no `Pickable`, so bevy_ui's picking stops at it (a node without `Pickable` blocks lower hits): no
HUD button under it gets a press or hover, and `camera::pointer_over_ui` counts every pointer over it, so no board
tap, pan, pinch, wheel zoom, hover info or long-press starts. HUD buttons have no `TabIndex`, so none can take
keyboard focus. Keys are refused game-side (I9). Seen natively: an injected touch on NEXT sent nothing, a touch
on the human's capital under the dim left the selection empty, RETRY logged `ui: button RETRY`, `ui: Restart`
and a fresh round 0 (`TURN 01`) of the real level 1.
`ANTIYOY_STATUS=won|lost` (native, `main.rs`) reaches the overlay through real state: level 1 is loaded with every
rival (won) or human (lost) hex turned neutral and stripped of buildings and units before the loader detects
provinces, then the first END TURN goes through `UiCommand` and core's end-of-turn check decides the result.
RETRY rebuilds the unmodified level.
**Decided** (2026-10-31, Cam): the accent RETRY, the glass NEXT at 40 % (M6 enables it) and the title tracking stand.

### H13. The HUD stays in Bevy UI (MVP-2, decided by Cam 2026-10-31)
From the M4 HUD report (`docs/roadmap.md`): every interaction the MVP needs works in all three layouts and won
level 1 through HUD taps alone; the misses (no backdrop blur, no group opacity or inset shadow, linear-light
blending, hover for the mouse only) are cosmetic and each has a workaround (H1, H4, H9, H12). The cost is bytes
and seconds, and it is met by the M4b trims (font subsets, bundles without tonemapping lookup tables, brotli
sidecars) rather than a pivot. Cam's condition: if M4b leaves either backend outside its ceiling, the pivot is
reconsidered with those numbers before M5. The HTML-overlay variants in the M7 plan no longer apply.

### I10. Autosave and resume (M4 Task 7, controller decisions)
The whole core `State` plus level and human is saved (`SaveGame`, version 2 since M6) under `antiyoy.save` after any `UiCommand` that
changed `GameRes::version` (END TURN included), and once more when the rivals are done (the human's turn starts or the game
ends); the paced AI steps themselves never save (M5, A9). Any `UiCommand` handled during the rivals' turn, even a refused E
press, Cancel or Menu, does write a save mid-turn, because the paced steps moved `version` past `sync.saved`; that is harmless.
A save taken during the rivals' turns resumes with the rivals moving and re-plans that turn deterministically from the saved state. `Restart` removes the key. Stores
that fail (quota, private mode, disk) log once and never panic; an unreadable or other-version save logs
`save: ignoring unreadable save` once and starts fresh (it is overwritten by the first command).
A resume starts with a fresh `UndoStack` (R17 already clears undo at end turn; mid-turn undo is lost on reload), a fresh
`Selection`, and the AI re-seeded from `SEED`, so rival moves after a reload differ from an uninterrupted game.
Dev sessions neither resume nor write nor remove a save, so they can never clobber or load a real one: those that replace the
level state (`ANTIYOY_SHOWCASE`, `ANTIYOY_STATUS`) and, since the M4 final review, those that script a screenshot, selection,
placement or camera (`ANTIYOY_SCREENSHOT`, `ANTIYOY_SELECT`, `ANTIYOY_PLACE`, `ANTIYOY_LOOK`; set at all counts). They start from
the bundled level. Platform emulation (`ANTIYOY_SIZE`, `_PHONE`, `_DPR`, `_SAFE_AREA`, `_REDUCED_MOTION`, `_PROBE`) does not count.
`crates/game/tests/fixtures/save-v2.json` (level 37 after two END TURNs, written by `encode`) must keep decoding, so a serde
change to `State` fails CI until `SAVE_VERSION` is bumped with a migration (or the break is deliberate).
**Version 2** (M6 Task 4, design decision 5): `level` is now a campaign number (C1), and a version-1 save's level 1 was the
TS port's board, which is campaign 37 (C4), so version-1 saves are refused like any other version (`save: ignoring unreadable
save`, a fresh start) rather than migrated; `save-v1.json` is replaced by `save-v2.json`. A finished game is no longer saved
(I12). Since M6 `decode`'s `invariants::check` is also safe on a state with province hexes off the board: core reports them
(`model: … is off the board`) instead of panicking, a second line behind the decoder.

### I11. Esc and keys under the menu (M4 final review)
Esc with the menu open sends `Menu(false)` and nothing else: it closes the menu and leaves a placement, the sheet and the
selection as they were; the next Esc cancels as in I3. While the menu is open every other key (E, Z, 1–4, T, F) does nothing,
so nothing plays under the panel (`camera::key_commands`). The review asked for `Cancel` itself to close the menu first; it is
done at the key instead because the phone sheet's CANCEL button also sends `Cancel`, and with the menu open that tap must
still close the sheet. Board taps and HUD buttons beside the dropdown keep working (the menu is not modal, H5).

### I12. Campaign progress, unlocks and the abandon panel (M6 Task 4, ruling R6)
**Progress** is stored apart from the game save, under `antiyoy.progress` (`{ "version": 1, "completed": [n, …] }`, sorted,
each once; `crates/game/src/progress.rs`). Missing, unreadable or another version reads as nothing completed. It is loaded
at launch in every session; only an enabled `SaveSync` writes it, so dev sessions (I10) never record a win.
**Unlocks** follow Java's `CampaignProgressManager.isLevelLocked`: a level is open when it is its tier's first (1, 5, 11, 32;
C1), is completed, or the level before it in campaign order is completed. Locked cells cannot be tapped; a deep link
(`?level=`, `ANTIYOY_LEVEL`) ignores locks. Cells read completed (progress has it, even if a replay of it is saved), in
progress (the save's level), unlocked or locked, in that order.
**The end of a game**: when the status turns Won, `board::autosave` marks the level complete and writes the progress, and
for Won or Lost it removes the game save; this runs in the same frame, before the snapshot, so both are on disk before the
overlay shows. CONTINUE therefore never reopens a finished game, QUIT TO LEVELS after one leaves no save, and NEXT (enabled
only after a win) starts the next level with nothing to ask about.
**Starting a level** from the level select (`screens::screen_command`):
- no save: the level starts fresh at once;
- the save is that level's: it resumes (ruling R6, overruling the brief's "start fresh without asking": the in-progress cell
  reads as "continue", a fresh start there would throw a game away on a mis-tap, and RESTART in the menu starts over);
- the save is another level's: nothing starts and the abandon panel asks (`ConfirmAbandon` → `HudSnapshot.confirm_abandon`,
  shown on the level select only). ABANDON (`Abandon(n)`) removes the save and starts `n` fresh; KEEP PLAYING resumes the
  saved level. Every other screen command (BACK included) closes the question; it is not remembered.
Pinned by `the_saved_levels_cell_resumes_it`, `another_levels_cell_asks_before_abandoning_the_save`,
`the_abandon_panel_shows_until_answered`, `a_win_completes_the_level_and_drops_the_save`, `a_finished_game_leaves_no_save`
and the `progress` tests.

## AI

The heuristic AI (`crates/ai/src/heuristic/`, M5) ports the Java Generic chain (`android/core/src/yio/tro/antiyoy/ai/`:
`AiEasyGeneric` … `AiBalancerGenericRules`) over core. Fidelity to Java is the goal, Java's dead code is not; where core's
rules differ from Java, core wins and the difference is listed here.

### A1. Plan the whole turn on a scratch state, hand it out one command at a time
`HeuristicAi` plans once per `(round, current_turn)`: the brain runs Java's `makeMove` against a clone of the state
(`Cx`, every command applied there through core), and the commands it applied become the plan, capped at 400 plus
END TURN (`MAX_STEPS`; `exec` refuses past the cap, so every brain loop ends). `next_command` replays the plan and re-checks
each command with core's `check` against the real state; a command that is no longer legal is dropped (`skipped`) and the
turn ends instead. Randomness comes from the AI's own `GameRng`: each turn's plan is seeded with `seed ^ (round << 8) ^
fraction`, where `seed` is what the AI was built with, so a seed replays the same game. In the game, `GameRes.ais` holds one
AI per fraction, built with `make_ai(difficulty, fraction, SEED ^ (fraction << 16))` (the simulation's shape; a plain
`SEED ^ fraction` would cancel the plan's own `^ fraction` and give every rival the same stream). The human's slot is never
asked; `Restart` and a resume rebuild them (a resume re-seeds, as I10 says).

### A2. Legality comes from core, not from Java
The AI never re-implements a rule: targets, moves and purchases come from core (`legal_moves`, `check`, `apply` on the
scratch state). Where that differs from Java:
- Core's attack check ignores the attacking unit itself (R16; Java's move zone did not), so a few hexes Java would not
  attack are attackable here, and vice versa.
- Purchases follow R5: inside the province, or `BuyUnitAttack` onto an adjacent hex of another fraction, **neutral
  included** (Java `findAttackableHexes` = `fraction != own`; level 1 is mostly neutral land), and core checks the money
  where Java's move zone does not.
- A purchase that captures can unite provinces. Java keeps spending the stale buying province (its money counted
  twice); the port re-finds the province through an anchor hex after every capture, so it spends the united money once.
- Java's `checkToKillRedundantUnits` walks every player's provinces; core only lets the current fraction buy, so the port
  walks the AI's own. Purchase helpers report success only when core applied the purchase (Java returns true after a
  failed `buildUnit`).
- `isInProvince` (perimeter checks) is Java's literally: a hex beside an active hex of its own fraction, **neutral
  included**, so a border facing open neutral land counts as perimeter.

### A3. Iteration order
Provinces are visited in `state.provinces` order through a snapshot of one anchor hex each, taken when the pass
starts: core's capture moves the capturing province to the end of the list (Java keeps it in place), and walking indices
would skip provinces. Each live own province is visited once; one absorbed by a province already visited is not visited again.
Not a once-only guarantee for spending: if province B captures into the already-processed A, the merged province gets a
second spend/merge pass (Java can do the same). Hexes are walked sorted (`Coord` order): ready units, merge targets, palms
and ties in `most_attractive_hex` take the first in that order, where Java walks a province's `hexList` in reverse
insertion order or the move zone in BFS order. Neighbours go in core's `Dir` order (N, NE, SE, S, SW, NW), not checked
against Java's `getAdjacentHex(i)`. `findGoodHexForFarm` makes one draw over the good hexes instead of Java's rejection
sampling (same distribution, different RNG use).

### A4. Master plays the Balancer brain
`make_ai(Master)` returns the Balancer until `AiMaster` is ported (no bundled level uses Master yet).

### A5. Java's dead code is not ported
Never called in Java, so skipped: `hasSafePathToTown`, `predictDefenseLossWithoutUnit`, `checkToSwapUnitForTower`,
`hexHasFriendlyBuildingNearby` and the commented variant of `provinceHasEnoughIncomeForUnit`. Expert's
`findMostAttractiveHex` override is not re-ported either: without its commented "special fix" block it is the base's. Balancer's
`tryToReinforceUnits` is ported but never fires, as in Java: `unitHasToBeReinforced` needs a hex of another fraction in the
move zone and an empty `findAttackableHexes` over the same zone, the same predicate (`AiBalancerGenericRules.java`
266–284, 340). Kept Java-literal; reinforcing stuck peasants would invent a rule. **Flagged to Cam.**

### A6. Java quirks kept literally
- Balancer `unitsNearby` counts adjacent own hexes holding a unit *and* a tower, which cannot happen, so it is always 0.
- `predictDefenseGainWithUnit(hex, unit)` subtracts the target hex's defence but walks the neighbours of the unit's
  *current* hex, with defence numbers that include the unit itself.
- Balancer `isOkToBuildNewFarm` uses Java's integer halving (`ours < theirs / 2`): with ours 2 and theirs 5 it builds.
- Balancer allure: +5 for a target beside the AI's **own** town (`adjHex.sameFraction(fraction)`), not an enemy town.
- `cleanSomePalms` / `cleanSomeTrees` report success once a target is found, whatever the move did;
  `enemyHexesNear` counts neutral land, `friendlyHexesNear` does not.
- The plan's hand arithmetic slipped twice (a tower-gain example and an affordability example); the tests pin Java's
  formulas, not the slips.

### A7. Diplomacy is dropped
The Generic ruleset has no diplomacy, so `isAllowedToBuildNewUnit`, the build limit and the diplomacy test in
`canAiAffordUnit` are not ported (they always pass without it).

### A8. Expert's idle units march one step toward a random perimeter hex
Expert `moveAfkUnit` picks a random perimeter hex of the province and moves one `march_step` toward it (the farthest
reachable hex on the BFS toward it). When the march leaves the unit where it was it falls back to the base random move, and
with no perimeter hex it does nothing (Java). In every brain's `moveAfkUnits` a unit whose hex has no province is skipped
(Java dereferences it without a null check).

### A9. Rival pacing (M5 Task 6)
END TURN no longer plays the rivals inside `handle_ui`. `board::step_rivals` (Update, after `apply_ui_commands`) plays the
current rival's next command each time its step clock falls `AI_STEP` = 0.12 s behind the frame time, bumps `version` (the
board redraws each step) and keeps frames coming while the rivals move. The clock starts at END TURN and advances by exactly
0.12 s per command, so frame timing does not stretch the cadence (at 60 fps each step would otherwise land on the 8th
frame, 0.133 s), but it never lags more than one step behind: after a stall at most one extra command follows. After `AI_PACED_COMMANDS` = 20 commands in one rival
turn the rest of that turn plays at once (60 in the plan; Cam set 20 on 2026-10-31 after the Easy measurements below, so a
rival shows at most 2.4 s of moves); 500 commands per rival turn is the hard stop. `Platform.ai_instant`
(`ANTIYOY_AI_INSTANT=1`, `?ai=instant`, always in `check.mjs`) plays every rival turn at once. While the rivals move,
`Command`, `Undo`, `Tray` and `Strength` are refused (E would otherwise end the rival's turn). When the human's turn starts
(core's `TurnStarted` for the human, on either path) the unit, province, placement and sheet are dropped (I4). The
difficulty is the level's (level 1: easy) unless `ANTIYOY_AI=<name>` / `?ai=<name>` overrides it. On level 1 the default rivals (Easy)
play a median of 22–26 commands per rival turn (max 44–51); with the cap at 20 the human waits a mean of 4.2–4.3 s per round
(max 4.87 s; with 60 it was 5.7–6.1 s, max 9.73 s). Normal and Balancer play a median of 5–9 commands (max 23), mean wait
1.25–2.39 s, max 4.12 s; the cap only trims Balancer's longest turns. Reduced motion does not change pacing: the steps are discrete board updates with
no motion tween. `docs/roadmap.md`, M5 notes.

## Campaign

The authored Java campaign (`android/core/src/yio/tro/antiyoy/gameplay/campaign/`), converted by
`cargo run -p antiyoy-levels --bin convert-campaign -- android/core/src/yio/tro/antiyoy/gameplay/campaign crates/levels/data/campaign`
into `crates/levels/data/campaign/NNN.json` plus `manifest.json` (committed) and embedded minified by `crates/levels/build.rs` (M6).

### C1. Numbering, tiers and translation (M6 Task 2)
The levels come from `LevelPackOne` (only Java 71–80, checked first as `CampaignLevelFactory` does) and `LevelPack2` …
`LevelPack24`: 121 authored levels (85 legacy, 36 level code; 82 and 33 of them ship). The tutorial (Java 0) and the indices
with no authored string (Java builds those with a predictable random generator) are not converted. The included levels are
numbered 1…N in Java-index order: Java 3 is level 1, Java 71 is 37, Java 155 is the last (115). Tiers are Java's index
ranges (`CampaignLevelFactory`: Easy below 9, Normal 9–23, Hard 24–59, Expert from 60), so the first included level of each
tier is 1, 5, 11 and 32 (Java 3, 11, 24, 60). Coordinates are moved into a tight box (`i1`, `i2` from 0; `width` =
max `i1` + 1, `height` = max `i2` + 1). Each file is `name` "Level N", `description` "Antiyoy campaign level <java index>",
the header's difficulty and fraction count (Java 71 says 7 fractions though only 0–2 hold land; core's turn order skips a
fraction without a province), and `source` (`javaIndex`, `encoding`, `notes`: level-code `map_name`s, `real_money_ignored`,
`money_mismatch`). Names are never shown (numbers only). The manifest lists every level, excluded ones with `excluded` and
no `number` / `file`. Embedded, the campaign is about 1.4 MB of minified JSON (about 65 KB brotli); Task 5 measures it in
the bundles.

### C2. Starting money per encoding, and the code overrides (M6 Task 2)
`load_level` gives each `ProvinceStart { i1, i2, money }` to the province holding that hex after `new_state` (no province
there: ignored, e.g. the `ANTIYOY_STATUS` dev setup). A same-fraction group of one hex gets no `ProvinceStart`: core forms no
province from one hex (as Java's `detectProvinces`, which needs two).
- **Legacy**: every hex token carries a money value, and the province starts with what Java plays (fix round 1; this
  replaces the plan's "town's token" rule, the planning session's call for fidelity under the global constraint).
  Java's legacy campaign path (`LoadingManager.startGame` → `createLegacyCustomCampaignLevel` →
  `GameSaver.beginRecreation` → `recreateMap`) adds each hex through a fresh `activeHexes.listIterator().add(hex)`
  (`GameSaver.java` 161, 178), so at the head: `activeHexes` is in reverse token order. `detectProvinces`
  (`FieldManager.java` 366–386) walks that list and seeds each province's flood fill from its first unflagged hex, which
  `propagateHex` puts at `hexList.get(0)`; `recreateMap` (`GameSaver.java` 194–203) then sets `province.money` from that
  hex. So a province gets the token of its hex written by the *latest* token (a hex written twice counts at its later
  token). Nothing later in the load re-detects provinces or sets money before `onLevelLoaded`'s `setProvinceMoney`
  (`createLegacyCustomCampaignLevel` only adds `detectRules`; `endCreation` and `GameController.onEndCreation` touch no
  money; the other `detectProvinces` callers are other load types). Where a province's tokens agree (all but two) the rule
  makes no difference; where they disagree the converter records `money_mismatch at (i1,i2): M from Java's seed hex (s1,s2),
  the last token; town T; tokens …`: **Java 90 (level 56)**, the province at (15,10): town 100, tokens 10/80/100, it
  starts at **80** as in Java; **Java 98 (level 64)**, at (0,18): town 250, seed 10, then `setProvinceMoney(7, 21, 500)`
  sets that very province to 500, in Java and here.
- **Level code**: Java's campaign path (`AbstractLevelPack.createLevel`) applies neither `real_money` nor the `provinces`
  section, so every province starts at `STARTING_MONEY`; the 544 authored province entries (names and money) are dropped.
- **Code overrides**: the nine `setProvinceMoney` calls in `LevelPack4/5/6.onLevelLoaded` (`java::code_overrides`, Java field
  coordinates) replace that province's money; they run only on the legacy path, and all nine levels are legacy.
  `java::parse_level` applies them (and the forced fog, C3) itself; the converter never re-applies them and exits non-zero
  if one misses its province (`override_missed`; none does).

### C3. Exclusions (M6 Task 2) ⚠ conflict
Excluded with the reason in the manifest, never dropped silently:
- fog of war: Java 100 and 108 (`applySpecialParameters` in `LevelPack4/6` forces it; legacy path only); no level-code
  level sets fog in `editor_info`;
- a goal other than destroying everyone: Java 133 (`goal:destroy_target_kingdom`); diplomacy: none;
- failing validation: every level is loaded with its number as the seed (C5), started, and must pass `invariants::check`,
  still be playing, give fraction 0 a province with a town and have two or more fractions. **Java 107** (six towers on
  lone hexes), **148** and **151** (farms on lone hexes) fail `OrphanHex`. Java keeps buildings on a lone hex (it only treats
  units there specially, `GameController`), while `provinces.allium` `OrphanHex` destroys them. So 115 levels ship, not the
  118 the plan expected (all three are Expert tier, after Java 71, so levels 1–37 and the tier firsts are unaffected).
  **Raised with Cam**: keep them out (now), or have the converter strip the lone buildings per `OrphanHex` (spec over Java;
  118 ship, three levels altered), or let core accept them (a core change).

### C4. Level 1 is replaced by the converted Java 71, campaign 37 (M6 Task 2)
The TS port's `level-1.json` was Java 71: the converted level has the same 223 hexes at the same coordinates with the same
fractions, objects and units (`tests/campaign.rs` keeps the old file as a fixture and compares). Its header differs from
what the TS port wrote: 7 fractions (TS: 3) and **Balancer** (TS: easy), so the dev map's rivals now play Balancer
unless `ANTIYOY_AI` / `?ai=` says otherwise (A9's "level 1: easy" measurements were taken on the old header).
`board::LEVEL` is 37; `data/level-1.json` is gone and `bundled(1)` is Java 3. The pre-M6 save fixture still decodes
(level 1 exists); Task 4 bumps `SAVE_VERSION` and re-records it.

### C5. A level's seed is its campaign number (M6 Task 2, the builder's call)
`load_level(data, n)` for level `n`, and `board::seed_for(n) = n` replaces the constant `SEED` (1): capitals placed by
`place_capital` and the AI streams (A1, I10: "`SEED`" there now reads `seed_for(level)`) differ per level but replay the
same for the same level.
