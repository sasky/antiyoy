# Roadmap

Living tracker for the Rust/Bevy rebuild. The design behind it is
`docs/superpowers/specs/2026-10-30-mvp-roadmap-design.md`; each milestone gets a plan
in `docs/superpowers/plans/` when it starts. Update this file at the end of every
milestone. Last updated 2026-11-01, M6 done.

## Milestones

| # | Milestone | Status | Commit |
|---|---|---|---|
| M0 | Workspace, PWA pipeline, docs | done | `8d423e6` |
| M1 | Core rules engine, levels, random AI, simulation | done | `bc1c2c6` |
| M2 | Level 1 on the web: board, Light Tents, unit states, PWA | done | `471e6e4` |
| — | TypeScript port removed; specs moved to `specs/` | done | `de2f573` |
| — | Blender assets: all 25 models | done | `d364117` |
| M3 | Real models, DPR cap, floor grid, size and load numbers | done | `75288e5` |
| M4 | Playable loop: buy-as-attack rule, Bevy UI HUD, recruit and build, autosave | done | `e9514a4` |
| M4b | Budget trims: font subsets, bundles without tonemapping LUTs, asset sidecars, `all_in` size line | done | `d0ba5e0` |
| M5 | Heuristic AI (Java Generic chain: Easy, Normal, Hard, Expert, Balancer) | done | `ff9fccd` |
| M6 | Campaign: level converter, menus, progress | done | `1b4532c` |
| M7 | Polish and performance | not started | |
| M8 | Ship on sasky.nz (Astro/Netlify) under /antiyoy/ | not started | |

## Plans

