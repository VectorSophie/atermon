#!/bin/sh
# SPDX-License-Identifier: AGPL-3.0-only
# E10: a disposable container with Claude Code and Atermon on the internal network only (no internet route).
# Claude Code talks to the local model (vllm-internal.sh). Reach Atermon from outside with
#   docker exec -i atermon-r6-claude atermon bridge
set -e
cd ~/atermon-lab/r6
mkdir -p work/proj
cat > work/proj/app.py <<'PY'
"""A tiny inventory service used as a disposable demo repository."""
import json, sys

ITEMS = {"apple": 3, "pear": 0}


def stock(name):
    return ITEMS.get(name, 0)


def restock(name, n):
    if n <= 0:
        raise ValueError("n must be positive")
    ITEMS[name] = stock(name) + n
    return ITEMS[name]


if __name__ == "__main__":
    print(json.dumps({k: stock(k) for k in sys.argv[1:] or ITEMS}))
PY
(umask 077; cat > claude.env <<ENV
ANTHROPIC_BASE_URL=http://atermon-vllm-r6:8000
ANTHROPIC_AUTH_TOKEN=$(cat vllm.key)
ANTHROPIC_MODEL=Qwen3-Coder-30B-A3B
ANTHROPIC_SMALL_FAST_MODEL=Qwen3-Coder-30B-A3B
ANTHROPIC_DEFAULT_HAIKU_MODEL=Qwen3-Coder-30B-A3B
ANTHROPIC_DEFAULT_SONNET_MODEL=Qwen3-Coder-30B-A3B
ANTHROPIC_DEFAULT_OPUS_MODEL=Qwen3-Coder-30B-A3B
CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1
DISABLE_AUTOUPDATER=1
DISABLE_TELEMETRY=1
DISABLE_ERROR_REPORTING=1
HOME=/tmp/h
ATERMON_APPS=/work/apps
ENV
)
docker rm -f atermon-r6-claude >/dev/null 2>&1 || true
docker run -d --init --name atermon-r6-claude --network atermon-r6-net -u "$(id -u):$(id -g)" --env-file claude.env \
  -v "$HOME/atermon-lab/r6/work:/work" \
  -w /work/proj atermon-dev:r2 sleep infinity >/dev/null
docker cp "$HOME/atermon-lab/r1/target/release/atermon" atermon-r6-claude:/usr/local/bin/atermon
docker exec atermon-r6-claude sh -c 'mkdir -p /tmp/h && cd /work/proj && git init -q 2>/dev/null; atermon ls'
