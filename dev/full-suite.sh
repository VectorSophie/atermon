#!/bin/sh
# SPDX-License-Identifier: AGPL-3.0-only
# Full suite (R2-R6) on both engines. Run inside atermon-dev:r2 from the workspace root (dev/b.sh sh dev/full-suite.sh OUT).
# Builds once with both engines; ATERMON_ENGINE picks one at runtime.
set -u
fail=0
OUT=${1:-results}
mkdir -p "$OUT"
cargo fmt --all --check && echo "fmt ok" || { echo "fmt DIFF"; fail=1; }
cargo clippy -q --workspace --features atermon/alacritty,atermon/web -- -D warnings && echo "clippy ok" || { echo "clippy FAIL"; fail=1; }
cargo clippy -q --workspace -- -D warnings && echo "clippy (default build) ok" || { echo "clippy (default build) FAIL"; fail=1; }
cargo test -q --workspace --features atermon/alacritty,atermon/web >"$OUT/unit.txt" 2>&1 || fail=1; grep -E "test result|FAILED|panicked" "$OUT/unit.txt"
cargo build -q --release --features atermon/alacritty,atermon/web || exit 1
B=target/release/atermon
for e in ghostty alacritty; do
  echo "== $e"
  ATERMON_ENGINE=$e ATERMON_BIN=$B timeout 600 python3 -u tests/integration.py >"$OUT/integration-$e.txt" 2>&1 || fail=1; tail -1 "$OUT/integration-$e.txt"
  ATERMON_ENGINE=$e ATERMON_BIN=$B timeout 600 python3 -u tests/agent.py >"$OUT/agent-$e.txt" 2>&1 || fail=1; tail -1 "$OUT/agent-$e.txt"
  ATERMON_ENGINE=$e ATERMON_BIN=$B timeout 600 python3 -u tests/apps.py >"$OUT/apps-$e.txt" 2>&1 || fail=1; tail -1 "$OUT/apps-$e.txt"
  ATERMON_ENGINE=$e ATERMON_BIN=$B timeout 1200 python3 -u tests/compat.py "$OUT/compat-$e.json" >"$OUT/compat-$e.txt" 2>&1 || fail=1; tail -1 "$OUT/compat-$e.txt"
  mkdir -p "$OUT/screenshots-$e"
  ATERMON_ENGINE=$e ATERMON_BIN=$B timeout 600 node tests/browser.mjs "$OUT/screenshots-$e" >"$OUT/browser-$e.txt" 2>&1 || fail=1; tail -1 "$OUT/browser-$e.txt"
  ATERMON_ENGINE=$e ATERMON_BIN=$B python3 -u tests/flood.py 300000 >"$OUT/flood-$e.txt" 2>&1; tail -1 "$OUT/flood-$e.txt"
done
[ $fail = 0 ] && echo "ALL PASSED" || echo "SOME FAILED"
exit $fail
