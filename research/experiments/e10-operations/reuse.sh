#!/bin/sh
# SPDX-License-Identifier: AGPL-3.0-only
# E10 experiment E (lab host): Agent B (a different model, fresh context, no transcript of the teaching session) uses
# Claude Code through Atermon, with the taught operations (reuse) and with generic terminal tools only (lowlevel).
# Each run gets a fresh Claude Code conversation. Agent and MCP adapter run inside atermon-r6-claude (internal network).
# usage: sh reuse.sh REPS [TASKS] [TAG]   (TAG names an addendum run, e.g. after a profile change)
set -u
reps=${1:-3}; tasks=${2:-reuse lowlevel}; tag=${3:-}
cd ~/atermon-lab/r6
cp ~/atermon-lab/r1/sdk/python/atermon.py ~/atermon-lab/r1/sdk/python/atermon_mcp.py work/e10/
mkdir -p work/e10/runs
for rep in $(seq 1 "$reps"); do
  for task in $tasks; do
    docker exec atermon-r6-claude sh -c 'atermon rm claude >/dev/null 2>&1; atermon run -d -n claude --cols 110 --rows 34 -- claude >/dev/null && atermon wait claude --text "auto mode on" --timeout 30000 >/dev/null'
    docker exec -w /work/proj atermon-r6-claude sh -c "E10_API_KEY=\$ANTHROPIC_AUTH_TOKEN python3 /work/e10/agent.py --task $task \
      --endpoint http://atermon-vllm-r6:8000/v1 --model Qwen3-Coder-30B-A3B --max-turns 30 \
      --out /work/e10/runs/$task$tag-qwen3coder-$rep.jsonl --mcp 'python3 /work/e10/atermon_mcp.py'" | tail -1 >/dev/null
    tail -1 "work/e10/runs/$task$tag-qwen3coder-$rep.jsonl" | cut -c1-400
  done
done
