#!/usr/bin/env bash
# Regenerate the shipped HUD fonts as subsets of the originals in full/ (M4b).
# Needs uv (brew install uv); fonttools runs through uvx, nothing is installed globally.
set -euo pipefail
cd "$(dirname "$0")"
GLYPHS="U+0020-007E,U+00A0,U+00B0,U+00B7,U+00D7,U+2013,U+2014,U+2022,U+2026,U+2192,U+2212"
for f in Michroma-Regular Saira-VariableFont; do
  uvx --from fonttools pyftsubset "full/$f.ttf" --output-file="$f.ttf" --unicodes="$GLYPHS"
  uv run --no-project --with fonttools python - "full/$f.ttf" "$f.ttf" "$GLYPHS" <<'PY'
import sys
from fontTools.ttLib import TTFont
from fontTools.subset import parse_unicodes
src, out, glyphs = sys.argv[1:4]
full, sub = TTFont(src), TTFont(out)
wanted = set(parse_unicodes(glyphs)) & set(full.getBestCmap())
missing = sorted(f"U+{u:04X}" for u in wanted - set(sub.getBestCmap()))
assert not missing, f"{out} lacks {missing}"
assert ("fvar" in full) == ("fvar" in sub), f"{out} lost its variation axes"
print(f"{out}: {len(sub.getBestCmap())} glyphs, {'variable' if 'fvar' in sub else 'static'}, {len(open(out,'rb').read())} B")
PY
done
