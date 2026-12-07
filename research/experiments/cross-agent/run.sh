#!/bin/sh
# SPDX-License-Identifier: AGPL-3.0-only
# Cross-agent teaching and reuse on the lab host, local models only.
#   teach:  Agent A (Qwen4-35B-A3B, port 8014) teaches nano add_line through MCP (--teach); the result is a candidate.
#   (a person reviews runs/candidate.toml and trusts it with `atermon profile trust nano --yes`; the reviewed
#   profile is research/results/cross-agent/nano-reviewed.toml)
#   reuse:  Agent B (Qwen3-Coder-30B-A3B, port 8015), fresh context, another file and text, and a changed
#           starting screen: cursor moved and nano's search prompt open.
#   script: a plain Python program, a third file and text.
# Each phase runs in a fresh container on the host network (models listen on loopback); profiles persist in
# OUT/apps. The files on disk are read afterwards, independently of what anyone reported.
# usage: sh run.sh teach|reuse|script OUT   (OUT under ~/atermon-lab/r1, e.g. xagent)
set -eu
phase=$1; out=$2
cd "$HOME/atermon-lab/r1"
mkdir -p "$out/runs"
exec docker run --rm --init --network host --user "$(id -u):$(id -g)" -e HOME=/tmp/h \
  -e ATERMON_SOCKET=/tmp/xa/s -e ATERMON_APPS="/work/r1/$out/apps" -e PATH=/work/r1/target/release:/usr/local/bin:/usr/bin:/bin \
  -v "$HOME/atermon-lab/r1:/work/r1" -w /work/r1 atermon-dev:r2 sh -c '
id -un >/dev/null 2>&1 || echo "u:x:$(id -u):$(id -g)::/tmp/h:/bin/sh" >>/etc/passwd
mkdir -p /tmp/h /tmp/xa; phase=$1; out=$2; X=research/experiments/cross-agent; A=research/experiments/e10-operations/agent.py
case $phase in
teach)
  W=/tmp/w/teach; mkdir -p $W; printf "alpha\nbravo\ncharlie\n" > $W/notes.txt
  atermon run -d -n nano --cwd $W -- nano notes.txt >/dev/null; atermon wait nano --text "GNU nano" >/dev/null
  python3 $A --task teach --prompt $X/teach.txt --endpoint http://127.0.0.1:8014/v1 --model Qwen4-35B-A3B \
    --max-turns 40 --out $out/runs/teach.jsonl --mcp "python3 sdk/python/atermon_mcp.py --teach" | tail -1
  atermon profile show nano --candidate > $out/runs/candidate.toml || true
  echo "--- notes.txt after teaching:"; cat $W/notes.txt ;;
reuse)
  W=/tmp/w/reuse; mkdir -p $W; printf "# todo\n- write report\n- call the bank\n- fix bike\n" > $W/todo.md
  atermon run -d -n editor --cwd $W -- nano todo.md >/dev/null; atermon wait editor --text "GNU nano" >/dev/null
  atermon send editor down >/dev/null; atermon send editor ctrl+w >/dev/null; atermon wait editor --text "Search" >/dev/null
  echo "--- starting screen:"; atermon show editor | tail -4
  python3 $A --task reuse --prompt $X/reuse.txt --endpoint http://127.0.0.1:8015/v1 --model Qwen3-Coder-30B-A3B \
    --max-turns 20 --out $out/runs/reuse.jsonl --mcp "python3 sdk/python/atermon_mcp.py" | tail -1
  echo "--- todo.md on disk:"; cat $W/todo.md ;;
script)
  W=/tmp/w/script; mkdir -p $W; printf "2026-12-01 started\n" > $W/log.txt
  atermon run -d -n log --cwd $W -- nano log.txt >/dev/null; atermon wait log --text "GNU nano" >/dev/null
  PYTHONPATH=sdk/python python3 -c "
import atermon, json
r = atermon.connect().run_op(\"log\", \"nano\", \"add_line\", {\"file\": \"log.txt\", \"text\": \"2026-12-07 reused\"}, require=\"external\")
print(json.dumps({k: r.get(k) for k in (\"ok\", \"verification\", \"compatibility\", \"error\")}))
" | tee $out/runs/script.json
  echo "--- log.txt on disk:"; cat $W/log.txt ;;
esac
atermon shutdown >/dev/null 2>&1 || true
' sh "$phase" "$out"
