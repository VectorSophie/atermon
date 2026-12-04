#!/bin/sh
# MCP client compatibility without model calls: each agent CLI registers the adapter and lists/health-checks
# it. Run in atermon-dev:r2 (dev/b.sh) from the workspace root. Disposable HOME; no login, no prompts.
set -u
export HOME=$(mktemp -d) ATERMON_SOCKET=$(mktemp -d)/a.sock
B=${ATERMON_BIN:-target/debug/atermon}
$B daemon >/dev/null 2>&1 &
sleep 1
$B run -d -n menu -- python3 tests/menu_app.py >/dev/null
MCP="python3 $(pwd)/integrations/mcp/atermon_mcp.py"
cd "$HOME"
echo "== claude $(claude --version 2>&1 | head -1)"
claude mcp add atermon -- $MCP >/dev/null 2>&1
timeout 60 claude mcp list 2>&1 | grep -i atermon
echo "== gemini $(gemini --version 2>&1 | head -1)"
gemini mcp add --scope user atermon $MCP >/dev/null 2>&1
timeout 60 gemini mcp list 2>&1 | grep -i atermon
echo "== codex $(codex --version 2>&1 | head -1)"
codex mcp add atermon -- $MCP >/dev/null 2>&1
timeout 60 codex mcp list 2>&1 | grep -i atermon
echo "== opencode $(opencode --version 2>&1 | head -1)"
mkdir -p .config/opencode
printf '{"$schema":"https://opencode.ai/config.json","mcp":{"atermon":{"type":"local","command":["python3","%s/integrations/mcp/atermon_mcp.py"]}}}\n' "$OLDPWD" > .config/opencode/opencode.json
timeout 60 opencode mcp list 2>&1 | grep -i -A2 atermon
$B shutdown >/dev/null 2>&1
