#!/bin/sh
# A real agent (opencode) on a local model drives terminal apps through the atermon MCP adapter.
# Run inside a container that has an atermon daemon (ATERMON_SOCKET) and reaches the model on loopback:
#   docker exec atermon-demo-r3 sh /work/r1/research/experiments/e9-agent-eval/opencode_demo.sh 'task...'
# opencode's own shell/edit/web tools are off: the agent can act only through terminal sessions.
# The adapter's --transcript records exactly what the agent received (screen content: demo only).
set -u
ENDPOINT=${ENDPOINT:-http://127.0.0.1:8015/v1}
MODEL=${MODEL:-Qwen3-Coder-30B-A3B}
LOG=${LOG:-/tmp/x/demo-transcript.jsonl}
export XDG_CONFIG_HOME=/tmp/h/oc-demo/config XDG_DATA_HOME=/tmp/h/oc-demo/data XDG_STATE_HOME=/tmp/h/oc-demo/state
mkdir -p "$XDG_CONFIG_HOME/opencode"
cat > "$XDG_CONFIG_HOME/opencode/opencode.json" <<EOF
{
  "\$schema": "https://opencode.ai/config.json",
  "provider": {"local": {"npm": "@ai-sdk/openai-compatible", "name": "lab vLLM",
    "options": {"baseURL": "$ENDPOINT"},
    "models": {"$MODEL": {"name": "$MODEL", "tool_call": true}}}},
  "model": "local/$MODEL",
  "tools": {"bash": false, "edit": false, "write": false, "patch": false, "webfetch": false, "read": false,
            "glob": false, "grep": false, "list": false, "task": false, "todowrite": false, "todoread": false},
  "mcp": {"atermon": {"type": "local", "enabled": true,
    "command": ["python3", "/work/r1/integrations/mcp/atermon_mcp.py", "--transcript", "$LOG"]}}
}
EOF
cd /tmp/h && exec opencode run --pure --model "local/$MODEL" "$@"
