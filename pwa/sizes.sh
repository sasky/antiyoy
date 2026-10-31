#!/usr/bin/env bash
# Size report for pwa/dist (run after pwa/build.sh). Per bundle: wasm raw and .br bytes, JS glue
# bytes, and
#   first_load = shell + antiyoy.js + wasm.br + models (a model counts its .br sidecar when present,
#                because that is what serve.py / the CDN sends; the byte ceilings apply to this)
#   all_in     = first_load + fonts (.br when present) + the @3x icon set (the larger of the two sets
#                one device fetches); approximates check.mjs transferBytes (phone @1x fetches @2x)
#   MB         = all_in in MiB
set -euo pipefail
DIST="$(dirname "$0")/dist"
BUILD=$(sed -E 's/.*"([^"]+)".*/\1/' "$DIST/build.js")
PKG="$DIST/pkg/$BUILD"
sz() { wc -c < "$1" | tr -d ' '; }
# Bytes a file costs on the wire: its .br sidecar when present, else itself.
wire() { if [ -f "$1.br" ]; then sz "$1.br"; else sz "$1"; fi; }
shell=0
for f in index.html loader.js build.js sw.js manifest.webmanifest; do shell=$((shell + $(sz "$DIST/$f"))); done
models=0; models_raw=0; n=0
for f in "$PKG"/assets/models/*.glb; do [ -f "$f" ] || continue; models=$((models + $(wire "$f"))); models_raw=$((models_raw + $(sz "$f"))); n=$((n + 1)); done
fonts=0; fonts_raw=0
for f in "$PKG"/assets/fonts/*.ttf; do [ -f "$f" ] || continue; fonts=$((fonts + $(wire "$f"))); fonts_raw=$((fonts_raw + $(sz "$f"))); done
i2=0; i3=0
for f in "$PKG"/assets/icons/png/*@2x.png; do [ -f "$f" ] && i2=$((i2 + $(sz "$f"))); done
for f in "$PKG"/assets/icons/png/*@3x.png; do [ -f "$f" ] && i3=$((i3 + $(sz "$f"))); done
icons=$(( i3 > i2 ? i3 : i2 ))
echo "build $BUILD | shell $shell B | models $models B br, $models_raw B raw ($n glb) | fonts $fonts_raw B (br $fonts B) | icons@2x $i2 B | icons@3x $i3 B"
printf '%-8s %12s %12s %10s %14s %14s %8s\n' bundle wasm_raw wasm_br js_glue first_load all_in MB
for d in "$PKG"/*/; do
  b=$(basename "$d")
  [ "$b" = assets ] && continue
  raw=$(sz "$d/antiyoy_bg.wasm"); br=$(sz "$d/antiyoy_bg.wasm.br"); js=$(sz "$d/antiyoy.js")
  total=$((shell + js + br + models))
  all=$((total + fonts + icons))
  printf '%-8s %12s %12s %10s %14s %14s %8s\n' "$b" "$raw" "$br" "$js" "$total" "$all" "$(echo "scale=2; $all/1048576" | bc -l)"
done
