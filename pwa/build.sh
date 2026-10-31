#!/usr/bin/env bash
# One-command web build: two wasm bundles (WebGPU and WebGL2 — Bevy 0.20 picks the
# web backend at compile time), wasm-bindgen, wasm-opt, brotli, and the PWA shell,
# into pwa/dist/. Serve with pwa/serve.sh.
#
#   pwa/build.sh            release build of both backends
#   pwa/build.sh webgl2     just one backend (faster iteration)
#   PROFILE=dev pwa/build.sh
#   ANTIYOY_PROBE=1 pwa/build.sh   bundle with the dev probe compiled in (?probe; decisions D3)
set -euo pipefail
cd "$(dirname "$0")/.."

BACKENDS=("${@:-webgpu webgl2}")
read -r -a BACKENDS <<< "${BACKENDS[*]}"
PROFILE="${PROFILE:-release}"
BUILD="${ANTIYOY_BUILD:-$(date -u +%Y%m%d%H%M%S)-$(git rev-parse --short HEAD 2>/dev/null || echo nogit)}"
export ANTIYOY_BUILD="$BUILD"
DIST=pwa/dist
PKG="$DIST/pkg/$BUILD"

# The probe is compiled in whenever ANTIYOY_PROBE is set and not 0 (camera.rs `option_env!`),
# so one left exported from a native session would leak into a "default" bundle: say so
# loudly, before and after the build (decisions D3).
PROBE_NOTE=""
if [ "${ANTIYOY_PROBE+set}" = set ] && [ "$ANTIYOY_PROBE" != 0 ]; then
  PROBE_NOTE=" (DEV PROBE COMPILED IN)"
  probe_warning() {
    printf '\n%s\n!! ANTIYOY_PROBE=%s: the dev probe is COMPILED IN. This is not a default bundle.\n!! For a default build: unset ANTIYOY_PROBE (or ANTIYOY_PROBE=0).\n%s\n\n' \
      "$(printf '!%.0s' {1..72})" "$ANTIYOY_PROBE" "$(printf '!%.0s' {1..72})" >&2
  }
  probe_warning
  trap probe_warning EXIT
fi

for tool in wasm-bindgen wasm-opt brotli; do
  command -v "$tool" >/dev/null || { echo "missing $tool (see CLAUDE.md, Setup)"; exit 1; }
done

rm -rf "$DIST"
mkdir -p "$PKG"

for backend in "${BACKENDS[@]}"; do
  echo "== $backend ($PROFILE)"
  target_dir="target/wasm-$backend"
  cargo build -p antiyoy-game --target wasm32-unknown-unknown --features "$backend" \
    --target-dir "$target_dir" $([ "$PROFILE" = release ] && echo --release)
  out_profile=$([ "$PROFILE" = release ] && echo release || echo debug)
  wasm-bindgen --target web --no-typescript --out-name antiyoy --out-dir "$PKG/$backend" \
    "$target_dir/wasm32-unknown-unknown/$out_profile/antiyoy-game.wasm"
  wasm="$PKG/$backend/antiyoy_bg.wasm"
  raw=$(wc -c < "$wasm")
  if [ "$PROFILE" = release ]; then
    wasm-opt -Oz --enable-bulk-memory --enable-nontrapping-float-to-int --enable-sign-ext \
      --enable-mutable-globals --enable-reference-types --enable-multivalue \
      -o "$wasm.opt" "$wasm"
    mv "$wasm.opt" "$wasm"
  fi
  brotli -f -q 11 -k "$wasm"
  printf '   %-7s wasm raw %6.2f MB | wasm-opt %6.2f MB | brotli %6.2f MB\n' "$backend" \
    "$(echo "$raw/1048576" | bc -l)" "$(echo "$(wc -c < "$wasm")/1048576" | bc -l)" \
    "$(echo "$(wc -c < "$wasm.br")/1048576" | bc -l)"
done

# Models: copied under the versioned pkg path so the service worker can cache them forever.
if compgen -G "assets/models/*.glb" >/dev/null; then
  mkdir -p "$PKG/assets/models" && cp assets/models/*.glb "$PKG/assets/models/"
fi

# HUD fonts and icon PNGs ride along under the same versioned path.
mkdir -p "$PKG/assets/fonts" "$PKG/assets/icons/png"
cp assets/fonts/*.ttf "$PKG/assets/fonts/"
cp assets/icons/png/*.png "$PKG/assets/icons/png/"
# Brotli sidecars for the assets that shrink (fonts, models). serve.py and the headless check
# negotiate them; deploy.sh (M8) drops them, Netlify compresses on the fly.
find "$PKG/assets" -type f \( -name '*.glb' -o -name '*.ttf' \) -exec brotli -f -q 11 -k {} \;

cp pwa/index.html pwa/loader.js pwa/sw.js pwa/manifest.webmanifest "$DIST/"
cp -R pwa/icons "$DIST/icons"
echo "export const BUILD = \"$BUILD\";" > "$DIST/build.js"
echo "built $BUILD into $DIST$PROBE_NOTE"
