#!/usr/bin/env bash
# Size report for pwa/dist (run after pwa/build.sh): per bundle, wasm raw and .br bytes,
# JS glue bytes, and total first-load bytes = shell + antiyoy.js + wasm.br + models.
set -euo pipefail
DIST="$(dirname "$0")/dist"
BUILD=$(sed -E 's/.*"([^"]+)".*/\1/' "$DIST/build.js")
PKG="$DIST/pkg/$BUILD"
sz() { wc -c < "$1" | tr -d ' '; }
shell=0
for f in index.html loader.js build.js sw.js manifest.webmanifest; do shell=$((shell + $(sz "$DIST/$f"))); done
models=0; n=0
for f in "$PKG"/assets/models/*.glb; do [ -f "$f" ] || continue; models=$((models + $(sz "$f"))); n=$((n + 1)); done
echo "build $BUILD | shell $shell B | models $models B ($n glb)"
printf '%-8s %12s %12s %10s %14s %8s\n' bundle wasm_raw wasm_br js_glue first_load MB
for d in "$PKG"/*/; do
  b=$(basename "$d")
  [ "$b" = assets ] && continue
  raw=$(sz "$d/antiyoy_bg.wasm"); br=$(sz "$d/antiyoy_bg.wasm.br"); js=$(sz "$d/antiyoy.js")
  total=$((shell + js + br + models))
  printf '%-8s %12s %12s %10s %14s %8s\n' "$b" "$raw" "$br" "$js" "$total" "$(echo "scale=2; $total/1048576" | bc -l)"
done