| Milestone | Plan |
|---|---|
| M3 | `docs/superpowers/plans/2026-10-31-m3-models-dpr-floor-grid.md` |
| M4 | `docs/superpowers/plans/2026-10-31-m4-playable-loop.md` |
| M4b | `docs/superpowers/plans/2026-10-31-m4b-budget-trims.md` |
| M5 | `docs/superpowers/plans/2026-10-31-m5-heuristic-ai.md` |
| M6 | `docs/superpowers/plans/2026-10-31-m6-campaign.md` (refreshed 2026-11-01 at the start: seven decisions, the approved screen mockup `docs/superpowers/specs/2026-11-01-m6-screens-mockup.html`, drift fixes after M4b and M5) |
| M7 | `docs/superpowers/plans/2026-10-31-m7-polish-performance.md` (Bevy UI stays, so its HTML-overlay notes do not apply; Task 5's LUT trial is done in M4b) |
| M8 | `docs/superpowers/plans/2026-10-31-m8-ship.md` |

## Budget (set in M3)

| Measure | Value | Budget |
|---|---|---|
| wasm raw / brotli, WebGPU bundle | 15,431,035 / 3,354,825 B (14.72 / 3.20 MB) | in first-load |
| wasm raw / brotli, WebGL2 bundle | 17,013,622 / 3,824,742 B (16.23 / 3.65 MB) | in first-load |
| first-load bytes | WebGPU 3,744,844 B (3.57 MB), WebGL2 4,208,757 B (4.01 MB) | ≤ 4.46 MB / ≤ 5.02 MB (1.25 ×, confirmed) |
| time to first frame, phone emulation, Fast 4G | WebGPU 7.35 s, WebGL2 8.26 s² (headless Chrome¹) | ≤ 10 s on either backend (confirmed) |
| AI turn, level 1, release native | max 2.8 ms, mean 0.82 ms (Balancer, 50 turns) | < 100 ms (confirmed) |

Measured 2026-10-31 on build `20261030215614-c60962b` with `pwa/sizes.sh` and `pwa/check.mjs`
(`THROTTLE=fast4g`, service workers blocked, so a true first load). "Raw" is the shipped wasm after
wasm-opt; MB = MiB. First-load = shell + JS glue + wasm.br + 25 .glb (272,356 B); the measured WebGPU
transfer was 3,749,847 B. ¹ Headless Chrome on the Mac may use a software GPU path, so the frame time
is indicative; at Fast 4G it is dominated by the 3.35 MB wasm download (≈ 6.7 s). ² WebGL2: a single run
(WebGPU: two runs, 7,345 and 7,328 ms). The numbers come from build `20261030215614-c60962b` (the build id in `pwa/dist/build.js` at measurement), re-measured after the fix round with < 0.04 % size change.

### M4b (2026-10-31)

| Measure | WebGPU | WebGL2 | Budget |
|---|---|---|---|
| wasm raw / brotli | 19,995,078 / 3,849,762 B (19.07 / 3.67 MB) | 21,574,142 / 4,319,172 B (20.57 / 4.12 MB) | in first-load |
| first_load (a model counts its `.br`) | 4,017,402 B (3.83 MB) | 4,480,793 B (4.27 MB) | ≤ 4,681,055 B / ≤ 5,260,946 B: **met** |
| first_load, M3 definition (raw `.glb`, +224,784 B) | 4,242,186 B (4.05 MB) | 4,705,577 B (4.49 MB) | **met**, 438,869 B / 555,369 B under |
| all_in (first_load + fonts br + @3x icons) | 4,107,462 B (3.91 MB) | 4,570,853 B (4.35 MB) | — |
| transferBytes, phone, Fast 4G | 4,110,028 B | 4,573,419 B | within 0.2 % of all_in (see below) |
| time to first frame, phone, Fast 4G, three runs | 8.39 s (8,385–8,392 ms) | 9.27–9.29 s (9,271–9,288 ms) | ≤ 10 s: **met** |

Build `20261031052541-9ac2f6a` (`pwa/sizes.sh`; `THROTTLE=fast4g node pwa/check.mjs`, service workers blocked,
`errors: []` on every run, 25 glb loaded). Before M4b (build `20261031042551`, M3 definition): WebGPU 4,794,463 B and
9.5 s, WebGL2 5,262,401 B and 10.4 s. Both ceilings pass under both definitions of `first_load`; Cam's ceilings
were set on the M3 definition (raw models), the new definition is smaller by the 224,784 B the sidecars save.
`all_in` is 0.06 % from `transferBytes` against the @3x set the report counts; the phone viewport (devicePixelRatio 1)
fetches the @2x set (10,696 B against 14,722 B), so against @2x the difference is 0.16 % (WebGPU) and 0.14 % (WebGL2).

- Fonts: subsets of Michroma and Saira, 150 KB raw served as 75,338 B brotli; the full fonts were 206,581 B brotli, so
  −131,243 B (raw 548,044 → 149,912 B, −398,132 B; served uncompressed before M4b).
- Tonemapping LUTs behind the opt-in `luts` feature (decisions D4): measured at HEAD, WebGPU, with and without
  `luts` through the same wasm-bindgen, wasm-opt and brotli -q 11 steps as `build.sh`: wasm 4,403,794 → 3,847,582 B
  brotli (**−556,212 B**), raw 20,765,138 → 19,995,056 B (−770,082 B). That accounts for the whole `first_load` drop
  against build `20261031042551` (WebGPU −552,277 B, M3 definition). The table's 3,849,762 B differs from 3,847,582 B
  only by the build id string baked into the wasm (the A/B used `ab`). WebGL2 was not A/B-ed; its `first_load`
  fell 556,824 B.
- Model sidecars: 25 glb 272,356 B raw → 47,572 B brotli, −224,784 B (fonts and models both carry `.br` sidecars
  written by `build.sh`, served by `serve.py` and any host that honours the sidecars; `deploy.sh` drops them. M8 Task 2 checks whether Netlify compresses glb/ttf; if it does not, the M3-definition (raw glb) row is the production figure, still under both ceilings).

**Budget** (confirmed by Cam 2026-10-31): first-load bytes ≤ 1.25 × measured (WebGPU 4,681,055 B,
WebGL2 5,260,946 B); time to first frame ≤ 10 s on either backend in phone emulation at Fast 4G, one
ceiling rather than a ratio so a slow baseline cannot bless itself. The wait is download-bound, so the
mitigation is a loader progress bar (M8 plan, Task 1); M7 checks the numbers again after the HUD, AI and
campaign land.

**Measure** (Cam, 2026-10-31): from M4b on, `pwa/sizes.sh` prints one line per bundle with the columns `first_load` (shell +
JS glue + wasm.br + models), which is what the byte ceilings apply to, like for like with M3, and `all_in`, which adds the HUD fonts
and icons, everything the first frame waits for and is what the 10 s ceiling judges together with `check.mjs`'s
`transferBytes`.

### M6 notes (2026-11-01)

| Measure | WebGPU | WebGL2 | Budget |
|---|---|---|---|
| wasm raw / brotli | 21,425,831 / 3,967,446 B (20.43 / 3.78 MB) | 23,003,906 / 4,439,030 B (21.94 / 4.23 MB) | in first-load |
| first_load (a model counts its `.br`) | 4,135,086 B (3.94 MB) | 4,600,651 B (4.39 MB) | ≤ 4,681,055 B / ≤ 5,260,946 B: **met**, 545,969 B / 660,295 B under |
| first_load, M3 definition (raw `.glb`, +224,784 B) | 4,359,870 B (4.16 MB) | 4,825,435 B (4.60 MB) | **met**, 321,185 B / 435,511 B under |
| all_in (first_load + fonts br + @3x icons) | 4,225,146 B (4.03 MB) | 4,690,711 B (4.47 MB) | none |
| delta vs M4b, first_load = wasm_br = all_in | +117,684 B (+2.9 %) | +119,858 B (+2.8 %) | none |
| wasm raw delta vs M4b | +1,430,753 B | +1,429,764 B | none |

Levels embedded (decisions D5). Build `20261031235956-28527d1` (`pwa/build.sh`, `pwa/sizes.sh`; HEAD at Task 4, 115 levels).
The whole delta is wasm: the first_load and all_in deltas equal the wasm_br deltas to the byte (shell, glue, models, fonts and icons did not move). The wasm delta covers the 115 embedded levels (about 65 KB brotli,
Task 2's estimate) and the Task 3 and 4 menu, level-select and progress code (M5's AI and the HUD work since M4b are also in
it); this build was not split further, since both ceilings hold with room.

**Campaign.** 118 levels ship (Java's campaign converted, decisions C1–C5). Java 107, 148 and 151, first excluded for
`OrphanHex`, came back in Task 7 on Cam's C3 call (follow Java: buildings on lone hexes stay unless a split creates the lone
hex, R20) as levels 72, 111 and 114; Java 109 … 155 moved up by one to three (73–118), levels 1–71 did not move. The size
and first-frame measurements in these notes were taken with 115 and were not re-run. Each level plays its own header
difficulty, as Java does.

**Time to first frame** (Task 6; phone 390×844, `THROTTLE=fast4g`, service workers blocked, `errors: []` every run, 25 glb;
default build `20261101001432-ddefb7f`; three runs per backend and page with `PAGES`):

| Page | WebGPU | WebGL2 | transferBytes (WebGPU / WebGL2) | Budget |
|---|---|---|---|---|
| `?level=37` (the game; like-for-like with M4b) | 8.59–8.61 s (8,609 / 8,593 / 8,608 ms) | 9.53–9.57 s (9,544 / 9,565 / 9,527 ms) | 4,227,543 / 4,692,728 B | ≤ 10 s: **met** |
| the root (title) | 8.56–8.62 s (8,562 / 8,564 / 8,615 ms) | 9.51–9.54 s (9,544 / 9,533 / 9,514 ms) | 4,215,693 / 4,680,878 B | ≤ 10 s: **met** |

Against M4b (WebGPU 8.39 s, WebGL2 9.27–9.29 s) both backends are about 0.2–0.3 s slower, in line with the +118–120 KB of
wasm at 4 Mbit/s. WebGL2 keeps about 0.45 s under the ceiling, so M7 has little room to add to the WebGL2 download. The title
transfers 11,850 B less than the game (it fetches no HUD icons); its first frame is no faster, because the wasm download
dominates. The default `check.mjs` run (no throttling) is clean on both backends × desktop/phone × title/level: `errors: []`,
25 glb, target = viewport, HUD layouts as expected (desktop, phone-portrait → phone-landscape after the rotate).

**Scripted runs** (`pwa/tools/play.mjs`, probe build `20261101002604-ddefb7f`, desktop 1440×900, WebGPU, taps only):
- Level 37 (the M4 acceptance board), `?level=37&ai=easy`, paced rivals: **won** after 22 END TURNs (final round 21,
  161 attacks by move, 51 purchase attacks, one tower); the round-2 reload opened the title, CONTINUE resumed it
  (`save: resumed level 37`, same board). `?ai=easy` is ruling 7: the board's own header is now Balancer (C4), but the M4
  acceptance and the M5 runs played it against Random and Easy (and Normal) rivals, so this run stays like-for-like with
  them; M5 already recorded a loss on this board against Balancer.
- Campaign levels 1–5 (`CAMPAIGN=1-5`, then `CAMPAIGN=5-5`), each at its own header difficulty, rivals `?ai=instant`.
  Fresh storage, the root: the title offered CAMPAIGN only, the level select showed `0 / 115` with the tier firsts
  open. Cell 1, then per level: a reload at round 2 (title → CONTINUE → same board), play to the end, NEXT on the
  VICTORY overlay (started the next level in place), a reload (no save, so CAMPAIGN only), the level select (screenshot),
  a tap on the locked cell two ahead (nothing started) and a tap on the next cell (started it).

  | Level (Java) | Size | Rivals | Outcome | Feel |
  |---|---|---|---|---|
  | 1 (3) | 112 hexes, 14×17, 7 fractions (2 rivals on the board) | Easy | **won**, round 19 (20 END TURNs) | open map with lots of neutral land (63 hexes at the start); a steady push, one rival collapses around round 14 |
  | 2 (5) | 100 hexes, 17×22, 1 rival on the board | Easy | **won**, round 17 (18 END TURNs) | the rival starts with 42 hexes to the player's 8, but sits still; a straightforward sweep |
  | 3 (6) | 126 hexes, 16×23, 1 rival | Easy | **won**, round 24 (25 END TURNs) | 95 neutral hexes at the start; a race for land, then the rival (50 hexes at its peak) falls |
  | 4 (8) | 70 hexes, 14×10, 4 rivals | Easy | **not won by the driver** (frozen behind towers from round 19, 4 rivals; still playing at the 80-round cap: round 80, player 23 hexes, rivals 17 / 9 / 11 / 10); hand play is Cam's (open actions) | a cramped map where every rival is covered by towers by round 3; the board froze from about round 19. The driver never clears trees on its own land, builds farms or saves for strength-3 units, so its income stays small (+12 a turn at round 4) and it cannot break the towers. A driver limit, not a game fault as far as the run shows; the game is deterministic, so a retry plays the same game, and none was made |
  | 5 (11) | 150 hexes, 20×23, 3 rivals | Normal | **won**, round 30 (31 END TURNs), in its own run from the level select (it is a tier first, open from the start) | the player starts with the largest share (54 hexes); a longer grind against three rivals |

  After each win the stored progress gained the level (`progress: level n complete`) and the level select after the
  reload showed it completed and the next one open: `1 / 115` … `3 / 115` with 2, 3, 4 unlocked in turn, and `1 / 115` with 6
  unlocked after level 5 (`pwa/dist-shots/m6/campaign/levels-after-{1,2,3}.png`, `campaign-5/levels-after-5.png`). Level 4's
  unfinished game stayed saved, so the phone level select (`levels-phone.png`, the same storage) shows 1–3 completed and 4 in
  progress. Since level 4 was not won, NEXT 4 → 5 and the unlock of 5 by completion were not exercised (5 is open anyway). `errors: []`
  in every run. Judging size, difficulty and feel by hand is Cam's (open actions).

**Final fixes** (after the whole-branch review and Task 7): `invariants::check` stops at a hex whose `coord` is not its
own cell (a tampered save panicked on load, `33a54ce`); NEXT acts only on a won game, so a double tap on a slow frame no
longer skips to a locked level; a tap on a lone building (R20, levels 72 and 111) selects nothing (regression test);
ProvincesSplit's `requires` reads the pre-capture provinces of `old_fraction`. Native screenshots of levels 72 (lone rival
towers with their Light Tents) and 111 (the human's lone farms) in `pwa/dist-shots/m6/level072.png`, `level111.png`.

**Carried to M7:**
- A LEVELS exit on the game-over overlay: today DEFEAT, and VICTORY on the last level, offer only RETRY, so leaving
  takes RETRY → MENU → QUIT TO LEVELS.
- Rebuild the title and the level select when `hud.save` / `hud.levels` change underneath them: a failed resume
  (`save: nothing to resume`) leaves CONTINUE, or the in-progress cell, visible until the screen is rebuilt.
- Merge the two `level_difficulty` functions: `board.rs` (~139) re-parses the level JSON (`bundled`) for the AI's
  `Difficulty`; `screens.rs` (~65) reads the manifest (`campaign()`); keep the manifest one and map it to the AI crate's
  type.

## Open decisions

- None open. The HUD pivot (MVP-2) was decided 2026-10-31: Bevy UI stays (`docs/decisions.md` H13; the M4 HUD
  report below).

**Open actions** (not decisions, as of 2026-11-01 after M6):
- Cam: the M6 hand-played sequence: from the title with fresh storage, CAMPAIGN → levels 1 to 5 in order (NEXT after
  each win, a reload in between), judging size, difficulty and feel against the scripted run in the M6 notes.
- Cam: check by hand that level 4 (Java 8) is winnable on Easy (the scripted driver froze behind its towers), and NEXT
  4 → 5 end to end (the scripted run never reached it), with the other hand-played checks.
- Install the allium CLI and run `allium check specs/provinces.allium` (R20 added a `for … where …: if …: ensures` block
  inside ProvincesSplit that no checker has parsed; the M6 final fixes also changed its `requires` guard to
  `Provinces.any(p => p.fraction = old_fraction and lost_hex in p.hexes)`).
- Cam: a hand-played win on desktop (`pwa/serve.sh`) and in Chrome phone emulation; the real notched-phone pass
  (V15) after the M8 deploy.
- Done 2026-10-31 on Cam's word: the four `CLAUDE.md` lines from the M4b plan's Task 3 (`sizes.sh` columns,
  `assets/fonts/subset.sh`, `--features luts` for `ANTIYOY_TONEMAP=agx|tony`, `uv` in Setup).
- `rust-bevy` was pushed through `f915ddd` on 2026-10-31 (after M4b). Push after each milestone (`git push` from
  Cam's prompt; the planning session cannot push).
- AI turn time (< 100 ms, Budget table): measured in M5 Task 5, see M5 notes.
- Cam: the M5 exit play-through by hand: a Normal win, and a real fight on Balancer.
- Done 2026-10-31 on Cam's word: the M5 `CLAUDE.md` lines (`ANTIYOY_AI`, `ANTIYOY_AI_INSTANT`, `?ai=`, the ladder
  and `pacing_report` commands, the debug-reduced simulation note, the `crates/ai` layout row).
- Settled 2026-10-31 by Cam: the rival pacing cap is `AI_PACED_COMMANDS` = 20 (was 60; `AI_STEP` stays 0.12 s), so a rival
  shows at most 2.4 s of moves. Easy (the default) now waits a mean 4.2–4.3 s per round, max 4.87 s (was 5.7–6.1 s, max 9.73 s).

Settled 2026-10-31 by Cam, all as recommended: the budget (above); floor grid lines in the tile gaps stay
(V8); the floating beacon, tip and crown stay as drawn (V10); the neutral tile top's +3 red is inside a new
±4 tolerance (V1). The five models no M3 frame showed (`tent_offline`, `tent_offline_fort`, `tent_crystal`,
`tent_crystal_fort`, `fx_attack_hex`) were seen in play on the web in M4 (below; no `ANTIYOY_SHOWCASE` fallback
was needed).

Settled 2026-10-31 by Cam from the M4 HUD report, all as recommended: Bevy UI stays (H13); the budget overage is
trimmed before M5 (M4b plan: font subsets, bundles without tonemapping LUTs, brotli sidecars) and `sizes.sh`
reports `first_load` and `all_in` (Budget, above); the sheet-versus-token differences stand as built (H2, H8, H9,
H12); the selection clears at the start of the human's turn as in Java (I4, M5); RESTART gets a tap-again
confirm (I8, M6); the hand-played wins and the real-phone pass are Cam's, the latter after the M8 deploy;
`rust-bevy` is pushed as a backup and merged at M8; the corrupt-save panic in `invariants::check` is hardened in
M6 Task 4 (field shape, off-board province hexes) and the M6 final fixes (a hex off its own cell).

## M4 HUD report (Bevy UI)

For the MVP-2 decision: keep the Bevy UI HUD or pivot to an HTML overlay. **Decided 2026-10-31 by Cam: Bevy UI
stays (`docs/decisions.md` H13).**
Everything below was built and measured on 2026-10-31 (plan Tasks 2–8; decisions H1–H12, I1–I10, V11–V16).

**Acceptance (Task 8).** Level 1 was won against `RandomAi` three times on the WebGPU web build, once per
layout, by a scripted Playwright driver (`pwa/tools/play.mjs`; CLAUDE.md, Commands) that only taps the board and the HUD (mouse on desktop 1440×900; CDP
touches, finger down 60 ms, in phone emulation 390×844 and 844×390). It reads positions from the dev probe
(decisions D3) and never calls the game. Each game ran 21–22 turns and exercised recruit (one peasant onto own
land), build a tower, buy-as-attack (49–50 purchases), moves and attacks (162), END TURN every turn, and closing
the tab mid-turn on turn 3 and reopening: `save: resumed level 1` and an identical board. Every game ended on
the VICTORY overlay (`pwa/dist-shots/m4/{desktop,phone,landscape}-end.png`; the landscape one is the overlay
shot Task 6 lacked). The three wins share the same seeded level and AI seed, and the driver is deterministic, so
they are one game played through three layouts rather than three different games. On phones every purchase went
through the UNIT button and the RECRUIT sheet's cards. A
hand-played win by a person is still Cam's to do; the scripted one plays like a player but is not one.
The five models M3 never showed were seen in play in a fourth, shorter desktop game by the same driver that
saved up for a fortress (zoom 1.6): `fx_attack_hex` on the targets of a
selected unit, `tent_crystal` / `tent_offline` on the tower the player builds next to rival land, and
`tent_crystal_fort` / `tent_offline_fort` on a fortress the player builds (`pwa/dist-shots/m4/model-*.png`).

**Matched the sheets**
- Placement of every widget on sheets 08 (desktop), 09 (phone portrait), 11 (phone landscape), 07 (strength
  picker) and 10 (bottom sheet): corners, rows, tray, picker, sheet with RECRUIT / BUILD tabs and 2×2 cards.
- The asset-spec tokens: radii 16/18/24/14/22/28 including top-only corners, sizes 64/56 and 48/44, touch targets
  ≥ 44, margins 32 and 16 + safe area (V15), accent `#8FF3FF`, END TURN text `#031317`.
- Type: Michroma and Saira at weights 400 and 600 (variable font), letter tracking (`LetterSpacing`, 0.1–0.22em
  as drawn), line height 1, U+2212. No text tracking or weight limit was found.
- END TURN: filled accent, glow (`BoxShadow`), the pulse on the shared 1.6 s clock (V13), the static
  reduced-motion outline; undo and END TURN disabled states.
- Tray states (selected, default, can't afford, disabled), the hint chip, hex info on hover and long-press, the
  win / lose overlay with RETRY, the menu with RESTART.
- Input: headless buttons (`Button`, `Activate`, `Pressed`, `InteractionDisabled`), layering (`GlobalZIndex`), a
  dim that blocks the HUD and the board, keyboard parity, and the HUD rebuilt on rotation with the selection, menu
  and an open sheet kept. `pwa/check.mjs` asserts the layout on both backends.

**Did not match**
- **No backdrop blur** (V12). Desktop glass is the bare 4.5 % fill, so towers and lit tiles stay sharp behind chips
  (the funds chip over a rival tent in `phone-play.png`). Text panels (menu, hex info) use the dark phone fill
  everywhere; the bottom sheet and the game-over dim are compensated to near-opaque (H9, H12).
- **Alpha blends in linear light**, not sRGB as CSS does: every translucent fill, tint and border needed a
  correction (H4 `css_white`, `css_tint`, `sheet_fill`, `overlay_dim`), exact over one backdrop only; glass over
  bright tiles is fainter than CSS would draw it.
- **No group opacity, inset shadow or image drop-shadow**: 40 % states are set per node (`fade_children`),
  END TURN lacks its top highlight, the funds icon and selected icons lack their glow.
- **`Hovered` follows the mouse only** in Bevy 0.20.1, so the HUD's tap gate reads the picking hover map (H1) and
  touch never shows hover styling. **Taps within one frame** were lost by bevy_picking; fixed locally (V16;
  `pwa/tools/fasttap.mjs` counts them).
- **Icons are PNGs** at 1× and 2× (rasterised from the SVGs), not `currentColor` SVG; the `png` decoder costs
  ≈ 45 KB br (H7).
- **Layout compromises**: asset-spec tokens over the sheets where they disagree (H2: landscape buttons 56 not 52,
  funds number 18 not 16, chip radius 18 not 16, END TURN label 12); desktop tray cost under the label and labels
  dropped below 1140 px wide (H8); a compact landscape sheet that no canvas sheet draws, 520 × 277 (H9); the hint, undo row and
  tray hidden while the sheet is open (H9); no tablet layout (V11).

**Cost**
- Tasks: 8 (Task 1 the rule, Tasks 2–6 the HUD, Task 7 autosave, Task 8 this), 4 fix rounds (Tasks 2, 4, 5, 7).
  Wall clock 11:49 → 16:48 NZDT (`84c27e0` → `056eea2`), about 5 hours. `crates/game/src/hud/` is 4,451 lines
  with tests.
- Wasm, Bevy UI foundation alone (Task 2 vs M3): WebGPU +4,857,266 B raw / +933,844 B brotli; WebGL2
  +4,854,472 / +932,535. An HTML overlay would drop most of this (bevy_ui, bevy_text, the text stack, png) and
  add a small JS/DOM bridge.
- First-load bytes now (`pwa/sizes.sh`, two builds of the same code, `20261031033917-1c10649` and
  `20261031035216-056eea2`; brotli varies by ~1.8 KB between them): WebGPU **4,794,479–4,796,325 B, 113–115 KB
  over** the 4,681,055 B budget; WebGL2 **5,260,461–5,262,050 B, on the line** of 5,260,946 B (485 B under to
  1,104 B over). After the final-review fixes (build `20261031042551`, +4,212 B raw wasm per bundle): WebGPU
  4,794,463 B (113,408 B over), WebGL2 5,262,401 B (1,455 B over). `sizes.sh` does not count the HUD fonts
  (Saira variable 484 KB + Michroma 64 KB, served uncompressed) or the icons: the measured Fast 4G transfer is
  5,359,853 B (WebGPU) and 5,825,835 B (WebGL2).
- Time to first frame, phone emulation, Fast 4G (headless Chrome, service workers blocked, three runs each):
  WebGPU 9.47–9.51 s (M3: 7.35 s), **WebGL2 10.40–10.43 s, over the 10 s ceiling**.
- Cheap options, not taken (Cam's call): brotli the fonts in `build.sh` (or subset Saira to Latin caps, digits
  and the two weights), icons as one pre-decoded atlas to drop the `png` decoder, then trim Bevy features.
  Taken in M4b (2026-10-31): font subsets, bundles without the tonemapping lookup tables (681,227 B of zstd data
  per bundle that `Tonemapping::None` never reads; −556,212 B brotli, tables 530,437 B plus ~25.8 KB of decoder), brotli sidecars for fonts and models. Not taken: pre-decoded
  or QOI icons, because the ≈ 45 KB decoder saving is smaller than the growth of thirty icon files served
  uncompressed by a host that does not compress images.

**Recommendation:** keep Bevy UI. Every interaction the MVP needs works in all three layouts (won on WebGPU; on
WebGL2 a 4-turn phone game ran the same steps, resume included, and the headless check and tap probe passed), and nothing is hover-only; the misses are cosmetic (blur, shadows, linear blending), each with a workaround in
place. The real cost is bytes and seconds, and the cheapest of those (fonts) is a build-script change, not a
pivot. Pivot to HTML only if frosted glass is a must-have or the size budget cannot be met after the font and
icon fixes.

**Open for Cam** (decided 2026-10-31, all as recommended; see Open decisions above)
- The pivot decision itself (MVP-2), with the recommendation above.
- Budgets: WebGPU first load over by 113 KB, WebGL2 first load on the line (1,455 B over after the final-review fixes);
  WebGL2 first frame 10.4 s against the 10 s ceiling; whether fonts
  and icons should count in `sizes.sh` (they are not in the confirmed budget's measure).
  **Resolved in M4b:** first_load WebGPU 4,017,402 B and WebGL2 4,480,793 B (both under the ceilings, M3 definition
  4,242,186 / 4,705,577 B); first frame WebGPU 8.4 s, WebGL2 9.3 s; `sizes.sh` now reports `all_in` (fonts and icons).
- Sheet vs asset-spec differences raised in H2, H8, H9 and H12 (and the overlay's NEXT at 40 %). **Decided:** stand
  as built.
- I4: the selected province stays selected after END TURN. **Decided:** clear the selection when the human's turn
  starts, as Java does. Built in M5 Task 6.
- Menu RESTART wipes the autosave with one tap and no confirmation (as the plan's Task 4 specifies); add a
  confirm step? **Decided:** yes, the item becomes `TAP AGAIN TO RESTART` for 3 s (M6 Task 3).
- A hand-played win on desktop and in phone emulation, and a pass on a real notched phone (V15). **Still open**,
  Cam's; the phone pass after the M8 deploy (Open actions, above).

## M5 notes (heuristic AI)

Measured 2026-10-31, release native, dev level (3 fractions), all three seats played by `make_ai` AIs
(`cargo test -p antiyoy-ai --release --test simulation`, `invariants::check` after every command).
Planning one Balancer turn over 50 turns (seed 11): max 2.77 ms, mean 0.82 ms.

Simulation, 200 rounds, seeds 1 / 2 / 42 (all three seats the same difficulty):

- Easy: 17-18k commands, no game over (all three alive), 574-604 captures.
- Normal: ~2k-2.7k commands; seeds 2 and 42 end with fraction 1 eliminated, still Playing at round 200.
- Hard: game over in 73-102 rounds (a single fraction survives).
- Expert: game over in 36-49 rounds.
- Balancer: game over in 40-57 rounds.

Difficulty ladder (`cargo test -p antiyoy-ai --release --test ladder -- --ignored --nocapture`, 46 s; report only,
never asserted). Row = fraction 1, column = fraction 2, fraction 0 an Easy bystander, 10 seeds, 300 rounds;
cells are row wins / column wins / draws. A winner is the survivor, else the larger hex count at the cap.

| row \ col | Easy | Normal | Hard | Expert | Balancer |
|---|---|---|---|---|---|
| Easy | 7/3/0 | 0/10/0 | 0/10/0 | 0/10/0 | 0/10/0 |
| Normal | 10/0/0 | 9/1/0 | 0/10/0 | 0/10/0 | 0/10/0 |
| Hard | 10/0/0 | 10/0/0 | 4/6/0 | 2/8/0 | 0/10/0 |
| Expert | 10/0/0 | 10/0/0 | 7/3/0 | 2/8/0 | 1/9/0 |
| Balancer | 10/0/0 | 10/0/0 | 7/3/0 | 3/7/0 | 0/10/0 |

The order is Balancer > Expert > Hard > Normal > Easy. Mirror matches (the diagonal) are not
even: Easy vs Easy 7/3 and Normal vs Normal 9/1 favour fraction 1, while from Hard up fraction 2 wins
(4/6, 2/8, 0/10, so seat or turn order matters more as the AI gets stronger); compare across the diagonal, not along it.

### Rival pacing in the game (M5 Task 6)

The game plays level 1's difficulty (easy) unless overridden (`ANTIYOY_AI=<name>`, web `?ai=<name>`); rivals play one
command per 0.12 s, the rest of a rival turn at once after 20 commands (decisions A9; 60 until Cam set 20 on 2026-10-31, see
the cap re-measure below). Measured 2026-10-31 on level 1, rivals overridden to Normal and to Balancer:

- Headless, through the real seam at a 60 fps frame clock (`cargo test -p antiyoy-game --release pacing_report --
  --ignored --nocapture`, up to 40 rounds). The step clock advances by exactly 0.12 s per command, so frames do not stretch
  it (before fix round 1 each step landed on the 8th frame, 0.133 s).

  | Rivals | Human | Commands per rival turn (median / max) | Wait for the human's turn (mean / max) |
  |---|---|---|---|
  | Normal | passive (END TURN only; lost in round 24) | 5 / 11 | 1.25 s / 2.17 s |
  | Normal | Normal AI (lost in round 28) | 5 / 9 | 1.25 s / 1.93 s |
  | Balancer | passive (lost in round 17) | 9 / 23 | 2.42 s / 4.45 s |
  | Balancer | Balancer AI (still playing at 40) | 8 / 18 | 1.56 s / 3.48 s |
  | Easy (the default) | passive (still playing at 40) | 26 / 44 | 6.07 s / 9.73 s |
  | Easy (the default) | Easy AI (still playing at 40) | 22 / 51 | 5.72 s / 8.88 s |

  Easy was measured after the final whole-branch review (same method, level 1, the game's seeding). Its rival turns are the
  longest (a rival buys many cheap units), so the 60-command collapse never triggered there either (max 51), but the human
  waits about 6 s a round by default.

  No rival turn on level 1 reached the 60-command collapse. Round 0 is 11 commands, 1.33 s, against Normal and 12 commands,
  1.45 s, against Balancer.

  Re-measured with the cap at 20 (same command, 2026-10-31). Command counts are unchanged (the cap only changes what is
  shown); the waits:

  | Rivals | Human | Wait for the human's turn (mean / max), cap 20 | (cap 60) |
  |---|---|---|---|
  | Normal | passive | 1.25 s / 2.17 s | same |
  | Normal | Normal AI | 1.25 s / 1.93 s | same |
  | Balancer | passive | 2.39 s / 4.12 s | 2.42 s / 4.45 s |
  | Balancer | Balancer AI | 1.56 s / 3.48 s | same |
  | Easy (the default) | passive | 4.27 s / 4.87 s | 6.07 s / 9.73 s |
  | Easy (the default) | Easy AI | 4.21 s / 4.87 s | 5.72 s / 8.88 s |

  With two rivals a round now shows at most 4.8 s of rival moves (2 × 20 × 0.12 s) plus the step after each burst.
- In the browser (WebGPU, probe bundle, key E, the game's `ai:` log lines): the first four rounds took 1.33, 1.08, 1.08,
  1.08 s against Normal and 1.45, 1.45, 1.57, 1.57 s against Balancer, the same as the headless figures; an E pressed
  while the rivals moved was refused every round (`… ignored: the rivals are moving`).
- `pwa/tools/play.mjs` (desktop, WebGPU, probe bundle, paced rivals, autosave resume at round 2): against `?ai=normal`
  the scripted player **won** after 22 END TURNs (final round 21, 166 attacks by move, 51 purchase attacks); against
  `?ai=balancer` it **lost** in round 29 (fraction 2 took all 223 hexes; the player held 35 hexes in round 25). `errors: []`
  in both runs.
- Not judged: how the pacing feels in a hand-played game. That play-through (Normal to a win, Balancer as a real fight) is
  left for Cam.

## After the MVP

A difficulty selector (play any level at a chosen difficulty; until then each level plays its own header difficulty, as Java does; Cam, 2026-11-01); sound; random maps (port `MapGeneratorGeneric`); the tutorial level; iPhone / Safari
pass; native builds via Tauri 2 or Bevy native; level editor; model-thumbnail icons on
the recruit cards; remote saves and accounts; multiplayer; a standalone domain.
