# Antiyoy Grid

A remake of [Antiyoy](https://github.com/yiotro/Antiyoy), the turn-based hex strategy game, in Rust.
A pure rules engine (`crates/core`) drives a Bevy 0.20 renderer that runs natively and in the browser
as an installable PWA (WebGPU, with a WebGL2 fallback). The 118 levels of the original campaign are
converted from the Java sources and play against a port of the original AI.

Contributor notes, conventions and the test commands live in `CLAUDE.md`. Design docs, decisions and the
roadmap are in `docs/`.

## Setup

Once per machine:

```sh
# Rust: install rustup; it installs the toolchain in rust-toolchain.toml
# (stable + the wasm32-unknown-unknown target) on the first cargo command.

# Web build tools. Use the wasm-bindgen version pinned in Cargo.lock:
grep -A1 'name = "wasm-bindgen"' Cargo.lock
cargo install wasm-bindgen-cli --version <that version> --locked
brew install binaryen brotli       # wasm-opt and brotli
brew install uv                    # only for assets/fonts/subset.sh
```

## Run it natively (desktop window)

```sh
cargo run -p antiyoy-game              # debug build, quickest to compile
cargo run --release -p antiyoy-game    # smooth frame rate
```

A plain run opens on the title screen. CONTINUE resumes the autosaved game, and CAMPAIGN opens the level
select. Progress and the autosave are written to `.antiyoy-save/` in the working directory.

## Run it in the browser

```sh
pwa/build.sh          # both bundles (WebGPU + WebGL2) into pwa/dist: release, wasm-opt, brotli
pwa/build.sh webgpu   # one backend only, faster to iterate on
pwa/serve.sh          # http://localhost:8080 (PORT=9000 pwa/serve.sh to change)
```

Open http://localhost:8080 in Chrome. The loader picks WebGPU when the browser offers it, else WebGL2.
`localhost` counts as a secure context, so the service worker, the install button in Chrome's address bar
and WebGPU all work without TLS. The game saves to `localStorage` (`antiyoy.save` for the game,
`antiyoy.progress` for completed levels).

`pwa/sizes.sh` prints the size of each bundle after a build.

## Controls

| Action | Touch | Mouse | Keys |
|---|---|---|---|
| Select a province or unit, move, place | tap | click | |
| Pan | drag | drag or right-drag | |
| Zoom | pinch | wheel | |
| Centre on the selection | double-tap | double-click | |
| Hex info | long-press (400 ms) | hover | |
| End turn | END TURN | END TURN | `E` |
| Undo | undo button | undo button | `Z` |
| Unit strength 1–4 | RECRUIT sheet | strength picker | `1` `2` `3` `4` |
| Place a tower / farm | BUILD sheet | tray | `T` / `F` |
| Cancel, close the menu | | | `Esc` |

## Browser URL parameters

Add these to the URL, for example `http://localhost:8080/?level=5&ai=normal`.

| Parameter | Effect |
|---|---|
| `?level=N` | Start campaign level N fresh, straight into the game, ignoring locks. It replaces any current save, and a win counts toward progress. An unknown N opens the title. |
| `?ai=easy\|normal\|hard\|expert\|balancer\|master` | Rivals play that difficulty instead of the level's own. |
| `?ai=instant` | Rival turns play at once instead of one move every 0.12 s. Combine with a difficulty by repeating it: `?ai=balancer&ai=instant`. |
| `?backend=webgpu\|webgl2` | Force a backend instead of auto-detecting. |
| `?reduced-motion` | Behave as if the system asks for reduced motion: no pulses, static outlines. |
| `?placeholders` | Skip the `.glb` models and draw procedural placeholders. |
| `?probe` | Log `probe:` lines (camera, board, selection, HUD button positions) for scripted play-throughs. Works only on a bundle built with `ANTIYOY_PROBE=1 pwa/build.sh`. |

## Native environment variables

Set them in front of the run command, for example `ANTIYOY_LEVEL=37 cargo run -p antiyoy-game`.

**Where and what to play**

| Variable | Effect |
|---|---|
| `ANTIYOY_LEVEL=N` | Start campaign level N fresh, straight into the game (as `?level=N`). |
| `ANTIYOY_SCREEN=title\|levels` | Open on that screen. Reads the save to show CONTINUE but never writes one. |
| `ANTIYOY_AI=<difficulty>` | Rivals play that difficulty (as `?ai=`). `ANTIYOY_AI=instant` also works. |
| `ANTIYOY_AI_INSTANT=1` | Rival turns play at once (as `?ai=instant`). |
| `ANTIYOY_SAVE_DIR=<dir>` | Where the autosave and the progress file go. Default `.antiyoy-save`. |

**Device emulation**

| Variable | Effect |
|---|---|
| `ANTIYOY_SIZE=390x844` | Window size in logical pixels. |
| `ANTIYOY_PHONE=1` | Use the phone HUD layouts. Pair it with a phone-sized `ANTIYOY_SIZE`. |
| `ANTIYOY_DPR=3` | Emulate a device pixel ratio. The board renders at most at 2×. |
| `ANTIYOY_SAFE_AREA=t,r,b,l` | Emulate safe-area insets (notch, home bar) in CSS pixels. |
| `ANTIYOY_REDUCED_MOTION=1` | Reduced motion, as `?reduced-motion`. |
| `ANTIYOY_PLACEHOLDERS=1` | Skip the `.glb` models, as `?placeholders`. |

**Camera and screenshots**

| Variable | Effect |
|---|---|
| `ANTIYOY_SCREENSHOT=out.png` | Save a screenshot after a few frames, then exit. |
| `ANTIYOY_ZOOM=<f32>` | Starting zoom, clamped to 0.7–1.6. |
| `ANTIYOY_LOOK=i1,i2` | Centre the camera on that hex. |

**Dev setups.** These open the dev map, campaign level 37 (the original Java level 71), and never load or
write a save or progress, so they cannot clobber your own game.

| Variable | Effect |
|---|---|
| `ANTIYOY_SELECT=i1,i2` | Select that hex's ready unit, or else its province. |
| `ANTIYOY_PLACE=<unit\|tower\|fortress\|farm\|tree>[:strength]` | Enter placement for the selected province, for example `unit:2`. |
| `ANTIYOY_SHOWCASE=1` | Fill the human's province with one of every model. |
| `ANTIYOY_STATUS=won\|lost` | Jump to the victory or defeat overlay. RETRY restarts the real level. |

`ANTIYOY_SCREENSHOT` and `ANTIYOY_LOOK` also count as dev setups for the save.

**Rendering calibration**

| Variable | Effect |
|---|---|
| `ANTIYOY_TONEMAP=none\|aces\|reinhard\|agx\|tony` | Tonemapping. The default and the shipped look is `none`. `agx` and `tony` need `cargo run -p antiyoy-game --features luts`, otherwise they warn and fall back to `none`. |
| `ANTIYOY_AMBIENT=<f32>` | Ambient light brightness (default 875). |
| `ANTIYOY_KEY=<f32>` | Key light illuminance in lux (default 5600). |
| `ANTIYOY_BLOOM=<f32>` | Bloom intensity (default 0.22). |
| `ANTIYOY_BLOOM_T=<f32>` | Bloom threshold (default 1.3). |
| `ANTIYOY_PROBE=1` | Log `probe:` lines natively. |

**Build-time** (read by `pwa/build.sh`, not by a running game)

| Variable | Effect |
|---|---|
| `ANTIYOY_PROBE=1 pwa/build.sh` | Compile the dev probe into the web bundles, so `?probe` works. Not for a release build. |
| `ANTIYOY_BUILD=<id>` | Override the build id (default: UTC timestamp and git hash), which names `pkg/<id>/` and busts the service-worker cache. |

## Examples

```sh
# Phone portrait, level 5, rivals on Normal and instant
ANTIYOY_PHONE=1 ANTIYOY_SIZE=390x844 ANTIYOY_LEVEL=5 ANTIYOY_AI=normal,instant cargo run -p antiyoy-game

# Screenshot of the level select on a phone with a notch
ANTIYOY_PHONE=1 ANTIYOY_SIZE=390x844 ANTIYOY_DPR=3 ANTIYOY_SAFE_AREA=47,0,34,0 \
  ANTIYOY_SCREEN=levels ANTIYOY_SCREENSHOT=levels.png cargo run --release -p antiyoy-game

# A separate save so testing does not touch your own game
ANTIYOY_SAVE_DIR=/tmp/antiyoy-test cargo run -p antiyoy-game

# Web: level 37 on Balancer, forced WebGL2
open "http://localhost:8080/?level=37&ai=balancer&backend=webgl2"
```

## Tests and checks

```sh
cargo test                                                  # rules, levels and AI
cargo test -p antiyoy-game                                  # the Bevy app's tests
cargo test -p antiyoy-levels --release --test campaign      # every campaign level loads and plays
cargo test -p antiyoy-ai --release --test simulation        # long AI simulations under the rules invariants
cargo clippy --workspace --all-targets
```

Headless browser checks (`pwa/check.mjs`) and scripted play-throughs (`pwa/tools/play.mjs`) need
Playwright. Their options are listed in `CLAUDE.md`.

## Repository layout

| Path | What |
|---|---|
| `crates/core` | Rules engine: deterministic, no Bevy or web code. |
| `crates/levels` | Level loader, the Java campaign converter and the 118 converted levels. |
| `crates/ai` | Port of the original AI (Easy to Balancer). |
| `crates/game` | The Bevy app: board, camera, input, HUD and menus. |
| `pwa/` | Web shell, service worker, build, serve and check scripts. |
| `assets/` | Blender models, fonts and icons. |
| `specs/` | The rules, as Allium specs. |
| `docs/` | Asset spec, decisions, roadmap, plans. |
| `android/` | The original Java game, for reference only. |
