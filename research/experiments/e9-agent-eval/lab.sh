#!/bin/sh
# Run the harness on the lab host: like dev/b.sh, but on the host network so a loopback model endpoint is
# reachable (nothing listens: the daemon uses a Unix socket). usage: lab.sh NAME harness-args...
# E9_ROOT / E9_BIN: run a frozen copy (round 2: e9-frozen/, so later edits cannot leak into a measurement).
cd "$HOME/atermon-lab/r1" || exit 1
name=$1
shift
exec docker run --rm --init --name "atermon-eval-$name" --network host --user "$(id -u):$(id -g)" -e HOME=/tmp/h \
  -e ATERMON_BIN="${E9_BIN:-/work/r1/target/release/atermon}" -e PYTHONPATH=/work/r1/.pylib \
  -e TIKTOKEN_CACHE_DIR=/work/r1/.tiktoken -v "$HOME/atermon-lab/r1:/work/r1" -w /work/r1 atermon-dev:r2 \
  sh -c 'id -un >/dev/null 2>&1 || echo "u:x:$(id -u):$(id -g)::/tmp/h:/bin/sh" >>/etc/passwd; mkdir -p /tmp/h; "$@"' \
  sh python3 -u "${E9_ROOT:-/work/r1}/research/experiments/e9-agent-eval/harness.py" "$@"
