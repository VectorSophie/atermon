#!/bin/sh
# SPDX-License-Identifier: AGPL-3.0-only
# DeepSeek V4.1 Flash (an existing model download and llama-server build) on GPU 0 only, loopback, for E9.
# Same flags as that installation's own server script, except: one GPU, port 8042, our own log/pid. Its config is
# not touched. DS_CONFIG: its config.env (model path, binary).
. "${DS_CONFIG:?set DS_CONFIG to the llama-server installation's config.env}"
mkdir -p "$HOME/atermon-lab/r1/logs"
CUDA_VISIBLE_DEVICES=0 setsid "$LLAMA_SERVER" -m "$MODEL_PATH" --alias deepseek-v4.1-flash-coder-iq2xxs \
  --host 127.0.0.1 --port 8042 --ctx-size 65536 --parallel 1 \
  --n-gpu-layers 99 --split-mode none --flash-attn on \
  --jinja --reasoning on --reasoning-effort "$SERVER_EFFORT" --reasoning-format deepseek \
  --no-webui > "$HOME/atermon-lab/r1/logs/deepseek-server.log" 2>&1 < /dev/null &
echo $! > "$HOME/atermon-lab/r1/logs/deepseek-server.pid"
