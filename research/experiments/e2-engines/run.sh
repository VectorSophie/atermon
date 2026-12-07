#!/bin/bash
# E2: replay every E1 trace through every engine. Run inside the lab container from this dir.
set -u
T=../../results/e1-traces; B=../../results/e2-bin; O=../../results/e2-engines
mkdir -p "$O"; python3 to_bin.py "$T" "$B" >/dev/null
export LD_LIBRARY_PATH=$PWD/c/zig-out/lib
REPEAT=${REPEAT:-20}
for f in "$B"/*.bin; do
  n=$(basename "$f" .bin)
  read -r cols rows < <(python3 -c "import json;d=json.load(open('$B/index.json'))['$n'];print(d['cols'],d['rows'])")
  for e in alacritty vt100 avt wezterm; do rust/target/release/$e "$f" $cols $rows $REPEAT > "$O/$n.$e.json" 2> "$O/$n.$e.err"; done
  c/ghostty-bin "$f" $cols $rows $REPEAT > "$O/$n.ghostty.json" 2> "$O/$n.ghostty.err"
  c/vterm "$f" $cols $rows $REPEAT > "$O/$n.vterm.json" 2> "$O/$n.vterm.err"
  node node/xterm.js "$f" $cols $rows $REPEAT > "$O/$n.xterm.json" 2> "$O/$n.xterm.err"
  XTERM_UNICODE=11 node node/xterm.js "$f" $cols $rows $REPEAT > "$O/$n.xterm11.json" 2> "$O/$n.xterm11.err"
  python3 pyte_adapter.py "$f" $cols $rows $(( REPEAT / 4 + 1 )) > "$O/$n.pyte.json" 2> "$O/$n.pyte.err"
done
find "$O" -name '*.err' -empty -delete
