#!/bin/sh
# SPDX-License-Identifier: AGPL-3.0-only
# E10: a local model behind an Anthropic-compatible API on an internal Docker network (no internet route), so
# Claude Code can run against it with no hosted submission. GPU 0 only. Key: ~/atermon-lab/r6/vllm.key (0600).
set -e
mkdir -p ~/atermon-lab/r6 && cd ~/atermon-lab/r6
[ -f vllm.key ] || (umask 077; head -c 24 /dev/urandom | od -An -tx1 | tr -d ' \n' > vllm.key)
docker network inspect atermon-r6-net >/dev/null 2>&1 || docker network create --internal atermon-r6-net >/dev/null
docker rm -f atermon-vllm-r6 >/dev/null 2>&1 || true
docker run -d --name atermon-vllm-r6 --network atermon-r6-net --gpus '"device=0"' --shm-size 8g \
  -v "$HOME/.cache/huggingface:/root/.cache/huggingface:ro" -e HF_HUB_OFFLINE=1 -e VLLM_USE_RUST_FRONTEND=0 \
  -e VLLM_API_KEY="$(cat vllm.key)" vllm/vllm-openai:qwen4 \
  /root/.cache/huggingface/hub/models--Qwen--Qwen3-Coder-30B-A3B-Instruct-FP8/snapshots/dcaee4d4dfc5ee71ad501f01f530e5652438fde0 \
  --served-model-name Qwen3-Coder-30B-A3B --host 0.0.0.0 --port 8000 --max-model-len 65536 \
  --gpu-memory-utilization 0.85 --enable-auto-tool-choice --tool-call-parser qwen3_coder
date -u +"vllm-r6 started %FT%TZ (GPU 0)" >> gpu-log.txt
